// SPDX-License-Identifier: GPL-3.0-only
//! Local rotating file logging, path redaction, sanitized diagnostics export, and synchronous panic crash dumps.

pub mod diagnostics;

use std::any::Any;
use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use flexi_logger::writers::FileLogWriter;
use flexi_logger::{
    Age, Cleanup, Criterion, FileSpec, LogSpecification, Logger, LoggerHandle, Naming,
};

const LOG_BASENAME: &str = "rookieview";
const MAX_LOG_FILE_BYTES: u64 = 5 * 1024 * 1024;
const KEEP_LOG_FILES: usize = 14;
const MAX_CRASH_REPORTS: usize = 10;
const DEBUG_LOG_SPEC: &str = "warn,rv=debug";

static ACTIVE_LOGGER: Mutex<Option<LoggerHandle>> = Mutex::new(None);

/// Guard keeping the active file logger alive and flushing buffered output on drop.
pub struct LogGuard {
    handle: LoggerHandle,
}

impl LogGuard {
    /// Flushes any buffered log records to disk immediately.
    pub fn flush(&self) {
        self.handle.flush();
    }
}

impl Drop for LogGuard {
    fn drop(&mut self) {
        self.handle.flush();
    }
}

/// Structured context written into a synchronous panic crash report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashContext {
    pub app_version: String,
    pub os: String,
    pub gpu_backend: String,
    pub is_portable: bool,
    pub thread_name: String,
    pub location: String,
    pub payload: String,
    pub backtrace: String,
}

fn log_rotation_criterion() -> Criterion {
    Criterion::AgeOrSize(Age::Day, MAX_LOG_FILE_BYTES)
}

/// Initializes or reconfigures local daily- and size-rotating logging in `logs_dir`.
///
/// Logs rotate daily or at 5 MiB (whichever comes first), keeping up to 14 rotated
/// files. Normal mode logs at `Info`; debug mode (`debug_log` is `true` or
/// `RV_LOG=debug`/`trace`) keeps third-party dependencies at `Warn` while elevating
/// `rv_*` targets to `Debug`. Emits an initial environment summary line.
pub fn init_logging(logs_dir: &Path, debug_log: bool) -> Result<LogGuard, String> {
    fs::create_dir_all(logs_dir).map_err(|err| {
        format!(
            "failed to create logs directory {}: {err}",
            logs_dir.display()
        )
    })?;

    let rv_log_env = std::env::var("RV_LOG").ok();
    let debug_enabled = resolve_debug_enabled(debug_log, rv_log_env.as_deref());
    let spec = build_log_specification(debug_enabled)?;

    let file_spec = FileSpec::default()
        .directory(logs_dir)
        .basename(LOG_BASENAME)
        .suppress_timestamp();
    let naming = Naming::TimestampsCustomFormat {
        current_infix: Some(""),
        format: "r%Y-%m-%d_%H-%M-%S",
    };

    let mut active = ACTIVE_LOGGER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let handle = match active.as_ref() {
        Some(existing) => {
            let flwb = FileLogWriter::builder(file_spec)
                .rotate(
                    log_rotation_criterion(),
                    naming,
                    Cleanup::KeepLogFiles(KEEP_LOG_FILES),
                )
                .append()
                .cleanup_in_background_thread(false);
            existing
                .reset_flw(&flwb)
                .map_err(|err| format!("failed to reconfigure file logger: {err}"))?;
            existing.set_new_spec(spec);
            existing.clone()
        }
        None => {
            let started = Logger::with(spec)
                .log_to_file(file_spec)
                .rotate(
                    log_rotation_criterion(),
                    naming,
                    Cleanup::KeepLogFiles(KEEP_LOG_FILES),
                )
                .append()
                .cleanup_in_background_thread(false)
                .start()
                .map_err(|err| format!("failed to start file logger: {err}"))?;
            *active = Some(started.clone());
            started
        }
    };
    drop(active);

    let mode = if detect_portable_mode() {
        "portable"
    } else {
        "installed"
    };
    log::info!(
        "RookieView starting: version={} os={} arch={} mode={} debug={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        mode,
        debug_enabled
    );
    if debug_enabled {
        log::info!(
            "Debug logging enabled: full unredacted file paths may be recorded for diagnostics."
        );
    }
    handle.flush();

    Ok(LogGuard { handle })
}

