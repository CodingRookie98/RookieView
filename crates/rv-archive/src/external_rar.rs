// SPDX-License-Identifier: GPL-3.0-only
//! Read-only external RAR/CBR pipeline executor (ADR-0014 D-03 / D-07).
//!
//! Security and resource invariants:
//! - **Never** goes through a shell: `Command::new(&tool.path)` with an argv vector only.
//! - On Windows the child runs with `CREATE_NO_WINDOW`; `stdin` is always `/dev/null`.
//! - Extraction is **stdout-only**: 7-Zip uses `e -so` and UnRAR `p -inul`. `x`/`e` without
//!   `-so` is never allowed, so no member is ever materialized to a temporary host file.
//! - Member names are validated before use as command-line arguments: names starting with
//!   `-` or `@` are rejected (even though `--` is also passed), as are NUL/control characters
//!   and anything that fails [`sanitize_archive_entry_path`].
//! - Password bytes containing NUL are rejected; **no log line or error message ever contains
//!   a plaintext password or a full `-p...` argument**. Note that while the child process is
//!   alive, the OS may expose the `-p...` argument through Linux `/proc/<pid>/cmdline` or
//!   Windows WMI `Win32_Process.CommandLine`; this is a documented, accepted visibility window
//!   (ADR-0014 §2.3) and not "zero in-memory exposure".
//! - `stdout` and `stderr` are drained concurrently on separate threads (so a talkative tool
//!   cannot deadlock on a full pipe), each under its own hard byte cap; the main thread polls
//!   the child for `external_timeout_ms` and cooperative cancellation, and kills + reaps on
//!   any overrun/timeout/cancel.
//! - Only exit code `0` is success. Non-zero (including `1` warning) maps through `stderr` to a
//!   typed [`ArchiveErrorKind`]; a wrong password is never accepted as success.

use std::ffi::OsString;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rv_core::document_ref::{
    ArchiveEntryId, ArchiveErrorKind, ArchiveFormat, ArchiveLimits, ArchivePassword,
};
use rv_core::{ArchiveListing, ArchiveReadRequest, ArchiveSessionBackend, ImageError};

use crate::common::{archive_err, check_cancel, redact_secret_text};
use crate::rar_discovery::{
    ExternalToolFlavor, ExternalToolInfo, discover_external_tools, probe_tool,
};
use crate::rar_list_parse::parse_list_output;
use crate::safety::{SessionQuota, read_bounded, sanitize_archive_entry_path};

/// Optional hook that runs the freshly spawned process under OS-level protections.
///
/// On Windows, `rv-app` mounts a Job Object (same pattern as `rv-codec-host`) here so a child
/// and any descendants are terminated together and memory can be capped. `attach` runs with
/// the child's PID before the drain threads start; returning `Err` aborts the run and kills
/// the child. The hook is object-safe and `Send + Sync`.
pub trait ExternalChildGuard: Send + Sync {
    /// Attach OS-level protection (for example a Job Object) to the spawned process.
    fn attach(&self, pid: u32) -> Result<(), String>;
}

/// External read-only RAR/CBR backend backed by a user-installed CLI extractor.
pub struct ExternalRarBackend {
    tool: ExternalToolInfo,
    guard: Option<Arc<dyn ExternalChildGuard>>,
}

impl std::fmt::Debug for ExternalRarBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExternalRarBackend")
            .field("tool", &self.tool)
            .field("guard", &self.guard.is_some())
            .finish()
    }
}

impl Clone for ExternalRarBackend {
    fn clone(&self) -> Self {
        Self {
            tool: self.tool.clone(),
            guard: self.guard.clone(),
        }
    }
}

impl ExternalRarBackend {
    /// Build a backend from an already validated tool descriptor.
    pub fn with_tool(tool: ExternalToolInfo) -> Self {
        Self { tool, guard: None }
    }

    /// Resolve a backend from a validated path using the version gate.
    pub fn from_path(path: &Path) -> Result<Self, ImageError> {
        let info = probe_tool(path)?;
        Ok(Self::with_tool(info))
    }

    /// Discover a backend (explicit path or safe standard candidates) via `rar_discovery`.
    pub fn discover(explicit: Option<&Path>, candidates: &[PathBuf]) -> Result<Self, ImageError> {
        let tools = discover_external_tools(explicit, candidates)?;
        let tool = tools.into_iter().next().ok_or_else(|| {
            archive_err(
                ArchiveErrorKind::ExternalToolMissing,
                "no external RAR extractor was discovered",
            )
        })?;
        Ok(Self::with_tool(tool))
    }

