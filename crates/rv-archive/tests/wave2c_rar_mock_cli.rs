// SPDX-License-Identifier: GPL-3.0-only
//! Wave 2C external RAR/CBR (7-Zip / UnRAR) mock-CLI matrix tests.
//!
//! A tiny mock CLI executable is compiled on the fly with the host `rustc` into a `TempDir`,
//! so these tests exercise real process spawning, concurrent stdout/stderr draining, exit
//! codes, timeouts, cancellation, password redaction, version gates and composite routing
//! without shipping any third-party binary. Real-CLI (RAR5) verification stays a separate
//! Wave 4C checkpoint (MOCK-VERIFIED / real-CLI UNVERIFIED).

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rv_archive::composite::CompositeArchiveBackend;
use rv_archive::external_rar::ExternalRarBackend;
use rv_archive::rar_discovery::{ExternalToolFlavor, ExternalToolInfo, discover_external_tools};
use rv_core::document_ref::{
    ArchiveEntryId, ArchiveErrorKind, ArchiveFormat, ArchiveLimits, ArchivePassword,
};
use rv_core::{ArchiveReadRequest, ArchiveSessionBackend, ImageError};

const MOCK_SOURCE: &str = r#"
use std::io::Write;
use std::process::exit;
use std::time::Duration;