/// Redacts file paths for normal logging while keeping extensions for diagnostics.
///
/// When `debug_log` is `false`, parent directories and file stems are stripped,
/// returning `"<redacted>.<ext>"` (or `"<redacted>"` when there is no extension).
/// When `debug_log` is `true`, the full path string is returned unchanged.
pub fn redact_path_for_log(path: &Path, debug_log: bool) -> String {
    if debug_log {
        return path.to_string_lossy().into_owned();
    }
    match path.extension() {
        Some(ext) if !ext.is_empty() => format!("<redacted>.{}", ext.to_string_lossy()),
        _ => "<redacted>".to_owned(),
    }
}

/// Writes a crash report file under `logs_dir` and prunes older reports beyond 10 files.
pub fn write_crash_report(logs_dir: &Path, ctx: &CrashContext) -> io::Result<PathBuf> {
    fs::create_dir_all(logs_dir)?;

    let timestamp = format_utc_timestamp(SystemTime::now());
    let (path, mut file) = create_unique_crash_file(logs_dir, &timestamp)?;
    let mode = if ctx.is_portable {
        "portable"
    } else {
        "installed"
    };

    writeln!(file, "RookieView Crash Report")?;
    writeln!(file, "Timestamp (UTC): {timestamp}")?;
    writeln!(file, "Version: {}", ctx.app_version)?;
    writeln!(file, "OS: {}", ctx.os)?;
    writeln!(file, "Mode: {mode}")?;
    writeln!(file, "GPU Backend: {}", ctx.gpu_backend)?;
    writeln!(file, "Thread: {}", ctx.thread_name)?;
    writeln!(file, "Location: {}", ctx.location)?;
    writeln!(file, "Payload: {}", ctx.payload)?;
    writeln!(file)?;
    writeln!(file, "Backtrace:")?;
    writeln!(file, "{}", ctx.backtrace)?;
    file.flush()?;

    prune_old_crash_reports(logs_dir, &path)?;
    Ok(path)
}

/// Installs a process-wide panic hook that writes a synchronous crash dump and chains to the prior hook.
pub fn install_panic_hook(logs_dir: PathBuf, app_version: &'static str, is_portable: bool) {
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let thread_name = std::thread::current()
            .name()
            .unwrap_or("<unnamed>")
            .to_owned();
        let location = panic_info.location().map_or_else(
            || "<unknown>".to_owned(),
            |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        let payload = extract_panic_payload(panic_info.payload());
        let backtrace = Backtrace::force_capture().to_string();

        let ctx = CrashContext {
            app_version: app_version.to_owned(),
            os: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
            gpu_backend: "unknown".to_owned(),
            is_portable,
            thread_name,
            location,
            payload,
            backtrace,
        };

        let _ = write_crash_report(&logs_dir, &ctx);
        previous_hook(panic_info);
    }));
}

fn resolve_debug_enabled(debug_log: bool, rv_log_env: Option<&str>) -> bool {
    debug_log
        || rv_log_env.is_some_and(|value| {
            let trimmed = value.trim();
            trimmed.eq_ignore_ascii_case("debug") || trimmed.eq_ignore_ascii_case("trace")
        })
}

fn build_log_specification(debug_enabled: bool) -> Result<LogSpecification, String> {
    if debug_enabled {
        LogSpecification::parse(DEBUG_LOG_SPEC)
            .map_err(|err| format!("failed to parse debug log spec '{DEBUG_LOG_SPEC}': {err}"))
    } else {
        Ok(LogSpecification::info())
    }
}

fn detect_portable_mode() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("portable.flag").exists()))
        .unwrap_or(false)
}

fn extract_panic_payload(payload: &(dyn Any + Send)) -> String {
    if let Some(msg) = payload.downcast_ref::<&str>() {
        (*msg).to_owned()
    } else if let Some(msg) = payload.downcast_ref::<String>() {
        msg.clone()
    } else {
        "<non-string panic payload>".to_owned()
    }
}