    /// Attach an OS-level child guard hook (for example a Windows Job Object).
    pub fn with_guard(mut self, guard: Arc<dyn ExternalChildGuard>) -> Self {
        self.guard = Some(guard);
        self
    }

    /// The validated tool descriptor in use.
    pub fn tool(&self) -> &ExternalToolInfo {
        &self.tool
    }

    /// Build the listing command arguments for the configured flavor.
    ///
    /// 7-Zip: `["l", "-slt", "-tRar", "-sccUTF-8", ("-p{pw}"), "--", <archive>]`
    /// UnRAR: `["lt", "-scu", ("-p{pw}" | "-p-"), "--", <archive>]`
    ///
    /// When no password is supplied to 7-Zip, `-p-` is **never** passed (in 7-Zip `-p-` means
    /// the password is literally `"-"`). Missing-password detection relies on `stdin = null`
    /// and classifying the encrypted-archive prompt/error instead.
    pub fn list_argv(
        &self,
        archive: &Path,
        password: Option<&[u8]>,
    ) -> Result<Vec<OsString>, ImageError> {
        validate_password(password)?;
        let archive = archive_os_string(archive)?;
        let mut argv: Vec<OsString> = Vec::new();
        match self.tool.flavor {
            ExternalToolFlavor::SevenZip => {
                for flag in ["l", "-slt", "-tRar", "-sccUTF-8"] {
                    argv.push(OsString::from(flag));
                }
                if let Some(pw) = password {
                    argv.push(password_arg(pw)?);
                }
            }
            ExternalToolFlavor::UnRar => {
                for flag in ["lt", "-scu"] {
                    argv.push(OsString::from(flag));
                }
                argv.push(match password {
                    Some(pw) => password_arg(pw)?,
                    None => OsString::from("-p-"),
                });
            }
        }
        argv.push(OsString::from("--"));
        argv.push(archive);
        Ok(argv)
    }

    /// Build the single-member read command arguments for the configured flavor.
    ///
    /// 7-Zip: `["e", "-so", "-tRar", "-spd", "-ssc-", "-sccUTF-8", ("-p{pw}"), "--", <archive>, <member>]`
    /// UnRAR: `["p", "-inul", "-scu", ("-p{pw}" | "-p-"), "--", <archive>, <member>]`
    pub fn read_argv(
        &self,
        archive: &Path,
        stored_member: &str,
        password: Option<&[u8]>,
    ) -> Result<Vec<OsString>, ImageError> {
        validate_password(password)?;
        validate_member_name(stored_member)?;
        let archive = archive_os_string(archive)?;
        let mut argv: Vec<OsString> = Vec::new();
        match self.tool.flavor {
            ExternalToolFlavor::SevenZip => {
                for flag in ["e", "-so", "-tRar", "-spd", "-ssc-", "-sccUTF-8"] {
                    argv.push(OsString::from(flag));
                }
                if let Some(pw) = password {
                    argv.push(password_arg(pw)?);
                }
            }
            ExternalToolFlavor::UnRar => {
                for flag in ["p", "-inul", "-scu"] {
                    argv.push(OsString::from(flag));
                }
                argv.push(match password {
                    Some(pw) => password_arg(pw)?,
                    None => OsString::from("-p-"),
                });
            }
        }
        argv.push(OsString::from("--"));
        argv.push(archive);
        argv.push(OsString::from(stored_member));
        Ok(argv)
    }

