// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_app::logging::diagnostics::{DiagnosticsExportRequest, export_sanitized_diagnostics_zip};
use rv_app::logging::{CrashContext, init_logging, redact_path_for_log, write_crash_report};
use rv_app::platform::display_icc::{MonitorIccProfile, MonitorIccState};
use rv_app::platform::resolve_app_paths;
use rv_core::{AppConfig, LanguagePreference, ThemePreference};
use std::io::Read;
use zip::ZipArchive;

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

#[test]
fn export_sanitized_diagnostics_zip_redacts_paths_skips_symlinks_and_avoids_overwrite()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("diagnostics_zip")?;
    let logs_dir = dir.path().join("logs");
    fs::create_dir_all(&logs_dir)?;

    let secret_folder_a = PathBuf::from(r"C:\Users\Alice\Pictures\TopSecretVacation");
    let secret_folder_b = PathBuf::from("/home/alice/private-raw-archive");

    // Create 16 rookieview*.log files and 12 crash-*.log files so limits (14 + 10) are exercised.
    for i in 0..16_u64 {
        let log_path = logs_dir.join(format!("rookieview_r2026-12-{:02}_00-00-00.log", i + 1));
        fs::write(&log_path, format!("log entry {i}\n"))?;
    }
    fs::write(logs_dir.join("rookieview.log"), b"active rookieview log\n")?;
    for i in 0..12_u64 {
        let crash_path = logs_dir.join(format!("crash-20261225-0000{:02}.log", i));
        fs::write(&crash_path, format!("crash report {i}\n"))?;
    }
    // Unrelated file should not be packaged under logs/.
    fs::write(logs_dir.join("unrelated.txt"), b"should not be included")?;

    // Symlink inside logs_dir must be strictly skipped.
    let external_secret = dir.path().join("secret_outside.txt");
    fs::write(&external_secret, b"DO_NOT_LEAK_SYMLINK_TARGET")?;
    let symlink_path = logs_dir.join("rookieview_symlink.log");
    #[cfg(windows)]
    let symlink_created =
        std::os::windows::fs::symlink_file(&external_secret, &symlink_path).is_ok();
    #[cfg(unix)]
    let symlink_created = std::os::unix::fs::symlink(&external_secret, &symlink_path).is_ok();

    let cfg = AppConfig {
        language: LanguagePreference::Explicit("zh-CN".to_owned()),
        theme: ThemePreference::Dark,
        debug_log: true,
        photo_folders: vec![secret_folder_a, secret_folder_b],
        ..AppConfig::default()
    };
    let req = DiagnosticsExportRequest {
        logs_dir,
        app_version: "0.2.3".to_owned(),
        os_arch: "windows/x86_64".to_owned(),
        is_portable: true,
        gpu_backend: "dx12".to_owned(),
        libraw_status: "loaded (0.22.3)".to_owned(),
        config: cfg,
        monitor_icc: MonitorIccProfile::unavailable(MonitorIccState::Missing),
    };

    let zip_path_1 = export_sanitized_diagnostics_zip(&req)?;
    assert!(zip_path_1.exists());
    let name_1 = zip_path_1
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    assert!(name_1.starts_with("rookieview-diagnostics-"));
    assert!(name_1.ends_with(".zip"));

    // Exporting again immediately must never overwrite the first archive.
    let zip_path_2 = export_sanitized_diagnostics_zip(&req)?;
    assert!(zip_path_2.exists());
    assert_ne!(zip_path_1, zip_path_2);

    let file = fs::File::open(&zip_path_1)?;
    let mut archive = ZipArchive::new(file)?;

    let mut summary = String::new();
    archive
        .by_name("summary.txt")?
        .read_to_string(&mut summary)?;
    assert!(summary.contains("0.2.3"));
    assert!(summary.contains("windows/x86_64"));
    assert!(summary.contains("portable"));
    assert!(summary.contains("dx12"));
    assert!(summary.contains("loaded (0.22.3)"));
    assert!(summary.contains("本次包含 debug 模式日志，上传前请检查路径隐私"));
    assert!(summary.contains("Color Management Mode: srgb"), "{summary}");
    assert!(summary.contains("Monitor ICC: missing"), "{summary}");

    let mut config_json = String::new();
    archive
        .by_name("config-sanitized.json")?
        .read_to_string(&mut config_json)?;
    let parsed_cfg: serde_json::Value = serde_json::from_str(&config_json)?;
    assert_eq!(parsed_cfg["photo_folders_count"], 2);
    assert!(parsed_cfg.get("photo_folders").is_none());
    assert_eq!(parsed_cfg["color_management_mode"], "srgb");
    assert_eq!(parsed_cfg["monitor_icc_available"], false);

    let mut log_entries = Vec::new();
    let mut crash_entries = Vec::new();
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx)?;
        let entry_name = entry.name()?.into_owned();
        let mut buf = String::new();
        entry.read_to_string(&mut buf)?;
        assert!(
            !buf.contains("TopSecretVacation"),
            "raw path leaked in {entry_name}"
        );
        assert!(
            !buf.contains("private-raw-archive"),
            "raw path leaked in {entry_name}"
        );
        if symlink_created {
            assert_ne!(entry_name, "logs/rookieview_symlink.log");
            assert!(!buf.contains("DO_NOT_LEAK_SYMLINK_TARGET"));
        }
        assert_ne!(entry_name, "logs/unrelated.txt");
        if entry_name.starts_with("logs/rookieview") {
            log_entries.push(entry_name);
        } else if entry_name.starts_with("logs/crash-") {
            crash_entries.push(entry_name);
        }
    }
    assert_eq!(log_entries.len(), 14);
    assert_eq!(crash_entries.len(), 10);
    assert!(log_entries.contains(&"logs/rookieview.log".to_owned()));

    // Exporting with debug_log=false omits the debug-privacy warning and uses "installed" mode.
    let quiet_req = DiagnosticsExportRequest {
        logs_dir: dir.path().join("quiet_logs"),
        app_version: "0.2.3".to_owned(),
        os_arch: "linux/x86_64".to_owned(),
        is_portable: false,
        gpu_backend: "vulkan".to_owned(),
        libraw_status: "missing".to_owned(),
        config: AppConfig::default(),
        monitor_icc: MonitorIccProfile::unavailable(MonitorIccState::Unsupported),
    };
    let quiet_zip = export_sanitized_diagnostics_zip(&quiet_req)?;
    let mut quiet_archive = ZipArchive::new(fs::File::open(&quiet_zip)?)?;
    let mut quiet_summary = String::new();
    quiet_archive
        .by_name("summary.txt")?
        .read_to_string(&mut quiet_summary)?;
    assert!(!quiet_summary.contains("本次包含 debug 模式日志"));
    assert!(quiet_summary.contains("Mode: installed"));
    assert!(quiet_summary.contains("Debug Log: false"));

    Ok(())
}