fn create_unique_crash_file(logs_dir: &Path, timestamp: &str) -> io::Result<(PathBuf, fs::File)> {
    let base_path = logs_dir.join(format!("crash-{timestamp}.log"));
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&base_path)
    {
        Ok(file) => return Ok((base_path, file)),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err),
    }

    for seq in 1..=9999_u32 {
        let candidate = logs_dir.join(format!("crash-{timestamp}-{seq:04}.log"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }

    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "exhausted unique crash report filenames within the same second",
    ))
}

fn prune_old_crash_reports(logs_dir: &Path, newest_path: &Path) -> io::Result<()> {
    let mut existing = Vec::new();
    for entry in fs::read_dir(logs_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path == newest_path || !is_crash_log_file(&path) {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(UNIX_EPOCH);
        let sort_key = crash_file_sort_key(&path, modified);
        existing.push((sort_key, path));
    }

    if existing.len() < MAX_CRASH_REPORTS {
        return Ok(());
    }

    existing.sort_by(|a, b| a.0.cmp(&b.0));
    let remove_count = existing.len() - (MAX_CRASH_REPORTS - 1);
    for (_, old_path) in existing.into_iter().take(remove_count) {
        let _ = fs::remove_file(old_path);
    }
    Ok(())
}

fn is_crash_log_file(path: &Path) -> bool {
    path.is_file()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("crash-") && name.ends_with(".log"))
}

fn crash_file_sort_key(
    path: &Path,
    modified: SystemTime,
) -> (Option<(String, u32)>, SystemTime, String) {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    let parsed = parse_crash_filename(&file_name);
    (parsed, modified, file_name)
}

fn is_utc_timestamp_stem(stem: &str) -> bool {
    let Some((date, time)) = stem.split_once('-') else {
        return false;
    };
    date.len() == 8
        && time.len() == 6
        && date.bytes().all(|b| b.is_ascii_digit())
        && time.bytes().all(|b| b.is_ascii_digit())
}

fn parse_crash_filename(file_name: &str) -> Option<(String, u32)> {
    let stem = file_name.strip_prefix("crash-")?.strip_suffix(".log")?;
    if stem.len() == 15 && is_utc_timestamp_stem(stem) {
        return Some((stem.to_owned(), 0));
    }
    if stem.len() == 20 {
        let (ts_part, seq_part) = stem.rsplit_once('-')?;
        if ts_part.len() == 15
            && seq_part.len() == 4
            && is_utc_timestamp_stem(ts_part)
            && let Ok(seq) = seq_part.parse::<u32>()
        {
            return Some((ts_part.to_owned(), seq));
        }
    }
    None
}