fn mode_from_exe() -> (String, Option<String>) {
    let exe = std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default();
    let exe = exe.strip_prefix("mock_").unwrap_or(&exe);
    if let Some((mode, hex)) = exe.split_once("__") {
        let bytes: Vec<u8> = hex.as_bytes().chunks(2).filter_map(|pair| {
            let s = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(s, 16).ok()
        }).collect();
        let decoded = String::from_utf8_lossy(&bytes).into_owned();
        return (mode.to_owned(), Some(decoded));
    }
    (exe.to_owned(), None)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mode, embedded_password) = mode_from_exe();
    let verb = args.first().map(String::as_str).unwrap_or("");
    let tail_sep = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let option_args = &args[..tail_sep];
    let positional = if tail_sep < args.len() { &args[tail_sep + 1..] } else { &[][..] };
    let password: Option<&str> = option_args
        .iter()
        .find_map(|a| a.strip_prefix("-p"))
        .map(|p| if p == "-" { "" } else { p });
    let is_present = |needle: &str| option_args.iter().any(|a| a == needle);

    if verb == "i" || verb == "-version" || verb == "--help" || verb == "-h" || verb.is_empty() {
        if is_present("-slt") || is_present("-l") {
            // Listing of options requested by the version-gate probe: real banner comes below.
        }
        let banner = match mode.as_str() {
            "old7z" => "7-Zip 23.01 (x64) : Copyright (c) 1999-2023 Igor Pavlov : 2023-06-20",
            "old7z2" => "7-Zip 16.02 : Copyright (c) 1999-2016 Igor Pavlov : 2016-05-21",
            "oldunrar" => "UNRAR 6.24 freeware      Copyright (c) 1993-2023 Alexander Roshal",
            "unrar" => "UNRAR 7.30 freeware      Copyright (c) 1993-2025 Alexander Roshal",
            "7zr" => "7-Zip (r) 26.00 (x64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-07-05\nType: 7zr - Minimal 7z & xz console version (no RAR support)",
            "norar7z" => "7-Zip 26.00 (x64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-07-05\nFormats: 7z xz zip gzip bzip2 tar",
            "unrar_no_rar" => "UNRAR 7.30 freeware\nThis build does not support RAR archives",
            _ => {
                if verb == "i" || verb == "-version" || verb == "--help" || verb == "-h" {
                    "7-Zip 26.00 (x64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-07-05\nFormats: 7z xz bzip2 gzip tar zip rar cab iso"
                } else {
                    "UNRAR 7.30 freeware\nSupports RAR and RAR5 archives"
                }
            }
        };
        println!("{banner}");
        return;
    }
    if mode == "7zr" || mode == "norar7z" || mode == "unrar_no_rar" {
        println!("banner");
        return;
    }
    if mode == "flood_stderr" {
        let mut err = std::io::stderr().lock();
        let line = [b'E'; 4096];
        for _ in 0..(8 * 1024) {
            if err.write_all(&line).is_err() { break; }
            let _ = err.write_all(b"\n");
        }
        let _ = err.flush();
        // Never close stdout correctly after flooding: the drainer must not deadlock.
        exit(0);
    }
    if mode == "flood_stderr_success" {
        let mut err = std::io::stderr().lock();
        let line = [b'S'; 4096];
        // 6 * 4096 = 24 KiB: large enough to overrun typical pipe buffers and prove concurrent
        // draining, but below the default 64 KiB external_max_stderr_bytes.
        for _ in 0..6 {
            if err.write_all(&line).is_err() { break; }
            let _ = err.write_all(b"\n");
        }
        let _ = err.flush();
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"ok-bytes");
        let _ = out.flush();
        exit(0);
    }
    if mode == "huge_stdout" {
        let mut out = std::io::stdout().lock();
        let block = [b'X'; 16 * 1024];
        loop {
            if out.write_all(&block).is_err() { break; }
        }
        exit(0);
    }
    if mode == "sleep" {
        std::thread::sleep(Duration::from_secs(30));
        exit(0);
    }
    if mode == "sleep_record_pid" {
        if let Ok(pid_file) = std::env::var("MOCK_RAR_PID_FILE") {
            let _ = std::fs::write(&pid_file, std::process::id().to_string());
            let _ = std::fs::write(format!("{pid_file}.args"), args.join("\n"));
        }
        std::thread::sleep(Duration::from_secs(30));
        exit(0);
    }
    if mode == "log_args" {
        if let Ok(log_file) = std::env::var("MOCK_RAR_LOG_FILE") {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&log_file).ok();
            if let Some(file) = f.as_mut() {
                let _ = writeln!(file, "verb={verb}");
            }
        }
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"args@@ok");
        exit(0);
    }
    if mode == "warn_exit1" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"ERROR: Everything is Ok? warning, cannot open encrypted archive. Wrong password?\n");
        let _ = err.flush();
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"partial-payload");
        exit(1);
    }
    if mode == "encrypted_header" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"ERROR: Can not open encrypted archive. Wrong password?\n");
        exit(2);
    }
    if mode == "missing_password" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"Enter password (will not be echoed): ERROR: Missing password\n");
        exit(2);
    }
    if mode == "wrong_password" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"ERROR: Wrong password for encrypted file\n");
        exit(2);
    }
    if mode == "unsupported_compression" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"ERROR: Unsupported method: RAR5 compression method 5\n");
        exit(2);
    }
    if mode == "corrupt" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"ERROR: Data error in encrypted file. Checksum error\n");
        exit(2);
    }
    if mode == "error_echo_password" {
        let mut err = std::io::stderr().lock();
        let leaked = password.unwrap_or("<none>");
        let _ = writeln!(err, "ERROR: Wrong password for archive with secret {leaked} (arg -p{leaked})");
        exit(2);
    }
    if mode == "multi_volume" {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(b"ERROR: Cannot find volume part2.rar\n");
        exit(2);
    }
    if mode == "rar_list" || mode == "rar_list_unrar" {
        let mut out = std::io::stdout().lock();
        if mode == "rar_list" {
            let _ = out.write_all(b"7-Zip 26.00 (x64) : Copyright (c) 1999-2025 Igor Pavlov : 2025-07-05\nListing archive: book.cbr\n--\nPath = book.cbr\nType = Rar\nPhysical Size = 128\nSolid = +\nEncrypted = -\n");
            let _ = out.write_all(b"\n----------\nPath = book.cbr\nType = Rar\n\n--------\n");
            let _ = out.write_all(b"Path = pages\nFolder = +\nSize = 0\nAttributes = D\nEncrypted = -\n\n");
            let _ = out.write_all("Path = pages/预览 01.png\nFolder = -\nSize = 12\nModified = 2024-01-02 03:04:06\nEncrypted = -\n\n".as_bytes());
            let _ = out.write_all(b"Path = pages/secret.jpg\nFolder = -\nSize = 34\nModified = 2024-01-02 03:04:07\nEncrypted = +\n\n");
            let _ = out.write_all(b"Path = pages/link.png\nFolder = -\nSymbolic Link = ../outside.png\nSize = 5\nEncrypted = -\n\n");
            let _ = out.write_all(b"Path = pages/hard.jpg\nFolder = -\nHard Link = pages/secret.jpg\nSize = 5\nEncrypted = -\n\n");
            let _ = out.write_all(b"Path = pages/bad.jpg\nFolder = -\nSize = 1\nEncrypted = -\nUnsupported = +\n\n");
        } else {
            let _ = out.write_all(b"UNRAR 7.30 freeware      Copyright (c) 1993-2025 Alexander Roshal\n\n");
            let _ = out.write_all(b"Archive: book.cbr\n Details: RAR 5\n\n");
            let _ = out.write_all("            Name: pages/预览 01.png\n            Type: File\n            Size: 12\n Packed size: 10\n       Modified: 2024-01-02 03:04:06\n       Attributes: -rw-r--r--\n       Encrypted: -\n\n".as_bytes());
            let _ = out.write_all(b"            Name: pages/secret.jpg\n            Type: File\n            Size: 34\n       Encrypted: +\n\n");
            let _ = out.write_all(b"            Name: pages/link.png\n            Type: File\n       Symbolic Link: ../outside.png\n       Encrypted: -\n\n");
            let _ = out.write_all(b"            Name: pages/dir\n             Type: Directory\n\n");
        }
        let _ = out.flush();
        exit(0);
    }
    if mode == "special_password_list" {
        if password != Some(embedded_password.as_deref().unwrap_or("")) {
            let mut err = std::io::stderr().lock();
            let _ = err.write_all(b"ERROR: Wrong password for archive\n");
            exit(2);
        }
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"Path = pages/one.png\nFolder = -\nSize = 7\nEncrypted = +\n\n");
        let _ = out.flush();
        exit(0);
    }
    if mode == "read_one" || mode == "read_unrar" {
        let mut out = std::io::stdout().lock();
        if mode == "read_one" {
            let _ = out.write_all("单图-png-bytes".as_bytes());
        } else {
            let _ = out.write_all(b"unrar-png-bytes");
        }
        let _ = out.flush();
        exit(0);
    }
    if mode == "read_password" {
        let expected = embedded_password.unwrap_or_default();
        if password != Some(expected.as_str()) {
            let mut err = std::io::stderr().lock();
            let _ = writeln!(err, "ERROR: Wrong password for member");
            exit(2);
        }
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"decrypted-bytes");
        let _ = out.flush();
        exit(0);
    }
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "ERROR: unhandled mock mode {mode} verb {verb}");
    exit(9);
}
"#;

