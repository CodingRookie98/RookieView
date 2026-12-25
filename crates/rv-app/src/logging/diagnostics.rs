// SPDX-License-Identifier: GPL-3.0-only
//! Local sanitized diagnostics archive builder (`.zip`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_core::{
    AppConfig, DeleteMode, EscAction, GroupingPreference, InputProfile, LanguagePreference,
    NavBoundaryPolicy, ResampleFilterKind, ThemePreference, UpdateChannel, UpdateMode,
};
use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::format_utc_timestamp;

const MAX_ROOKIEVIEW_LOG_FILES: usize = 14;
const MAX_CRASH_LOG_FILES: usize = 10;
const MAX_SINGLE_LOG_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_LOG_BYTES: u64 = 64 * 1024 * 1024;

/// Inputs needed to build a local sanitized diagnostics `.zip` bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsExportRequest {
    pub logs_dir: PathBuf,
    pub app_version: String,
    pub os_arch: String,
    pub is_portable: bool,
    pub gpu_backend: String,
    pub libraw_status: String,
    pub config: AppConfig,
}

#[derive(Serialize)]
struct SanitizedConfigSummary<'a> {
    input_profile: &'static str,
    esc_action: &'static str,
    nav_boundary: &'static str,
    resample_filter: &'static str,
    gpu_tile_budget_mib: u32,
    prefetch_budget_mib: u32,
    update_mode: &'static str,
    update_channel: &'static str,
    language: String,
    theme: &'static str,
    debug_log: bool,
    last_seen_version: Option<&'a str>,
    skipped_version: Option<&'a str>,
    delete_mode: &'static str,
    confirm_delete_to_trash: bool,
    group_paired_files: bool,
    grouping_preference: &'static str,
    photo_folders_count: usize,
}

/// Export a sanitized local diagnostics `.zip` archive into `req.logs_dir`.
///
/// The archive contains:
/// - `summary.txt` (environment/version/LibRaw/GPU summary and debug privacy warning when enabled)
/// - `config-sanitized.json` (`AppConfig` summary without raw `photo_folders` paths)
/// - `logs/` (up to 14 newest `rookieview*.log` and 10 newest `crash-*.log`, symlinks skipped,
///   total uncompressed size capped at 64 MiB)
pub fn export_sanitized_diagnostics_zip(req: &DiagnosticsExportRequest) -> Result<PathBuf, String> {
    fs::create_dir_all(&req.logs_dir).map_err(|err| {
        format!(
            "failed to create logs directory {}: {err}",
            req.logs_dir.display()
        )
    })?;

    let timestamp = format_utc_timestamp(SystemTime::now());
    let (part_path, part_file, candidate_targets) =
        reserve_unique_part_file(&req.logs_dir, &timestamp)
            .map_err(|err| format!("failed to create diagnostics archive: {err}"))?;

    let write_res = write_diagnostics_zip(part_file, req);
    if let Err(err) = write_res {
        let _ = fs::remove_file(&part_path);
        return Err(format!("failed to write diagnostics archive: {err}"));
    }

    finalize_unique_archive(&part_path, &candidate_targets)
        .map_err(|err| format!("failed to finalize diagnostics archive: {err}"))
}