    fn run(
        &self,
        argv: &[OsString],
        password: Option<&[u8]>,
        stdout_cap: u64,
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<RunOutput, ImageError> {
        let stderr_cap = limits.external_max_stderr_bytes.max(1) as u64;
        let mut command = Command::new(&self.tool.path);
        command
            .args(argv)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW = 0x0800_0000.
            command.creation_flags(0x0800_0000);
        }
        let mut child: Child = command.spawn().map_err(|err| {
            archive_err(
                ArchiveErrorKind::ExternalToolMissing,
                format!(
                    "failed to start {}: {}",
                    self.tool.flavor.label(),
                    redact_secret_text(&err.to_string(), password.unwrap_or(&[]))
                ),
            )
        })?;
        if let Some(guard) = &self.guard
            && let Err(detail) = guard.attach(child.id())
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                format!(
                    "failed to attach OS protection to {}: {detail}",
                    self.tool.flavor.label()
                ),
            ));
        }
        let Some(stdout_pipe) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                "external tool stdout pipe was not captured",
            ));
        };
        let Some(stderr_pipe) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                "external tool stderr pipe was not captured",
            ));
        };

        let stdout_state = Arc::new(DrainState::new(stdout_cap));
        let stderr_state = Arc::new(DrainState::new(stderr_cap));
        let stdout_handle = spawn_drain(stdout_pipe, Arc::clone(&stdout_state));
        let stderr_handle = spawn_drain(stderr_pipe, Arc::clone(&stderr_state));

        let timeout = Duration::from_millis(limits.external_timeout_ms.max(1));
        let deadline = Instant::now() + timeout;
        let mut status: Option<ExitStatus> = None;
        let mut kill_reason: Option<KillReason> = None;
        loop {
            if cancel.load(Ordering::Acquire) {
                kill_reason = Some(KillReason::Cancelled);
                break;
            }
            if stdout_state.limit_exceeded() {
                kill_reason = Some(KillReason::StdoutLimit);
                break;
            }
            match child.try_wait() {
                Ok(Some(exit)) => {
                    status = Some(exit);
                    break;
                }
                Ok(None) => {}
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(ImageError::Io(err));
                }
            }
            if Instant::now() >= deadline {
                kill_reason = Some(KillReason::Timeout);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        if let Some(reason) = kill_reason {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            return Err(match reason {
                KillReason::Cancelled => ImageError::Cancelled,
                KillReason::Timeout => archive_err(
                    ArchiveErrorKind::Corrupt,
                    "external archive tool timed out and was terminated",
                ),
                KillReason::StdoutLimit => archive_err(
                    ArchiveErrorKind::BombOrQuotaExceeded,
                    "external archive tool stdout exceeded archive byte or ratio limit and was terminated",
                ),
            });
        }
        // The child exited: the drain threads see EOF and finish; joining them collects all
        // buffered bytes and guarantees no reader outlives this call.
        let stdout_bytes = stdout_handle.join().unwrap_or_default();
        let stderr_bytes = stderr_handle.join().unwrap_or_default();
        if stdout_state.limit_exceeded() {
            return Err(archive_err(
                ArchiveErrorKind::BombOrQuotaExceeded,
                "external tool stdout exceeded archive byte or ratio limit",
            ));
        }
        if stderr_state.limit_exceeded() {
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                "external tool stderr exceeded external_max_stderr_bytes",
            ));
        }
        if stdout_state.failed() || stderr_state.failed() {
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                "external tool output pipe could not be read",
            ));
        }
        let status = status.ok_or_else(|| {
            archive_err(
                ArchiveErrorKind::Corrupt,
                "external tool exited without a status",
            )
        })?;
        let secret = password.unwrap_or(&[]);
        let redacted_stderr = redact_secret_text(&String::from_utf8_lossy(&stderr_bytes), secret);
        if status.code() != Some(0) {
            let kind = classify_failure(&redacted_stderr, password.is_some());
            let detail = if redacted_stderr.trim().is_empty() {
                format!(
                    "{} exited with non-zero status {:?}",
                    self.tool.flavor.label(),
                    status.code()
                )
            } else {
                format!(
                    "{} exited with non-zero status {:?}: {}",
                    self.tool.flavor.label(),
                    status.code(),
                    compact_stderr(&redacted_stderr)
                )
            };
            return Err(archive_err(kind, redact_secret_text(&detail, secret)));
        }
        // Exit code 0 is the only success; a prompted/protected archive echoed on stderr must
        // not be accepted even if a tool reports 0 after failing to decrypt.
        if looks_like_missing_password(&redacted_stderr.to_ascii_lowercase()) {
            return Err(archive_err(
                ArchiveErrorKind::PasswordRequired,
                "external tool requested a password; none was supplied",
            ));
        }
        if looks_like_wrong_password(&redacted_stderr.to_ascii_lowercase()) {
            return Err(archive_err(
                ArchiveErrorKind::WrongPassword,
                "external tool reported a wrong password",
            ));
        }
        Ok(RunOutput {
            stdout: stdout_bytes,
        })
    }
}

