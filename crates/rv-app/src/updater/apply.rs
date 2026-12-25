// SPDX-License-Identifier: GPL-3.0-only
//! Install-kind detection, staging paths, update apply plans, and safe post-update cleanup.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_core::{AppPaths, UpdateAsset, UpdateInfo};

use super::extract::{PORTABLE_FLAG_FILE, PORTABLE_UPDATE_WHITELIST};

/// Portable update working directory below the executable directory.
pub const PORTABLE_UPDATE_DIR: &str = ".update";
/// Extracted portable update staging directory below `.update`.
pub const PORTABLE_STAGED_DIR: &str = "staged";
/// Portable rename-swap helper executable name.
pub const UPDATER_HELPER_EXE: &str = "rookieview-updater.exe";
/// Default manifest asset key for the Windows installer.
pub const ASSET_KEY_WINDOWS_INSTALLER: &str = "windows-x64-installer";
/// Default manifest asset key for the Windows portable ZIP.
pub const ASSET_KEY_WINDOWS_PORTABLE: &str = "windows-x64-portable";
/// Default manifest asset key for the Linux tarball.
pub const ASSET_KEY_LINUX_TARBALL: &str = "linux-x64-tarball";

/// How the running RookieView binary was installed and how updates can be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    WinPerUser,
    WinPerMachine,
    Portable,
    PortableReadOnly,
    Linux,
}

impl InstallKind {
    /// Whether this is any portable flavour.
    pub const fn is_portable(self) -> bool {
        matches!(self, Self::Portable | Self::PortableReadOnly)
    }

    /// Whether in-app download + apply is available for this install kind.
    pub const fn supports_in_app_update(self) -> bool {
        !matches!(self, Self::PortableReadOnly | Self::Linux)
    }

    /// Whether manually applying an update requires elevation (UAC).
    pub const fn requires_elevation(self) -> bool {
        matches!(self, Self::WinPerMachine)
    }

    /// Whether `AutoApplyOnExit` is allowed without popping UAC on exit.
    pub const fn can_auto_apply_on_exit(self) -> bool {
        matches!(self, Self::WinPerUser | Self::Portable)
    }

    /// Manifest asset key preferred for this install kind.
    pub const fn asset_key(self) -> Option<&'static str> {
        match self {
            Self::WinPerUser | Self::WinPerMachine => Some(ASSET_KEY_WINDOWS_INSTALLER),
            Self::Portable => Some(ASSET_KEY_WINDOWS_PORTABLE),
            Self::PortableReadOnly | Self::Linux => None,
        }
    }

    /// Stable lowercase identifier for logs and QA scripts.
    pub const fn label(self) -> &'static str {
        match self {
            Self::WinPerUser => "win-per-user",
            Self::WinPerMachine => "win-per-machine",
            Self::Portable => "portable",
            Self::PortableReadOnly => "portable-read-only",
            Self::Linux => "linux",
        }
    }
}

/// Resolution of the download/staging root for an install kind (unit-testable).
pub fn resolve_updates_root(
    kind: InstallKind,
    exe_dir: &Path,
    local_app_data: Option<&Path>,
) -> Option<PathBuf> {
    match kind {
        InstallKind::Portable => Some(exe_dir.join(PORTABLE_UPDATE_DIR)),
        InstallKind::WinPerUser | InstallKind::WinPerMachine => {
            let base = local_app_data?;
            Some(base.join("RookieView").join("updates"))
        }
        InstallKind::PortableReadOnly | InstallKind::Linux => None,
    }
}

/// Returns the platform updates root for the running installation, if writable.
pub fn updates_root_for(kind: InstallKind, exe_dir: &Path) -> Option<PathBuf> {
    resolve_updates_root(kind, exe_dir, dirs::data_local_dir().as_deref())
}

/// Returns `<exe_dir>/.update/staged` for portable installs.
pub fn portable_staged_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join(PORTABLE_UPDATE_DIR).join(PORTABLE_STAGED_DIR)
}

