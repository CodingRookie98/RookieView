// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_app::logging::{CrashContext, init_logging, redact_path_for_log, write_crash_report};
use rv_app::platform::resolve_app_paths;

static LOGGING_TEST_LOCK: Mutex<()> = Mutex::new(());

struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(prefix: &str) -> io::Result<Self> {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "rv_logging_test_{prefix}_{}_{}_{}",
            std::process::id(),
            nanos,
            id
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn portable_and_system_paths_resolve_logs_dir_correctly() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("paths")?;
    let exe_path = dir.path().join("rookieview.exe");
    fs::write(&exe_path, b"")?;

    let system_paths = resolve_app_paths(&exe_path);
    assert!(!system_paths.is_portable);

    #[cfg(target_os = "windows")]
    {
        assert!(
            system_paths
                .logs_dir
                .ends_with(Path::new("RookieView").join("logs"))
        );
        if let Some(local_app_data) = dirs::data_local_dir() {
            assert_eq!(
                system_paths.logs_dir,
                local_app_data.join("RookieView").join("logs")
            );
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        assert!(
            system_paths
                .logs_dir
                .ends_with(Path::new("rookieview").join("logs"))
        );
        if let Some(base) = dirs::state_dir().or_else(dirs::data_local_dir) {
            assert_eq!(system_paths.logs_dir, base.join("rookieview").join("logs"));
        }
    }

    fs::write(dir.path().join("portable.flag"), b"")?;
    let portable_paths = resolve_app_paths(&exe_path);
    let expected_data = dir.path().join("data");
    assert!(portable_paths.is_portable);
    assert_eq!(portable_paths.config_dir, expected_data);
    assert_eq!(portable_paths.cache_dir, expected_data);
    assert_eq!(portable_paths.data_dir, expected_data);
    assert_eq!(portable_paths.logs_dir, expected_data.join("logs"));
    Ok(())
}

#[test]
fn redact_path_hides_directory_and_filename_by_default() {
    let with_ext = Path::new("/Users/alice/secret_album/private_holiday.jpg");
    let redacted_ext = redact_path_for_log(with_ext, false);
    assert_eq!(redacted_ext, "<redacted>.jpg");
    assert!(!redacted_ext.contains("alice"));
    assert!(!redacted_ext.contains("secret_album"));
    assert!(!redacted_ext.contains("private_holiday"));

    let without_ext = Path::new("/home/alice/dir.with.dots/no_extension_file");
    let redacted_no_ext = redact_path_for_log(without_ext, false);
    assert_eq!(redacted_no_ext, "<redacted>");

    let dotfile = Path::new("/home/alice/.secret_token");
    assert_eq!(redact_path_for_log(dotfile, false), "<redacted>");
}

#[test]
fn redact_path_preserves_diagnostic_path_when_debug_enabled() {
    let sample = Path::new("/Users/alice/secret_album/private_holiday.webp");
    assert_eq!(
        redact_path_for_log(sample, true),
        sample.to_string_lossy().as_ref()
    );
}

#[test]
fn write_crash_report_creates_crash_file_and_prunes_beyond_ten() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("crash_prune")?;
    let logs_dir = dir.path().join("logs");

    let mut written_paths = Vec::new();
    for idx in 0..12 {
        let ctx = CrashContext {
            app_version: "0.1.0".to_owned(),
            os: "windows/x86_64".to_owned(),
            gpu_backend: "dx12".to_owned(),
            is_portable: idx % 2 == 0,
            thread_name: "main".to_owned(),
            location: "crates/rv-app/src/main.rs:42:5".to_owned(),
            payload: format!("synthetic panic #{idx}"),
            backtrace: format!("0: frame_{idx}"),
        };
        let path = write_crash_report(&logs_dir, &ctx)?;
        written_paths.push(path);
    }

    let crash_files: Vec<PathBuf> = fs::read_dir(&logs_dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with("crash-") && name.ends_with(".log"))
        })
        .collect();

    assert_eq!(crash_files.len(), 10);

    let latest_path = &written_paths[11];
    assert!(latest_path.exists(), "newest crash report must be retained");
    let latest_contents = fs::read_to_string(latest_path)?;
    assert!(latest_contents.contains("0.1.0"));
    assert!(latest_contents.contains("windows/x86_64"));
    assert!(latest_contents.contains("dx12"));
    assert!(latest_contents.contains("installed"));
    assert!(latest_contents.contains("main"));
    assert!(latest_contents.contains("crates/rv-app/src/main.rs:42:5"));
    assert!(latest_contents.contains("synthetic panic #11"));
    assert!(latest_contents.contains("0: frame_11"));

    let mut all_contents = String::new();
    for path in &crash_files {
        all_contents.push_str(&fs::read_to_string(path)?);
    }
    assert!(!all_contents.contains("synthetic panic #0\n"));
    assert!(!all_contents.contains("synthetic panic #1\n"));
    assert!(all_contents.contains("synthetic panic #2\n"));
    assert!(all_contents.contains("synthetic panic #11\n"));

    Ok(())
}