fn write_diagnostics_zip(file: File, req: &DiagnosticsExportRequest) -> io::Result<()> {
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let summary = build_summary_text(req);
    writer
        .start_file("summary.txt", options)
        .map_err(io::Error::other)?;
    writer.write_all(summary.as_bytes())?;

    let sanitized_cfg = build_sanitized_config(&req.config);
    let cfg_json = serde_json::to_vec_pretty(&sanitized_cfg)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    writer
        .start_file("config-sanitized.json", options)
        .map_err(io::Error::other)?;
    writer.write_all(&cfg_json)?;

    let log_files = collect_diagnostic_logs(&req.logs_dir)?;
    let mut remaining_budget = MAX_TOTAL_LOG_BYTES;
    for path in log_files {
        if remaining_budget == 0 {
            break;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let max_read = remaining_budget.min(MAX_SINGLE_LOG_BYTES);
        if meta.len() > max_read {
            continue;
        }
        let Ok(bytes) = read_capped_regular_file(&path, max_read) else {
            continue;
        };
        remaining_budget = remaining_budget.saturating_sub(bytes.len() as u64);

        let entry_name = format!("logs/{name}");
        writer
            .start_file(entry_name, options)
            .map_err(io::Error::other)?;
        writer.write_all(&bytes)?;
    }

    let finished = writer.finish().map_err(io::Error::other)?;
    finished.sync_all()?;
    Ok(())
}

fn read_capped_regular_file(path: &Path, cap: u64) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut buf = Vec::new();
    (&mut file)
        .take(cap.saturating_add(1))
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > cap {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "log file exceeded per-archive budget while reading",
        ));
    }
    Ok(buf)
}

fn collect_diagnostic_logs(logs_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut rookieview_logs = Vec::new();
    let mut crash_logs = Vec::new();

    for entry in fs::read_dir(logs_dir)? {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        if name.starts_with("rookieview") && name.ends_with(".log") {
            rookieview_logs.push((modified, name.to_owned(), path));
        } else if name.starts_with("crash-") && name.ends_with(".log") {
            crash_logs.push((modified, name.to_owned(), path));
        }
    }

    sort_rookieview_logs_newest_first(&mut rookieview_logs);
    sort_newest_first(&mut crash_logs);

    let mut selected = Vec::with_capacity(MAX_ROOKIEVIEW_LOG_FILES + MAX_CRASH_LOG_FILES);
    selected.extend(
        rookieview_logs
            .into_iter()
            .take(MAX_ROOKIEVIEW_LOG_FILES)
            .map(|(_, _, path)| path),
    );
    selected.extend(
        crash_logs
            .into_iter()
            .take(MAX_CRASH_LOG_FILES)
            .map(|(_, _, path)| path),
    );
    Ok(selected)
}

fn sort_rookieview_logs_newest_first(items: &mut [(SystemTime, String, PathBuf)]) {
    items.sort_by(|a, b| {
        let a_active = a.1 == "rookieview.log";
        let b_active = b.1 == "rookieview.log";
        b_active
            .cmp(&a_active)
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| b.1.cmp(&a.1))
    });
}

fn sort_newest_first(items: &mut [(SystemTime, String, PathBuf)]) {
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
}

fn build_summary_text(req: &DiagnosticsExportRequest) -> String {
    let mut out = String::new();
    if req.config.debug_log {
        out.push_str(
            "WARNING: 本次包含 debug 模式日志，上传前请检查路径隐私 \
             (debug_log is enabled: included logs may contain unredacted file paths; \
             check path privacy before uploading).\n\n",
        );
    }
    let mode = if req.is_portable {
        "portable"
    } else {
        "installed"
    };
    out.push_str("RookieView Sanitized Diagnostics Summary\n");
    out.push_str(&format!("Version: {}\n", req.app_version));
    out.push_str(&format!("OS/Arch: {}\n", req.os_arch));
    out.push_str(&format!("Mode: {mode}\n"));
    out.push_str(&format!(
        "Language: {}\n",
        format_language(&req.config.language)
    ));
    out.push_str(&format!("Theme: {}\n", format_theme(req.config.theme)));
    out.push_str(&format!("GPU Backend: {}\n", req.gpu_backend));
    out.push_str(&format!("LibRaw Status: {}\n", req.libraw_status));
    out.push_str(&format!(
        "Cache Budgets (MiB): gpu_tile={}, prefetch={}\n",
        req.config.gpu_tile_budget_mib, req.config.prefetch_budget_mib
    ));
    out.push_str(&format!("Debug Log: {}\n", req.config.debug_log));
    out
}