/// Returns the expected staged asset path for `version` and `kind`.
pub fn staged_asset_path(kind: InstallKind, exe_dir: &Path, version: &str) -> Option<PathBuf> {
    if semver::Version::parse(version.trim()).is_err() {
        return None;
    }
    let clean_version = version.trim();
    let updates_root = updates_root_for(kind, exe_dir)?;
    let filename = match kind {
        InstallKind::WinPerUser | InstallKind::WinPerMachine => {
            format!("RookieView-v{clean_version}-win-x64-setup.exe")
        }
        InstallKind::Portable => format!("RookieView-v{clean_version}-win-x64.zip"),
        InstallKind::PortableReadOnly | InstallKind::Linux => return None,
    };
    Some(updates_root.join(filename))
}

/// Picks the manifest asset matching this install kind.
pub fn select_update_asset(info: &UpdateInfo, kind: InstallKind) -> Option<&UpdateAsset> {
    let key = kind.asset_key()?;
    info.assets.get(key)
}

fn executable_dir(exe_path: &Path) -> &Path {
    match exe_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Returns `true` when a probe file can be created and removed in `dir`.
pub fn directory_is_writable(dir: &Path) -> bool {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(".rv-write-probe-{}-{nanos}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn path_has_prefix_ignore_ascii_case(path: &Path, prefix: &Path) -> bool {
    let path_text = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let mut prefix_text = prefix
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    while prefix_text.ends_with('/') {
        prefix_text.pop();
    }
    if prefix_text.is_empty() {
        return false;
    }
    path_text == prefix_text || path_text.starts_with(&format!("{prefix_text}/"))
}

/// Classifies a non-portable install directory as Per-User or Per-Machine using path heuristics.
pub fn classify_installed_location(
    exe_dir: &Path,
    local_app_data: Option<&Path>,
    program_files: Option<&Path>,
) -> InstallKind {
    if let Some(local) = local_app_data
        && path_has_prefix_ignore_ascii_case(exe_dir, local)
    {
        return InstallKind::WinPerUser;
    }
    if let Some(program_files) = program_files
        && path_has_prefix_ignore_ascii_case(exe_dir, program_files)
    {
        return InstallKind::WinPerMachine;
    }
    InstallKind::WinPerUser
}

/// Detects the install kind for `exe_path` on the current target platform.
pub fn detect_install_kind(exe_path: &Path, app_paths: &AppPaths) -> InstallKind {
    detect_install_kind_for_target(exe_path, app_paths, cfg!(target_os = "windows"))
}

/// Platform-injectable detection core used by tests and [`detect_install_kind`].
pub fn detect_install_kind_for_target(
    exe_path: &Path,
    app_paths: &AppPaths,
    is_windows: bool,
) -> InstallKind {
    if !is_windows {
        return InstallKind::Linux;
    }
    let exe_dir = executable_dir(exe_path);
    if app_paths.is_portable || exe_dir.join(PORTABLE_FLAG_FILE).exists() {
        return if directory_is_writable(exe_dir) {
            InstallKind::Portable
        } else {
            InstallKind::PortableReadOnly
        };
    }
    #[cfg(target_os = "windows")]
    if let Some(kind) = registry_install_kind(exe_dir) {
        return kind;
    }
    let local_app_data = dirs::data_local_dir();
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    classify_installed_location(exe_dir, local_app_data.as_deref(), program_files.as_deref())
}

/// Builds the silent Inno Setup installer arguments for the install scope.
pub fn build_installer_args(kind: InstallKind) -> Vec<String> {
    let scope = if matches!(kind, InstallKind::WinPerMachine) {
        "/ALLUSERS"
    } else {
        "/CURRENTUSER"
    };
    vec![
        scope.to_owned(),
        "/VERYSILENT".to_owned(),
        "/SUPPRESSMSGBOXES".to_owned(),
        "/CLOSEAPPLICATIONS".to_owned(),
        "/RESTARTAPPLICATIONS".to_owned(),
    ]
}

/// Builds the argument vector passed to `rookieview-updater.exe`.
pub fn build_portable_helper_args(
    parent_pid: u32,
    install_dir: &Path,
    staged_dir: &Path,
    version: &str,
) -> Vec<String> {
    vec![
        "--parent-pid".to_owned(),
        parent_pid.to_string(),
        "--install-dir".to_owned(),
        install_dir.to_string_lossy().into_owned(),
        "--staged-dir".to_owned(),
        staged_dir.to_string_lossy().into_owned(),
        "--version".to_owned(),
        version.to_owned(),
    ]
}

/// How the host should apply a verified update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateApplyPlan {
    RunInstaller {
        installer_path: PathBuf,
        args: Vec<String>,
        requires_elevation: bool,
        version: String,
    },
    RunPortableHelper {
        helper_path: PathBuf,
        parent_pid: u32,
        install_dir: PathBuf,
        staged_dir: PathBuf,
        version: String,
    },
    OpenExternalUrl {
        url: String,
    },
}

/// Constructs the apply plan for `kind`, falling back to the release page when in-app
/// application is unavailable (Linux, read-only portable, missing helper/installer).
pub fn plan_update_apply(
    kind: InstallKind,
    exe_path: &Path,
    info: &UpdateInfo,
    parent_pid: u32,
) -> UpdateApplyPlan {
    let external = UpdateApplyPlan::OpenExternalUrl {
        url: info.release_notes_url.clone(),
    };
    let exe_dir = executable_dir(exe_path);
    match kind {
        InstallKind::WinPerUser | InstallKind::WinPerMachine => {
            let Some(installer_path) = staged_asset_path(kind, exe_dir, &info.version) else {
                return external;
            };
            if !installer_path.is_file() {
                return external;
            }
            UpdateApplyPlan::RunInstaller {
                installer_path,
                args: build_installer_args(kind),
                requires_elevation: kind.requires_elevation(),
                version: info.version.clone(),
            }
        }
        InstallKind::Portable => {
            let helper_path = exe_dir.join(UPDATER_HELPER_EXE);
            let staged_dir = portable_staged_dir(exe_dir);
            if !helper_path.is_file()
                || !staged_dir.join("rookieview.exe").is_file()
                || !staged_dir.join(UPDATER_HELPER_EXE).is_file()
            {
                return external;
            }
            UpdateApplyPlan::RunPortableHelper {
                helper_path,
                parent_pid,
                install_dir: exe_dir.to_path_buf(),
                staged_dir,
                version: info.version.clone(),
            }
        }
        InstallKind::PortableReadOnly | InstallKind::Linux => external,
    }
}

/// Removes stale `.part` files from the updates root without touching unrelated files.
pub fn cleanup_partial_downloads(kind: InstallKind, exe_dir: &Path) {
    let Some(root) = updates_root_for(kind, exe_dir) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".part"))
        {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Cleans whitelisted `.old` backups, staged program files, and downloaded archives after a
/// successful update launch. Never touches `portable.flag` or `data/`.
pub fn cleanup_after_update(kind: InstallKind, exe_path: &Path, post_update: bool) {
    if !post_update {
        return;
    }
    let exe_dir = executable_dir(exe_path);
    match kind {
        InstallKind::Portable | InstallKind::PortableReadOnly => {
            cleanup_portable_artifacts(exe_dir)
        }
        InstallKind::WinPerUser | InstallKind::WinPerMachine => {
            cleanup_installed_downloads(kind, exe_dir);
        }
        InstallKind::Linux => {}
    }
}

fn cleanup_portable_artifacts(exe_dir: &Path) {
    for name in PORTABLE_UPDATE_WHITELIST {
        let backup = exe_dir.join(format!("{name}.old"));
        if backup.is_file() {
            let _ = fs::remove_file(&backup);
        }
    }
    let update_dir = exe_dir.join(PORTABLE_UPDATE_DIR);
    let staged_dir = update_dir.join(PORTABLE_STAGED_DIR);
    if let Ok(entries) = fs::read_dir(&staged_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let is_managed = PORTABLE_UPDATE_WHITELIST.contains(&name) || name.ends_with(".part");
            if is_managed
                && fs::symlink_metadata(&path)
                    .map(|meta| !meta.is_dir())
                    .unwrap_or(false)
            {
                let _ = fs::remove_file(&path);
            }
        }
    }
    let _ = fs::remove_dir(&staged_dir);
    if let Ok(entries) = fs::read_dir(&update_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if path.is_file() && name.starts_with("RookieView-v") && name.ends_with(".zip") {
                let _ = fs::remove_file(&path);
            }
        }
    }
    let _ = fs::remove_dir(&update_dir);
}

