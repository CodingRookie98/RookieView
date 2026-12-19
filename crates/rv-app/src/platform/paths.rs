// SPDX-License-Identifier: GPL-3.0-only
//! Cross-platform application directory resolution with portable mode override.

use std::path::{Path, PathBuf};

use rv_core::AppPaths;

const PORTABLE_FLAG_FILE: &str = "portable.flag";
const PORTABLE_DATA_DIR: &str = "data";

#[cfg(target_os = "windows")]
const APP_DIR_NAME: &str = "RookieView";
#[cfg(not(target_os = "windows"))]
const APP_DIR_NAME: &str = "rookieview";

/// Resolves config, cache, data, and logs directories for the running executable.
///
/// If `<exe_dir>/portable.flag` exists, config/cache/data directories resolve to
/// `<exe_dir>/data` and `logs_dir` resolves to `<exe_dir>/data/logs` with
/// `is_portable = true`. Otherwise platform standard directories from `dirs` are
/// used (`%APPDATA%/RookieView`, `%LOCALAPPDATA%/RookieView/cache`, and
/// `%LOCALAPPDATA%/RookieView/logs` on Windows; XDG `rookieview` directories and
/// `$XDG_STATE_HOME/rookieview/logs` on Linux).
pub fn resolve_app_paths(exe_path: &Path) -> AppPaths {
    let exe_dir = match exe_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };

    if exe_dir.join(PORTABLE_FLAG_FILE).exists() {
        let portable_dir = exe_dir.join(PORTABLE_DATA_DIR);
        return AppPaths {
            config_dir: portable_dir.clone(),
            cache_dir: portable_dir.clone(),
            logs_dir: portable_dir.join("logs"),
            data_dir: portable_dir,
            is_portable: true,
        };
    }

    let fallback_root = exe_dir.join(PORTABLE_DATA_DIR);
    let config_dir = dirs::config_dir()
        .map(|base| base.join(APP_DIR_NAME))
        .unwrap_or_else(|| fallback_root.clone());
    let data_dir = dirs::data_dir()
        .map(|base| base.join(APP_DIR_NAME))
        .unwrap_or_else(|| fallback_root.clone());
    let cache_dir = resolve_system_cache_dir(&fallback_root);
    let logs_dir = resolve_system_logs_dir(&fallback_root);

    AppPaths {
        config_dir,
        cache_dir,
        data_dir,
        logs_dir,
        is_portable: false,
    }
}

#[cfg(target_os = "windows")]
fn resolve_system_cache_dir(fallback_root: &Path) -> PathBuf {
    dirs::cache_dir()
        .map(|base| base.join(APP_DIR_NAME).join("cache"))
        .unwrap_or_else(|| fallback_root.join("cache"))
}

#[cfg(not(target_os = "windows"))]
fn resolve_system_cache_dir(fallback_root: &Path) -> PathBuf {
    dirs::cache_dir()
        .map(|base| base.join(APP_DIR_NAME))
        .unwrap_or_else(|| fallback_root.join("cache"))
}

#[cfg(target_os = "windows")]
fn resolve_system_logs_dir(fallback_root: &Path) -> PathBuf {
    dirs::data_local_dir()
        .map(|base| base.join(APP_DIR_NAME).join("logs"))
        .unwrap_or_else(|| fallback_root.join("logs"))
}

#[cfg(not(target_os = "windows"))]
fn resolve_system_logs_dir(fallback_root: &Path) -> PathBuf {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .map(|base| base.join(APP_DIR_NAME).join("logs"))
        .unwrap_or_else(|| fallback_root.join("logs"))
}