struct RunOutput {
    stdout: Vec<u8>,
}

impl ArchiveSessionBackend for ExternalRarBackend {
    fn list_archive(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError> {
        check_cancel(cancel)?;
        if format != ArchiveFormat::Rar {
            return Err(archive_err(
                ArchiveErrorKind::UnsupportedCompression,
                "ExternalRarBackend only handles RAR/CBR",
            ));
        }
        if !nested_chain.is_empty() {
            return Err(archive_err(
                ArchiveErrorKind::UnsupportedCompression,
                "nested RAR inside another archive is not supported by the external pipeline",
            ));
        }
        let password = passwords
            .first()
            .map(ArchivePassword::as_bytes)
            .filter(|bytes| !bytes.is_empty());
        let argv = self.list_argv(archive_path, password)?;
        let stdout_cap = limits
            .max_member_bytes
            .min(limits.max_total_session_bytes)
            .max(1);
        let run = self.run(&argv, password, stdout_cap, limits, cancel)?;
        parse_list_output(self.tool.flavor, &run.stdout, archive_path, limits)
    }

    fn read_entry_bytes(
        &self,
        req: &ArchiveReadRequest,
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, ImageError> {
        check_cancel(cancel)?;
        if req.format != ArchiveFormat::Rar {
            return Err(archive_err(
                ArchiveErrorKind::UnsupportedCompression,
                "ExternalRarBackend only handles RAR/CBR",
            ));
        }
        if !req.nested_chain.is_empty() {
            return Err(archive_err(
                ArchiveErrorKind::UnsupportedCompression,
                "nested RAR inside another archive is not supported by the external pipeline",
            ));
        }
        if req.raw_name.is_empty() {
            return Err(archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "archive member name is empty",
            ));
        }
        let password = req
            .password_chain
            .first()
            .map(ArchivePassword::as_bytes)
            .filter(|bytes| !bytes.is_empty());
        let stored_member = archive_entry_name(&req.raw_name)?;
        let archive_file_len = std::fs::metadata(&req.archive_path)
            .map_err(ImageError::Io)?
            .len();
        let ratio_cap = archive_file_len.saturating_mul(limits.max_compression_ratio.max(1));
        let stdout_cap = limits
            .max_member_bytes
            .min(limits.max_total_session_bytes)
            .min(ratio_cap);
        let argv = self.read_argv(&req.archive_path, &stored_member, password)?;
        let run = self.run(&argv, password, stdout_cap, limits, cancel)?;
        let quota = SessionQuota::new();
        read_bounded(
            Cursor::new(run.stdout),
            limits.max_member_bytes,
            archive_file_len,
            &quota,
            cancel,
            limits,
        )
    }
}

/// Decode the raw stored member name (UTF-8) for argv use, rejecting unsafe characters.
fn archive_entry_name(raw_name: &[u8]) -> Result<String, ImageError> {
    let decoded = std::str::from_utf8(raw_name).map_err(|_| {
        archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "stored archive member name is not valid UTF-8",
        )
    })?;
    validate_member_name(decoded)?;
    Ok(decoded.to_owned())
}

enum KillReason {
    Cancelled,
    Timeout,
    StdoutLimit,
}

struct DrainState {
    cap: u64,
    produced: AtomicU64,
    exceeded: AtomicBool,
    failed: AtomicBool,
    done: AtomicBool,
}

impl DrainState {
    fn new(cap: u64) -> Self {
        Self {
            cap,
            produced: AtomicU64::new(0),
            exceeded: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            done: AtomicBool::new(false),
        }
    }

    fn limit_exceeded(&self) -> bool {
        self.exceeded.load(Ordering::Acquire)
    }

    fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
}

fn spawn_drain<R: Read + Send + 'static>(
    mut pipe: R,
    state: Arc<DrainState>,
) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let produced = state
                        .produced
                        .fetch_add(n as u64, Ordering::AcqRel)
                        .saturating_add(n as u64);
                    if produced > state.cap {
                        state.exceeded.store(true, Ordering::Release);
                        break;
                    }
                    if out.try_reserve(n).is_err() {
                        state.exceeded.store(true, Ordering::Release);
                        break;
                    }
                    out.extend_from_slice(&chunk[..n]);
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    state.failed.store(true, Ordering::Release);
                    break;
                }
            }
        }
        state.done.store(true, Ordering::Release);
        out
    })
}