#[test]
fn init_logging_creates_log_file_and_handles_reinit() -> Result<(), Box<dyn Error>> {
    let _serial = LOGGING_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = TempTestDir::new("init_logging")?;
    let info_logs_dir = dir.path().join("info_logs");
    let debug_logs_dir = dir.path().join("debug_logs");

    {
        let guard = init_logging(&info_logs_dir, false)?;
        log::info!("info-visible-marker");
        log::debug!("debug-hidden-marker");
        log::debug!(target: "rv_app", "rv-debug-hidden-marker");
        log::info!(target: "wgpu_core", "dependency-info-visible-marker");
        guard.flush();
    }

    let info_log_path = info_logs_dir.join("rookieview.log");
    assert!(info_log_path.exists());
    let info_content = fs::read_to_string(&info_log_path)?;
    assert!(info_content.contains("info-visible-marker"));
    assert!(!info_content.contains("debug-hidden-marker"));
    assert!(!info_content.contains("rv-debug-hidden-marker"));
    assert!(info_content.contains("dependency-info-visible-marker"));

    {
        let guard = init_logging(&debug_logs_dir, true)?;
        log::debug!(target: "rv_app", "debug-visible-marker");
        guard.flush();
    }

    let debug_log_path = debug_logs_dir.join("rookieview.log");
    assert!(debug_log_path.exists());
    let debug_content = fs::read_to_string(&debug_log_path)?;
    assert!(debug_content.contains("debug-visible-marker"));

    Ok(())
}

#[test]
fn debug_logging_records_rv_debug_and_filters_non_rv_debug_targets() -> Result<(), Box<dyn Error>> {
    let _serial = LOGGING_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = TempTestDir::new("debug_filter")?;
    let logs_dir = dir.path().join("logs");

    {
        let guard = init_logging(&logs_dir, true)?;
        log::debug!(target: "rv_core::reading", "rv-core-debug-marker");
        log::debug!(target: "rv_image::exif", "rv-image-debug-marker");
        log::debug!(target: "rv_render::viewport", "rv-render-debug-marker");
        log::debug!(target: "rv_ui::chrome", "rv-ui-debug-marker");
        log::debug!(target: "rv_app::logging", "rv-app-debug-marker");
        log::debug!(target: "wgpu_core::device", "wgpu-debug-marker");
        log::debug!(target: "naga::front", "naga-debug-marker");
        log::warn!(target: "wgpu_core::device", "wgpu-warn-marker");
        guard.flush();
    }

    let log_path = logs_dir.join("rookieview.log");
    assert!(log_path.exists());
    let content = fs::read_to_string(&log_path)?;
    for marker in [
        "rv-core-debug-marker",
        "rv-image-debug-marker",
        "rv-render-debug-marker",
        "rv-ui-debug-marker",
        "rv-app-debug-marker",
        "wgpu-warn-marker",
    ] {
        assert!(content.contains(marker), "missing marker: {marker}");
    }
    assert!(!content.contains("wgpu-debug-marker"));
    assert!(!content.contains("naga-debug-marker"));

    Ok(())
}