pub(super) fn format_utc_timestamp(now: SystemTime) -> String {
    let total_secs = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    let days = (total_secs / 86_400) as i64;
    let secs_of_day = total_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// Converts days since 1970-01-01 to proleptic Gregorian `(year, month, day)`.
///
/// Uses Howard Hinnant's civil-from-days algorithm so timestamp formatting
/// stays pure `std` without adding external time dependencies.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use log::Level;

    use super::{
        build_log_specification, civil_from_days, parse_crash_filename, resolve_debug_enabled,
    };

    #[test]
    fn civil_date_matches_unix_epoch_and_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_805), (2026, 12, 18));
    }

    #[test]
    fn parse_crash_filename_orders_base_before_suffixed() {
        let base = parse_crash_filename("crash-20261218-123602.log");
        let first = parse_crash_filename("crash-20261218-123602-0001.log");
        let second = parse_crash_filename("crash-20261218-123602-0002.log");
        assert!(base.is_some());
        assert!(first.is_some());
        assert!(second.is_some());
        assert!(base < first);
        assert!(first < second);
    }

    #[test]
    fn resolve_debug_enabled_checks_flag_and_rv_log() {
        assert!(!resolve_debug_enabled(false, None));
        assert!(!resolve_debug_enabled(false, Some("info")));
        assert!(resolve_debug_enabled(false, Some("debug")));
        assert!(resolve_debug_enabled(false, Some("DEBUG")));
        assert!(resolve_debug_enabled(true, None));
    }

    #[test]
    fn debug_log_spec_enables_rv_debug_and_keeps_dependencies_at_warn() {
        let spec = match build_log_specification(true) {
            Ok(spec) => spec,
            Err(err) => panic!("debug log spec must build: {err}"),
        };
        for module in ["rv_core", "rv_image", "rv_render", "rv_ui", "rv_app"] {
            assert!(
                spec.enabled(Level::Debug, module),
                "{module} debug should be enabled"
            );
            assert!(
                spec.enabled(Level::Info, module),
                "{module} info should be enabled"
            );
        }
        for module in ["wgpu_core", "naga", "gpui", "image"] {
            assert!(
                !spec.enabled(Level::Debug, module),
                "{module} debug should be filtered"
            );
            assert!(
                spec.enabled(Level::Warn, module),
                "{module} warn should remain enabled"
            );
        }
    }

    #[test]
    fn info_log_spec_keeps_global_info_filter() {
        let spec = match build_log_specification(false) {
            Ok(spec) => spec,
            Err(err) => panic!("info log spec must build: {err}"),
        };
        assert!(spec.enabled(Level::Info, "rv_app"));
        assert!(spec.enabled(Level::Info, "wgpu_core"));
        assert!(!spec.enabled(Level::Debug, "rv_app"));
        assert!(!spec.enabled(Level::Debug, "wgpu_core"));
    }

    #[test]
    fn rotation_policy_uses_daily_or_five_mib_and_keeps_14_files() {
        assert_eq!(super::KEEP_LOG_FILES, 14);
        assert_eq!(super::MAX_LOG_FILE_BYTES, 5 * 1024 * 1024);
        assert!(matches!(
            super::log_rotation_criterion(),
            super::Criterion::AgeOrSize(super::Age::Day, super::MAX_LOG_FILE_BYTES)
        ));
    }

    #[test]
    fn age_or_size_writer_rotates_on_size_and_prunes_beyond_14_rotated_files() {
        use flexi_logger::DeferredNow;
        use flexi_logger::writers::LogWriter;
        use std::sync::atomic::{AtomicUsize, Ordering};

        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rv_log_rotate_14_{}_{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("create temp log dir: {e}"));

        let file_spec = super::FileSpec::default()
            .directory(&dir)
            .basename(super::LOG_BASENAME)
            .suppress_timestamp();
        let naming = super::Naming::TimestampsCustomFormat {
            current_infix: Some(""),
            format: "r%Y-%m-%d_%H-%M-%S",
        };
        let writer = super::FileLogWriter::builder(file_spec)
            .rotate(
                super::Criterion::AgeOrSize(super::Age::Day, 64),
                naming,
                super::Cleanup::KeepLogFiles(super::KEEP_LOG_FILES),
            )
            .append()
            .cleanup_in_background_thread(false)
            .try_build()
            .unwrap_or_else(|e| panic!("build FileLogWriter: {e}"));

        let mut now = DeferredNow::new();
        let payload = "X".repeat(80);
        for idx in 0..20 {
            let msg = format!("line-{idx:02}-{payload}");
            writer
                .write(
                    &mut now,
                    &log::Record::builder()
                        .args(format_args!("{msg}"))
                        .level(log::Level::Info)
                        .target("rv_app::logging_test")
                        .build(),
                )
                .unwrap_or_else(|e| panic!("write log record {idx}: {e}"));
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        writer
            .flush()
            .unwrap_or_else(|e| panic!("flush FileLogWriter: {e}"));
        drop(writer);

        let mut rotated = Vec::new();
        let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("read temp log dir: {e}"));
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("rookieview_r") && name.ends_with(".log") {
                rotated.push(name);
            }
        }
        assert!(
            !rotated.is_empty(),
            "expected rotated rookieview_r*.log files in {}",
            dir.display()
        );
        assert!(
            rotated.len() <= super::KEEP_LOG_FILES,
            "rotated files {} exceeded KEEP_LOG_FILES={}: {rotated:?}",
            rotated.len(),
            super::KEEP_LOG_FILES
        );
        assert!(dir.join("rookieview.log").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