fn build_sanitized_config(cfg: &AppConfig) -> SanitizedConfigSummary<'_> {
    SanitizedConfigSummary {
        input_profile: match cfg.input_profile {
            InputProfile::BandiViewDefault => "bandi_view_default",
            InputProfile::ClassicZoom => "classic_zoom",
        },
        esc_action: match cfg.esc_action {
            EscAction::ExitApp => "exit_app",
            EscAction::ExitFullscreenOnly => "exit_fullscreen_only",
            EscAction::ExitFullscreenThenApp => "exit_fullscreen_then_app",
        },
        nav_boundary: match cfg.nav_boundary {
            NavBoundaryPolicy::StopWithHint => "stop_with_hint",
            NavBoundaryPolicy::Wrap => "wrap",
        },
        resample_filter: match cfg.resample_filter {
            ResampleFilterKind::Bilinear => "bilinear",
            ResampleFilterKind::Bicubic => "bicubic",
            ResampleFilterKind::Lanczos3 => "lanczos3",
        },
        gpu_tile_budget_mib: cfg.gpu_tile_budget_mib,
        prefetch_budget_mib: cfg.prefetch_budget_mib,
        update_mode: match cfg.update_mode {
            UpdateMode::Manual => "manual",
            UpdateMode::CheckOnly => "check_only",
            UpdateMode::AutoDownload => "auto_download",
            UpdateMode::AutoApplyOnExit => "auto_apply_on_exit",
        },
        update_channel: match cfg.update_channel {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Preview => "preview",
        },
        language: format_language(&cfg.language),
        theme: format_theme(cfg.theme),
        debug_log: cfg.debug_log,
        last_seen_version: cfg.last_seen_version.as_deref(),
        skipped_version: cfg.skipped_version.as_deref(),
        delete_mode: match cfg.delete_mode {
            DeleteMode::RecycleBin => "recycle_bin",
            DeleteMode::Permanent => "permanent",
        },
        confirm_delete_to_trash: cfg.confirm_delete_to_trash,
        group_paired_files: cfg.group_paired_files,
        grouping_preference: match cfg.grouping_preference {
            GroupingPreference::JpegFirst => "jpeg_first",
            GroupingPreference::RawFirst => "raw_first",
        },
        photo_folders_count: cfg.photo_folders.len(),
    }
}

fn format_language(pref: &LanguagePreference) -> String {
    match pref {
        LanguagePreference::Auto => "auto".to_owned(),
        LanguagePreference::Explicit(tag) => tag.clone(),
    }
}

fn format_theme(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "system",
        ThemePreference::Dark => "dark",
        ThemePreference::Light => "light",
    }
}

fn candidate_archive_paths(logs_dir: &Path, timestamp: &str) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(10_000);
    paths.push(logs_dir.join(format!("rookieview-diagnostics-{timestamp}.zip")));
    for seq in 1..=9999_u32 {
        paths.push(logs_dir.join(format!("rookieview-diagnostics-{timestamp}-{seq:04}.zip")));
    }
    paths
}

fn reserve_unique_part_file(
    logs_dir: &Path,
    timestamp: &str,
) -> io::Result<(PathBuf, File, Vec<PathBuf>)> {
    let candidates = candidate_archive_paths(logs_dir, timestamp);
    for (idx, target) in candidates.iter().enumerate() {
        if target.exists() {
            continue;
        }
        let part_path = append_part_suffix(target);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part_path)
        {
            Ok(file) => return Ok((part_path, file, candidates[idx..].to_vec())),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "exhausted unique diagnostics archive filenames within the same second",
    ))
}

fn finalize_unique_archive(part_path: &Path, candidates: &[PathBuf]) -> io::Result<PathBuf> {
    for target in candidates {
        match fs::hard_link(part_path, target) {
            Ok(()) => {
                let _ = fs::remove_file(part_path);
                return Ok(target.clone());
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                if !target.exists() {
                    fs::rename(part_path, target)?;
                    return Ok(target.clone());
                }
            }
        }
    }
    let _ = fs::remove_file(part_path);
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "exhausted unique diagnostics archive filenames during finalization",
    ))
}

fn append_part_suffix(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}