fn build_mock_exe(dir: &Path) -> PathBuf {
    build_mock_exe_named(dir, "mock_rar")
}

fn build_mock_exe_named(dir: &Path, mode: &str) -> PathBuf {
    let exe = dir.join(format!("{mode}{}", std::env::consts::EXE_SUFFIX));
    if exe.exists() {
        return exe;
    }
    compile_mock_to(dir, &exe);
    exe
}

fn compile_mock_to(dir: &Path, exe: &Path) {
    let src = dir.join("mock_rar.rs");
    if !src.exists() {
        fs::write(&src, MOCK_SOURCE).unwrap_or_else(|_| panic!("write mock source"));
    }
    let status = Command::new("rustc")
        .arg("--edition=2024")
        .arg("-O")
        .arg("-C")
        .arg("panic=abort")
        .arg(&src)
        .arg("-o")
        .arg(exe)
        .status()
        .unwrap_or_else(|_| panic!("spawn host rustc to build mock CLI"));
    assert!(status.success(), "rustc failed to build mock CLI");
}

/// Build a mock executable that carries an arbitrary expected password in its file name,
/// base-64-free hex encoded, so the test can run in parallel without process env races.
fn build_mock_with_password(dir: &Path, mode: &str, password: &str) -> PathBuf {
    let hex: String = password
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let exe = dir.join(format!("{mode}__{hex}{}", std::env::consts::EXE_SUFFIX));
    if !exe.exists() {
        compile_mock_to(dir, &exe);
    }
    exe
}

struct MockEnv {
    dir: tempfile_dir::TempDir,
}

mod tempfile_dir {
    use std::path::{Path, PathBuf};