fn classify_failure(stderr: &str, password_supplied: bool) -> ArchiveErrorKind {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("cannot find volume")
        || lower.contains("missing volume")
        || lower.contains("next volume")
        || lower.contains("cannot open volume")
    {
        return ArchiveErrorKind::MultiVolumeUnsupported;
    }
    // 7-Zip prints "Can not open encrypted archive. Wrong password?" for an encrypted header
    // with no usable password. When a password *was* supplied and the tool still complains
    // about the encrypted archive, it is a wrong-password rejection. A generic warning that
    // merely contains the same phrase (exit 1, no password) is still a hard failure, not
    // success: classify it as EncryptedHeader only for the 7-Zip prompt text, and as Corrupt
    // for other warnings.
    if looks_like_encrypted_header(&lower) {
        let is_prompt = lower.contains("can not open encrypted archive")
            || lower.contains("cannot open encrypted archive")
            || lower.contains("encrypted header");
        return if password_supplied {
            ArchiveErrorKind::WrongPassword
        } else if is_prompt && !lower.contains("everything is ok?") {
            ArchiveErrorKind::EncryptedHeader
        } else {
            ArchiveErrorKind::Corrupt
        };
    }
    if looks_like_wrong_password(&lower) {
        // `Wrong password for encrypted file` means the archive rejected our password; only an
        // explicit prompt text without a rejection phrase is a missing-password request.
        return if password_supplied || lower.contains("for ") {
            ArchiveErrorKind::WrongPassword
        } else {
            ArchiveErrorKind::PasswordRequired
        };
    }
    if looks_like_missing_password(&lower) {
        return ArchiveErrorKind::PasswordRequired;
    }
    if lower.contains("unsupported")
        || lower.contains("not supported")
        || lower.contains("unknown method")
    {
        return ArchiveErrorKind::UnsupportedCompression;
    }
    ArchiveErrorKind::Corrupt
}

fn looks_like_wrong_password(lower: &str) -> bool {
    lower.contains("wrong password")
}

fn looks_like_missing_password(lower: &str) -> bool {
    lower.contains("enter password")
        || lower.contains("missing password")
        || lower.contains("password required")
        || lower.contains("can not open encrypted archive. wrong password?")
}

fn looks_like_encrypted_header(lower: &str) -> bool {
    lower.contains("encrypted archive")
        || lower.contains("encrypted header")
        || lower.contains("can't open as archive")
}

fn compact_stderr(text: &str) -> String {
    let trimmed = text.trim();
    let mut out = String::new();
    for (i, line) in trimmed.lines().take(8).enumerate() {
        if i > 0 {
            out.push_str(" | ");
        }
        out.push_str(line.trim());
    }
    if out.len() > 1024 {
        out.truncate(1024);
        out.push('…');
    }
    out
}

fn validate_password(password: Option<&[u8]>) -> Result<(), ImageError> {
    if password.is_some_and(|bytes| bytes.contains(&0)) {
        return Err(archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive password contains a NUL byte and cannot be passed to an external tool",
        ));
    }
    Ok(())
}

fn archive_os_string(path: &Path) -> Result<OsString, ImageError> {
    path.to_str().map(OsString::from).ok_or_else(|| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            "archive path is not valid Unicode and cannot be passed to an external tool",
        )
    })
}

fn password_arg(password: &[u8]) -> Result<OsString, ImageError> {
    let text = std::str::from_utf8(password).map_err(|_| {
        archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive password is not valid UTF-8 and cannot be passed as a single argv",
        )
    })?;
    Ok(OsString::from(format!("-p{text}")))
}

fn validate_member_name(name: &str) -> Result<(), ImageError> {
    if name.is_empty() {
        return Err(archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive member name is empty",
        ));
    }
    if name.starts_with('-') || name.starts_with('@') {
        return Err(archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive member name may not start with '-' or '@'",
        ));
    }
    if name.contains('\0') {
        return Err(archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive member name contains a NUL byte",
        ));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive member name contains a control character",
        ));
    }
    sanitize_archive_entry_path(name.as_bytes(), name, &ArchiveLimits::default()).map(|_| ())
}