fn cleanup_installed_downloads(kind: InstallKind, exe_dir: &Path) {
    let Some(root) = updates_root_for(kind, exe_dir) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_managed = (name.starts_with("RookieView-v") && name.ends_with("-setup.exe"))
            || name.ends_with(".part");
        if is_managed && path.is_file() {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(target_os = "windows")]
fn read_registry_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::RRF_RT_REG_SZ;
    let subkey_wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_wide: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut buffer = [0u16; 1024];
    let mut byte_len = (buffer.len() * std::mem::size_of::<u16>()) as u32;
    // SAFETY: pointers are valid for the duration of the call and buffer length matches byte_len.
    let status = unsafe {
        windows_sys::Win32::System::Registry::RegGetValueW(
            root,
            subkey_wide.as_ptr(),
            value_wide.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let char_len = (byte_len as usize / 2).min(buffer.len());
    let slice = &buffer[..char_len];
    let end = slice
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(slice.len());
    Some(String::from_utf16_lossy(&slice[..end]))
}

#[cfg(target_os = "windows")]
fn registry_install_kind(exe_dir: &Path) -> Option<InstallKind> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const UNINSTALL_KEY: &str =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{ROOKIEVIEW-WIN-X64}_is1";
    let machine_location =
        read_registry_string(HKEY_LOCAL_MACHINE, UNINSTALL_KEY, "InstallLocation");
    let user_location = read_registry_string(HKEY_CURRENT_USER, UNINSTALL_KEY, "InstallLocation");
    install_kind_from_registry_locations(
        exe_dir,
        machine_location.as_deref(),
        user_location.as_deref(),
    )
}

fn normalized_path_eq(a: &Path, b: &Path) -> bool {
    let normalize = |path: &Path| {
        path.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    };
    let left = normalize(a);
    let right = normalize(b);
    !left.is_empty() && left == right
}

/// Maps registry InstallLocation strings to a scope only when they exactly describe
/// the running executable's directory. Empty or unrelated locations return None so
/// callers fall back to path-based classification instead of guessing Per-Machine.
pub fn install_kind_from_registry_locations(
    exe_dir: &Path,
    machine_location: Option<&str>,
    user_location: Option<&str>,
) -> Option<InstallKind> {
    let parse_location = |location: &str| -> Option<PathBuf> {
        let trimmed = location.trim().trim_matches('"').trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    };
    if let Some(location) = machine_location.and_then(parse_location)
        && normalized_path_eq(exe_dir, &location)
    {
        return Some(InstallKind::WinPerMachine);
    }
    if let Some(location) = user_location.and_then(parse_location)
        && normalized_path_eq(exe_dir, &location)
    {
        return Some(InstallKind::WinPerUser);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::UpdateChannel;
    use std::collections::BTreeMap;

    fn temp_root(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("rv-apply-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&root).expect("create temp root");
        root
    }

    fn update_info(version: &str) -> UpdateInfo {
        UpdateInfo {
            version: version.to_owned(),
            channel: UpdateChannel::Stable,
            release_notes_url: "https://github.com/CodingRookie98/RookieView/releases/tag/v0.1.2"
                .to_owned(),
            assets: BTreeMap::new(),
            notes: None,
        }
    }

    #[test]
    fn installer_args_match_scope_and_include_silent_close_restart_flags() {
        let per_user = build_installer_args(InstallKind::WinPerUser);
        assert_eq!(per_user[0], "/CURRENTUSER");
        for flag in [
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/CLOSEAPPLICATIONS",
            "/RESTARTAPPLICATIONS",
        ] {
            assert!(per_user.iter().any(|arg| arg == flag), "missing {flag}");
        }
        assert!(!per_user.iter().any(|arg| arg == "/ALLUSERS"));
        assert!(!InstallKind::WinPerUser.requires_elevation());
        assert!(InstallKind::WinPerUser.can_auto_apply_on_exit());

        let per_machine = build_installer_args(InstallKind::WinPerMachine);
        assert_eq!(per_machine[0], "/ALLUSERS");
        assert!(!per_machine.iter().any(|arg| arg == "/CURRENTUSER"));
        assert!(InstallKind::WinPerMachine.requires_elevation());
        assert!(
            !InstallKind::WinPerMachine.can_auto_apply_on_exit(),
            "Per-Machine auto-apply must degrade to a prompt (no exit-time UAC)"
        );
    }

    #[test]
    fn install_location_heuristics_and_external_fallbacks_are_correct() {
        let local = Path::new("C:\\Users\\Alice\\AppData\\Local");
        let pf = Path::new("C:\\Program Files");
        assert_eq!(
            classify_installed_location(
                Path::new("C:\\Users\\Alice\\AppData\\Local\\Programs\\RookieView"),
                Some(local),
                Some(pf)
            ),
            InstallKind::WinPerUser
        );
        assert_eq!(
            classify_installed_location(
                Path::new("C:\\Program Files\\RookieView"),
                Some(local),
                Some(pf)
            ),
            InstallKind::WinPerMachine
        );
        assert_eq!(
            classify_installed_location(Path::new("E:\\Tools\\RookieView"), Some(local), Some(pf)),
            InstallKind::WinPerUser
        );
        assert!(!InstallKind::PortableReadOnly.supports_in_app_update());
        assert!(!InstallKind::PortableReadOnly.can_auto_apply_on_exit());
        assert!(!InstallKind::Linux.supports_in_app_update());
        assert_eq!(InstallKind::Linux.asset_key(), None);
        assert_eq!(
            resolve_updates_root(InstallKind::Portable, Path::new("C:\\rv"), None),
            Some(Path::new("C:\\rv").join(".update"))
        );
        assert_eq!(
            resolve_updates_root(InstallKind::Linux, Path::new("/opt/rv"), None),
            None
        );
    }

    #[test]
    fn plan_update_apply_selects_installer_helper_or_external_url() {
        let root = temp_root("plan");
        let info = update_info("0.1.2");

        // Linux and read-only portable always fall back to the release page.
        assert!(matches!(
            plan_update_apply(InstallKind::Linux, &root.join("rookieview"), &info, 42),
            UpdateApplyPlan::OpenExternalUrl { .. }
        ));
        assert!(matches!(
            plan_update_apply(
                InstallKind::PortableReadOnly,
                &root.join("rookieview.exe"),
                &info,
                42
            ),
            UpdateApplyPlan::OpenExternalUrl { .. }
        ));

        // Portable without helper files falls back to external URL.
        assert!(matches!(
            plan_update_apply(
                InstallKind::Portable,
                &root.join("rookieview.exe"),
                &info,
                42
            ),
            UpdateApplyPlan::OpenExternalUrl { .. }
        ));

        // Portable with helper and staged program files plans the helper.
        fs::write(root.join("rookieview-updater.exe"), b"helper").unwrap();
        let staged = portable_staged_dir(&root);
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("rookieview.exe"), b"main").unwrap();
        fs::write(staged.join("rookieview-updater.exe"), b"helper").unwrap();
        match plan_update_apply(
            InstallKind::Portable,
            &root.join("rookieview.exe"),
            &info,
            4242,
        ) {
            UpdateApplyPlan::RunPortableHelper {
                helper_path,
                parent_pid,
                install_dir,
                staged_dir,
                version,
            } => {
                assert_eq!(helper_path, root.join("rookieview-updater.exe"));
                assert_eq!(parent_pid, 4242);
                assert_eq!(install_dir, root);
                assert_eq!(staged_dir, staged);
                assert_eq!(version, "0.1.2");
                let args = build_portable_helper_args(4242, &install_dir, &staged_dir, &version);
                assert_eq!(args[0], "--parent-pid");
                assert_eq!(args[1], "4242");
                assert_eq!(args[4], "--staged-dir");
                assert_eq!(args[5], staged_dir.to_string_lossy());
            }
            other => panic!("expected helper plan, got {other:?}"),
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_after_update_only_removes_managed_artifacts() {
        let root = temp_root("cleanup");
        let updates = root.join(".update");
        let staged = updates.join("staged");
        fs::create_dir_all(&staged).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("portable.flag"), b"flag").unwrap();
        fs::write(root.join("data\\keep.txt"), b"user-data").unwrap();
        fs::write(root.join("rookieview.exe.old"), b"old").unwrap();
        fs::write(root.join("rookieview-updater.exe.old"), b"old-helper").unwrap();
        fs::write(root.join("user-notes.txt"), b"keep").unwrap();
        fs::write(staged.join("rookieview.exe"), b"staged").unwrap();
        fs::write(staged.join("rookieview-updater.exe"), b"staged-helper").unwrap();
        fs::write(staged.join("unrelated.txt"), b"keep").unwrap();
        fs::write(updates.join("RookieView-v0.1.2-win-x64.zip"), b"zip").unwrap();

        // post_update=false must not delete staged files (update may still be pending).
        cleanup_after_update(InstallKind::Portable, &root.join("rookieview.exe"), false);
        assert!(staged.join("rookieview.exe").exists());
        assert!(root.join("rookieview.exe.old").exists());

        cleanup_after_update(InstallKind::Portable, &root.join("rookieview.exe"), true);
        assert!(!root.join("rookieview.exe.old").exists());
        assert!(!root.join("rookieview-updater.exe.old").exists());
        assert!(!staged.join("rookieview.exe").exists());
        assert!(!staged.join("rookieview-updater.exe").exists());
        assert!(!updates.join("RookieView-v0.1.2-win-x64.zip").exists());
        assert_eq!(fs::read(root.join("portable.flag")).unwrap(), b"flag");
        assert_eq!(fs::read(root.join("data\\keep.txt")).unwrap(), b"user-data");
        assert_eq!(fs::read(root.join("user-notes.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(staged.join("unrelated.txt")).unwrap(), b"keep");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn registry_locations_only_match_exact_exe_dir_and_ignore_empty_or_unrelated() {
        let machine_exe = Path::new("C:\\Program Files\\RookieView");
        assert_eq!(
            install_kind_from_registry_locations(
                machine_exe,
                Some("C:\\Program Files\\RookieView"),
                None
            ),
            Some(InstallKind::WinPerMachine)
        );
        assert_eq!(
            install_kind_from_registry_locations(
                Path::new("C:\\Users\\Alice\\AppData\\Local\\Programs\\RookieView"),
                None,
                Some("C:\\Users\\Alice\\AppData\\Local\\Programs\\RookieView\\")
            ),
            Some(InstallKind::WinPerUser)
        );
        assert_eq!(
            install_kind_from_registry_locations(
                Path::new("D:\\Portable\\RookieView"),
                Some("C:\\Program Files\\RookieView"),
                None
            ),
            None
        );
        assert_eq!(
            install_kind_from_registry_locations(
                Path::new("D:\\Portable\\RookieView"),
                Some(""),
                Some("   ")
            ),
            None
        );
        assert_eq!(
            install_kind_from_registry_locations(
                Path::new("C:\\Users\\Alice\\AppData\\Local\\Programs\\RookieView"),
                Some("C:\\Program Files\\RookieView"),
                Some("C:\\Users\\Alice\\AppData\\Local\\Programs\\RookieView")
            ),
            Some(InstallKind::WinPerUser)
        );
    }

    #[test]
    fn cleanup_after_update_removes_raw_codec_host_and_libraw_old_backups() {
        let root = temp_root("cleanup_raw");
        let updates = root.join(".update");
        let staged = updates.join("staged");
        fs::create_dir_all(&staged).unwrap();
        fs::write(root.join("portable.flag"), b"flag").unwrap();
        fs::write(root.join("rv-codec-host.exe.old"), b"old-host").unwrap();
        fs::write(root.join("raw_r.dll.old"), b"old-dll").unwrap();
        fs::write(staged.join("rv-codec-host.exe"), b"staged-host").unwrap();
        fs::write(staged.join("raw_r.dll"), b"staged-dll").unwrap();

        cleanup_after_update(InstallKind::Portable, &root.join("rookieview.exe"), true);
        assert!(!root.join("rv-codec-host.exe.old").exists());
        assert!(!root.join("raw_r.dll.old").exists());
        assert!(!staged.join("rv-codec-host.exe").exists());
        assert!(!staged.join("raw_r.dll").exists());
        assert_eq!(fs::read(root.join("portable.flag")).unwrap(), b"flag");
        let _ = fs::remove_dir_all(&root);
    }
}