    pub struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        pub fn new(prefix: &str) -> Self {
            let unique = format!(
                "{prefix}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&path).unwrap_or_else(|_| panic!("create temp dir"));
            Self { path }
        }

        pub fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

impl MockEnv {
    fn new(name: &str) -> Self {
        let dir = tempfile_dir::TempDir::new(&format!("rv-wave2c-{name}"));
        // Build the default mock executable once so every environment is ready to use.
        let _ = build_mock_exe(dir.path());
        Self { dir }
    }

    fn dir(&self) -> &Path {
        self.dir.path()
    }

    /// Obtain a mock CLI executable for a behavior mode (cached per mode in this env's dir).
    fn mode_exe(&self, mode: &str) -> PathBuf {
        build_mock_exe_named(self.dir.path(), mode)
    }

    fn archive(&self, name: &str) -> PathBuf {
        let p = self.dir.path().join(name);
        fs::write(&p, b"Rar!\x1a\x07\x01\x00").unwrap_or_else(|_| panic!("write mock archive"));
        p
    }

    fn sevenz_backend_for(&self, mode: &str) -> ExternalRarBackend {
        ExternalRarBackend::with_tool(ExternalToolInfo {
            path: self.mode_exe(mode),
            flavor: ExternalToolFlavor::SevenZip,
            version: (26, 0),
        })
    }

    fn unrar_backend_for(&self, mode: &str) -> ExternalRarBackend {
        ExternalRarBackend::with_tool(ExternalToolInfo {
            path: self.mode_exe(mode),
            flavor: ExternalToolFlavor::UnRar,
            version: (7, 30),
        })
    }
}

fn list_with(
    backend: &ExternalRarBackend,
    path: &Path,
    password: Option<&str>,
    limits: &ArchiveLimits,
) -> Result<rv_core::ArchiveListing, ImageError> {
    let cancel = AtomicBool::new(false);
    backend.list_archive(
        path,
        ArchiveFormat::Rar,
        &[],
        &passwords(password),
        limits,
        &cancel,
    )
}

fn read_with(
    backend: &ExternalRarBackend,
    path: &Path,
    entry_id: u64,
    raw_name: &str,
    password: Option<&str>,
    limits: &ArchiveLimits,
) -> Result<Vec<u8>, ImageError> {
    let cancel = AtomicBool::new(false);
    read_with_cancel(backend, path, entry_id, raw_name, password, limits, &cancel)
}

fn read_with_cancel(
    backend: &ExternalRarBackend,
    path: &Path,
    entry_id: u64,
    raw_name: &str,
    password: Option<&str>,
    limits: &ArchiveLimits,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, ImageError> {
    backend.read_entry_bytes(
        &ArchiveReadRequest {
            archive_path: path.to_path_buf(),
            format: ArchiveFormat::Rar,
            nested_chain: Vec::new(),
            entry_id: ArchiveEntryId(entry_id),
            raw_name: raw_name.as_bytes().to_vec(),
            password_chain: passwords(password),
        },
        limits,
        cancel,
    )
}

fn passwords(password: Option<&str>) -> Vec<ArchivePassword> {
    password
        .map(|p| vec![ArchivePassword::new(p.as_bytes().to_vec())])
        .unwrap_or_default()
}

fn assert_kind(err: &ImageError, expected: ArchiveErrorKind) {
    assert!(
        matches!(err, ImageError::Archive(actual, _) if *actual == expected),
        "expected {expected:?}, got {err:?}"
    );
}

#[test]
fn sevenz_listing_and_single_member_reads_over_stdout_only() {
    let env = MockEnv::new("7z-list-read");
    let backend = env.sevenz_backend_for("rar_list");
    let archive = env.archive("book.cbr");
    let listing =
        list_with(&backend, &archive, None, &ArchiveLimits::default()).expect("7z -slt listing");
    assert!(listing.used_external_tool);
    assert!(listing.is_solid);
    assert_eq!(listing.entries.len(), 2);
    assert_eq!(listing.entries[0].display_name, "预览 01.png");
    assert_eq!(listing.entries[0].logical_parent, "pages");
    assert_eq!(listing.entries[0].size, Some(12));
    assert_eq!(listing.entries[0].modified_unix_secs, Some(1_704_164_646));
    assert!(!listing.entries[0].is_encrypted);
    assert_eq!(listing.entries[1].display_name, "secret.jpg");
    assert!(listing.entries[1].is_encrypted);
    assert_eq!(listing.entries[1].size, Some(34));
    assert!(listing.entries.iter().all(|e| e.display_name != "link.png"));
    assert!(listing.entries.iter().all(|e| e.display_name != "hard.jpg"));
    assert!(listing.entries.iter().all(|e| e.display_name != "bad.jpg"));

    let reader = env.sevenz_backend_for("read_one");
    let bytes = read_with(
        &reader,
        &archive,
        listing.entries[0].id.0,
        "pages/预览 01.png",
        None,
        &ArchiveLimits::default(),
    )
    .expect("7z -so read");
    assert_eq!(bytes, "单图-png-bytes".as_bytes());
}

#[test]
fn unrar_listing_and_single_member_reads_over_stdout_only() {
    let env = MockEnv::new("unrar-list-read");
    let backend = env.unrar_backend_for("rar_list_unrar");
    let archive = env.archive("book.cbr");
    let listing =
        list_with(&backend, &archive, None, &ArchiveLimits::default()).expect("unrar lt listing");
    assert!(listing.used_external_tool);
    assert_eq!(listing.entries.len(), 2);
    assert_eq!(listing.entries[0].display_name, "预览 01.png");
    assert_eq!(listing.entries[0].logical_parent, "pages");
    assert_eq!(listing.entries[0].size, Some(12));
    assert_eq!(listing.entries[0].modified_unix_secs, Some(1_704_164_646));
    assert!(listing.entries[1].is_encrypted);
    assert!(listing.entries.iter().all(|e| e.display_name != "link.png"));
    assert!(listing.entries.iter().all(|e| e.display_name != "dir"));

    let reader = env.unrar_backend_for("read_unrar");
    let bytes = read_with(
        &reader,
        &archive,
        listing.entries[0].id.0,
        "pages/预览 01.png",
        None,
        &ArchiveLimits::default(),
    )
    .expect("unrar p -inul read");
    assert_eq!(bytes, b"unrar-png-bytes");
}

#[test]
fn special_character_passwords_pass_as_single_argv_and_never_leak() {
    let env = MockEnv::new("special-pw");
    let secret = "-p- with \"quotes\" and 空格\\slash";
    let limits = ArchiveLimits::default();
    // Run the mock executable as 7-Zip (which reads the embedded expected password from its
    // filename). For UnRAR we verify the argv shape separately via `list_argv`/`read_argv`
    // so no process-level environment variable race exists.
    let flavor = ExternalToolFlavor::SevenZip;
    {
        let list_exe = build_mock_with_password(env.dir(), "special_password_list", secret);
        let backend = ExternalRarBackend::with_tool(ExternalToolInfo {
            path: list_exe,
            flavor,
            version: (26, 0),
        });
        let archive = env.archive("special.cbr");
        let listing = list_with(&backend, &archive, Some(secret), &limits).unwrap_or_else(|err| {
            panic!("special-character password must work as one argv: {err:?}")
        });
        assert_eq!(
            listing.entries.len(),
            1,
            "single encrypted member must list"
        );
        assert_eq!(listing.entries[0].display_name, "one.png");
        assert!(listing.entries[0].is_encrypted);

        let read_exe = build_mock_with_password(env.dir(), "read_password", secret);
        let reader = ExternalRarBackend::with_tool(ExternalToolInfo {
            path: read_exe,
            flavor,
            version: (26, 0),
        });
        let bytes = read_with(&reader, &archive, 0, "pages/one.png", Some(secret), &limits)
            .unwrap_or_else(|err| panic!("special-character member read failed: {err:?}"));
        assert_eq!(bytes, b"decrypted-bytes");
        // Wrong password on the same binary must fail and never echo the secret.
        let err = read_with(
            &reader,
            &archive,
            0,
            "pages/one.png",
            Some("wrong"),
            &limits,
        )
        .expect_err("wrong password must fail");
        assert_kind(&err, ArchiveErrorKind::WrongPassword);
        let text = format!("{err:?} {err}");
        assert!(!text.contains(secret));
        assert!(!text.contains("-p-"));
    }
    // UnRAR argv must carry the special password as one argument and a `--` terminator.
    let unrar = env.unrar_backend_for("rar_list_unrar");
    let secret_bytes = secret.as_bytes();
    let argv = unrar
        .list_argv(Path::new("special.cbr"), Some(secret_bytes))
        .expect("unrar list argv");
    let expected_pw = format!("-p{secret}");
    assert!(argv.iter().any(|a| a == expected_pw.as_str()));
    assert!(argv.iter().any(|a| a == "--"));
    let read_argv = unrar
        .read_argv(
            Path::new("special.cbr"),
            "pages/one.png",
            Some(secret_bytes),
        )
        .expect("unrar read argv");
    assert!(read_argv.iter().any(|a| a == "p"));
    assert!(read_argv.iter().any(|a| a == "-inul"));
    assert!(read_argv.iter().any(|a| a == expected_pw.as_str()));
}

#[test]
fn stderr_flood_is_drained_concurrently_without_deadlock() {
    let env = MockEnv::new("stderr-flood");
    let archive = env.archive("flood.cbr");
    let started = Instant::now();
    let bytes = read_with(
        &env.sevenz_backend_for("flood_stderr_success"),
        &archive,
        0,
        "one.png",
        None,
        &ArchiveLimits::default(),
    )
    .expect("massive stderr flood still completes");
    assert_eq!(bytes, b"ok-bytes");
    assert!(started.elapsed() < Duration::from_secs(10));

    let err = read_with(
        &env.sevenz_backend_for("flood_stderr"),
        &archive,
        0,
        "one.png",
        None,
        &ArchiveLimits::default(),
    )
    .expect_err("stderr over cap fails");
    assert_kind(&err, ArchiveErrorKind::Corrupt);
}

#[test]
fn stdout_over_member_limit_kills_child_and_reports_bomb() {
    let env = MockEnv::new("huge-stdout");
    let archive = env.archive("bomb.cbr");
    let limits = ArchiveLimits {
        max_member_bytes: 1024,
        ..ArchiveLimits::default()
    };
    let started = Instant::now();
    let err = read_with(
        &env.sevenz_backend_for("huge_stdout"),
        &archive,
        0,
        "one.png",
        None,
        &limits,
    )
    .expect_err("stdout over max_member_bytes must fail");
    assert_kind(&err, ArchiveErrorKind::BombOrQuotaExceeded);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn stdout_over_compression_ratio_kills_child_and_reports_bomb() {
    let env = MockEnv::new("ratio-stdout");
    let archive = env.archive("ratio.cbr");
    let limits = ArchiveLimits {
        max_member_bytes: 1024 * 1024,
        max_compression_ratio: 10,
        ..ArchiveLimits::default()
    };
    let started = Instant::now();
    let err = read_with(
        &env.sevenz_backend_for("huge_stdout"),
        &archive,
        0,
        "one.png",
        None,
        &limits,
    )
    .expect_err("stdout over compression ratio cap must fail");
    assert_kind(&err, ArchiveErrorKind::BombOrQuotaExceeded);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn timeout_and_cancel_kill_the_external_process() {
    let env = MockEnv::new("timeout-cancel");
    let archive = env.archive("sleep.cbr");
    let limits = ArchiveLimits {
        external_timeout_ms: 150,
        ..ArchiveLimits::default()
    };
    let backend = env.unrar_backend_for("sleep");
    let started = Instant::now();
    let err = read_with(&backend, &archive, 0, "one.png", None, &limits)
        .expect_err("timeout must kill external CLI");
    assert!(
        matches!(
            err,
            ImageError::Archive(ArchiveErrorKind::Corrupt, _) | ImageError::Cancelled
        ),
        "timeout must surface as Corrupt/Cancelled, got {err:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));

    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_thread = cancel.clone();
    let cancel_handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        cancel_thread.store(true, Ordering::Release);
    });
    let started = Instant::now();
    let err = read_with_cancel(
        &backend,
        &archive,
        0,
        "one.png",
        None,
        &ArchiveLimits::default(),
        &cancel,
    )
    .expect_err("cancel must kill external CLI");
    cancel_handle.join().expect("cancel thread");
    assert!(
        matches!(err, ImageError::Cancelled),
        "cancel must return Cancelled, got {err:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn nonzero_exit_is_never_treated_as_success_and_maps_exact_kinds() {
    let env = MockEnv::new("exit-codes");
    let limits = ArchiveLimits::default();
    let archive = env.archive("exit.cbr");
    for (mode, expected) in [
        ("warn_exit1", ArchiveErrorKind::Corrupt),
        ("encrypted_header", ArchiveErrorKind::EncryptedHeader),
        ("missing_password", ArchiveErrorKind::PasswordRequired),
        ("wrong_password", ArchiveErrorKind::WrongPassword),
        (
            "unsupported_compression",
            ArchiveErrorKind::UnsupportedCompression,
        ),
        ("corrupt", ArchiveErrorKind::Corrupt),
    ] {
        let backend = env.sevenz_backend_for(mode);
        let err = read_with(&backend, &archive, 0, "one.png", None, &limits)
            .expect_err(&format!("{mode} must fail"));
        assert_kind(&err, expected);
    }

    // Encrypted header on listing without password must be classified, not ignored.
    let err = list_with(
        &env.sevenz_backend_for("encrypted_header"),
        &archive,
        None,
        &limits,
    )
    .expect_err("encrypted header list");
    assert_kind(&err, ArchiveErrorKind::EncryptedHeader);
}

#[test]
fn wrong_password_errors_never_contain_plaintext_password_or_p_arg() {
    let env = MockEnv::new("redaction");
    let secret = "super-secret-s3cr3t";
    let archive = env.archive("redact.cbr");
    let err = read_with(
        &env.sevenz_backend_for("error_echo_password"),
        &archive,
        0,
        "one.png",
        Some(secret),
        &ArchiveLimits::default(),
    )
    .expect_err("wrong password");
    assert_kind(&err, ArchiveErrorKind::WrongPassword);
    let text = format!("{err:?} {err}");
    assert!(
        !text.contains(secret),
        "error leaked plaintext password: {text}"
    );
    assert!(
        !text.contains(&format!("-p{secret}")),
        "error leaked -p argv: {text}"
    );
}

#[test]
fn password_with_nul_and_unsafe_member_names_are_rejected() {
    let env = MockEnv::new("name-validation");
    let backend = env.sevenz_backend_for("read_one");
    let archive = env.archive("names.cbr");
    let limits = ArchiveLimits::default();
    let err = list_with(&backend, &archive, Some("bad\0pass"), &limits).expect_err("NUL password");
    assert_kind(&err, ArchiveErrorKind::UnsafeEntryPath);
    for (raw, expected) in [
        ("-evil.png", ArchiveErrorKind::UnsafeEntryPath),
        ("@evil.png", ArchiveErrorKind::UnsafeEntryPath),
        ("../escape.png", ArchiveErrorKind::UnsafeEntryPath),
        ("a/b\0c.png", ArchiveErrorKind::UnsafeEntryPath),
    ] {
        let err = read_with(&backend, &archive, 0, raw, None, &limits)
            .expect_err("unsafe member name must be rejected before spawning");
        assert_kind(&err, expected);
    }
}

#[test]
fn multi_volume_error_is_multi_volume_unsupported_not_corrupt() {
    let env = MockEnv::new("multi-volume");
    let archive = env.archive("multi.cbr");
    let err = read_with(
        &env.sevenz_backend_for("multi_volume"),
        &archive,
        0,
        "one.png",
        None,
        &ArchiveLimits::default(),
    )
    .expect_err("multi-volume error");
    assert_kind(&err, ArchiveErrorKind::MultiVolumeUnsupported);
}

#[test]
fn version_gate_and_discovery_reject_old_or_missing_tools() {
    let env = MockEnv::new("discovery");
    let valid = env.mode_exe("7z");
    let tools = discover_external_tools(Some(&valid), &[]).expect("valid 7z discovered");
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].flavor, ExternalToolFlavor::SevenZip);
    assert_eq!(tools[0].version, (26, 0));

    for (mode, expected) in [
        ("old7z", ArchiveErrorKind::ExternalToolTooOld),
        ("old7z2", ArchiveErrorKind::ExternalToolTooOld),
        ("oldunrar", ArchiveErrorKind::ExternalToolTooOld),
        ("7zr", ArchiveErrorKind::ExternalToolTooOld),
        ("norar7z", ArchiveErrorKind::ExternalToolTooOld),
        ("unrar_no_rar", ArchiveErrorKind::ExternalToolTooOld),
    ] {
        let candidate = env.mode_exe(mode);
        let err = discover_external_tools(Some(&candidate), &[]).expect_err(mode);
        assert_kind(&err, expected);
    }

    let missing = env.dir().join("no-such-tool.exe");
    let err = discover_external_tools(Some(&missing), &[]).expect_err("missing explicit tool");
    assert_kind(&err, ArchiveErrorKind::ExternalToolMissing);

    // Discovery with no injected candidates may legitimately find a host-installed extractor
    // (CI runners ship 7-Zip 26.x). Whatever it returns must still satisfy the version gate and
    // never be `7zr`; on hosts without one the error must be `Missing`.
    match discover_external_tools(None, &[]) {
        Ok(tools) => {
            assert!(
                !tools.is_empty(),
                "discovery must not report an empty tool list"
            );
            for tool in &tools {
                assert!(
                    tool.version >= tool.flavor.minimum_version(),
                    "discovered tool below minimum version: {tool:?}"
                );
                let name = tool
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                assert_ne!(name, "7zr", "7zr must never be discovered: {tool:?}");
            }
        }
        Err(err) => assert_kind(&err, ArchiveErrorKind::ExternalToolMissing),
    }

    // Explicit bad path must never silently fall back to another candidate.
    let err = discover_external_tools(Some(&missing), std::slice::from_ref(&valid))
        .expect_err("explicit bad path must not fall back");
    assert_kind(&err, ArchiveErrorKind::ExternalToolMissing);

    // A 7zr binary is rejected even by file name alone and by its lack of RAR support.
    let sevenzr = env.mode_exe("7zr");
    let err = discover_external_tools(Some(&sevenzr), &[]).expect_err("7zr rejected");
    assert_kind(&err, ArchiveErrorKind::ExternalToolTooOld);
}

#[test]
fn composite_routes_builtin_formats_natively_and_rar_external() {
    let env = MockEnv::new("composite");
    let limits = ArchiveLimits {
        external_timeout_ms: 2_000,
        ..ArchiveLimits::default()
    };

    // Build a tiny real ZIP fixture to prove the built-in route.
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("pages/a.png", opts).expect("zip start");
    writer.write_all(b"builtin-png").expect("zip write");
    let zip_bytes = writer.finish().expect("zip finish").into_inner();
    let zip_path = env.dir().join("builtin.zip");
    fs::write(&zip_path, &zip_bytes).expect("write zip");

    let composite = CompositeArchiveBackend::with_external_tool_path(env.dir().join("absent.exe"));
    let cancel = AtomicBool::new(false);
    let zip_listing = composite
        .list_archive(&zip_path, ArchiveFormat::Zip, &[], &[], &limits, &cancel)
        .expect("zip lists natively");
    assert!(!zip_listing.used_external_tool);
    assert_eq!(zip_listing.entries[0].display_name, "a.png");
    let zip_bytes_read = composite
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: zip_path,
                format: ArchiveFormat::Zip,
                nested_chain: Vec::new(),
                entry_id: zip_listing.entries[0].id,
                raw_name: zip_listing.entries[0].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &limits,
            &cancel,
        )
        .expect("zip reads natively");
    assert_eq!(zip_bytes_read, b"builtin-png");

    // RAR routes through the external mock CLI.
    let rar_path = env.archive("book.cbr");
    let discovered = composite.with_tool_override(ExternalToolInfo {
        path: env.mode_exe("rar_list_unrar"),
        flavor: ExternalToolFlavor::UnRar,
        version: (7, 30),
    });
    let rar_listing = discovered
        .list_archive(&rar_path, ArchiveFormat::Rar, &[], &[], &limits, &cancel)
        .expect("rar lists externally");
    assert!(rar_listing.used_external_tool);
    assert_eq!(rar_listing.entries[0].display_name, "预览 01.png");
}

#[test]
fn composite_without_any_tool_reports_missing_for_rar_only() {
    let env = MockEnv::new("composite-missing");
    let missing = env.dir().join("absent.exe");
    let composite = CompositeArchiveBackend::with_external_tool_path(missing);
    let cancel = AtomicBool::new(false);
    let err = composite
        .list_archive(
            &env.archive("book.cbr"),
            ArchiveFormat::Rar,
            &[],
            &[],
            &ArchiveLimits::default(),
            &cancel,
        )
        .expect_err("missing external tool for RAR");
    assert_kind(&err, ArchiveErrorKind::ExternalToolMissing);
    // Built-in formats still fail only on the actual archive bytes, not the missing tool.
    let zip_path = env.archive("not-really.zip");
    let err = composite
        .list_archive(
            &zip_path,
            ArchiveFormat::Zip,
            &[],
            &[],
            &ArchiveLimits::default(),
            &cancel,
        )
        .expect_err("garbage zip fails in builtin layer");
    assert!(
        !matches!(
            &err,
            ImageError::Archive(ArchiveErrorKind::ExternalToolMissing, _)
        ),
        "builtin route must not require external tool, got {err:?}"
    );
}

#[test]
fn argv_protocol_never_uses_p_minus_on_7z_and_always_has_terminator() {
    let env = MockEnv::new("argv-protocol");
    let archive = Path::new("book.cbr");
    let sevenz = env.sevenz_backend_for("read_one");
    let unrar = env.unrar_backend_for("read_unrar");

    // 7-Zip listing without a password: never passes `-p-` (that would mean the password
    // is literally "-"); `--` must terminate options before the archive path.
    let sevenz_list = sevenz
        .list_argv(archive, None)
        .unwrap_or_else(|err| panic!("7z list argv: {err:?}"));
    assert!(!sevenz_list.iter().any(|a| a == "-p-"));
    assert!(sevenz_list.iter().any(|a| a == "l"));
    assert!(sevenz_list.iter().any(|a| a == "-slt"));
    assert!(sevenz_list.iter().any(|a| a == "-tRar"));
    let dash_pos = sevenz_list
        .iter()
        .position(|a| a == "--")
        .unwrap_or_else(|| panic!("7z list argv must include --"));
    assert_eq!(dash_pos + 2, sevenz_list.len());
    assert_eq!(sevenz_list[dash_pos + 1], "book.cbr");

    // 7-Zip listing with a password: exactly one `-p{pw}` argument.
    let sevenz_pw = sevenz
        .list_argv(archive, Some(b"p@ss word"))
        .unwrap_or_else(|err| panic!("7z list argv with password: {err:?}"));
    assert_eq!(
        sevenz_pw
            .iter()
            .filter(|a| a.as_os_str() == "-pp@ss word")
            .count(),
        1
    );
    assert!(sevenz_pw.iter().any(|a| a == "--"));

    // 7-Zip member read: stdout-only `e -so`, never bare `e`/`x`.
    let sevenz_read = sevenz
        .read_argv(archive, "pages/预览 01.png", None)
        .unwrap_or_else(|err| panic!("7z read argv: {err:?}"));
    assert!(sevenz_read.iter().any(|a| a == "e"));
    assert!(sevenz_read.iter().any(|a| a == "-so"));
    assert!(!sevenz_read.iter().any(|a| a == "x"));
    assert!(sevenz_read.iter().any(|a| a == "-ssc-"));
    assert!(sevenz_read.iter().any(|a| a == "-spd"));
    let dash = sevenz_read
        .iter()
        .position(|a| a == "--")
        .unwrap_or_else(|| panic!("7z read argv must include --"));
    assert_eq!(dash + 3, sevenz_read.len());
    assert_eq!(sevenz_read[dash + 1], "book.cbr");
    assert_eq!(sevenz_read[dash + 2], "pages/预览 01.png");

    // UnRAR listing: `lt -scu` and `-p-` when no password, `--` before the archive.
    let unrar_list = unrar
        .list_argv(archive, None)
        .unwrap_or_else(|err| panic!("unrar list argv: {err:?}"));
    assert!(unrar_list.iter().any(|a| a == "lt"));
    assert!(unrar_list.iter().any(|a| a == "-scu"));
    assert!(unrar_list.iter().any(|a| a == "-p-"));
    let dash = unrar_list
        .iter()
        .position(|a| a == "--")
        .unwrap_or_else(|| panic!("unrar list argv must include --"));
    assert_eq!(dash + 2, unrar_list.len());

    // UnRAR member read: stdout-only `p -inul -scu`, never an extraction command.
    let unrar_read = unrar
        .read_argv(archive, "pages/one.png", Some(b"secret"))
        .unwrap_or_else(|err| panic!("unrar read argv: {err:?}"));
    assert!(unrar_read.iter().any(|a| a == "p"));
    assert!(unrar_read.iter().any(|a| a == "-inul"));
    assert!(unrar_read.iter().any(|a| a == "-psecret"));
    assert!(
        !unrar_read
            .iter()
            .any(|a| a == "x" || a == "e" || a == "-o+")
    );
    let dash = unrar_read
        .iter()
        .position(|a| a == "--")
        .unwrap_or_else(|| panic!("unrar read argv must include --"));
    assert_eq!(dash + 3, unrar_read.len());
}
