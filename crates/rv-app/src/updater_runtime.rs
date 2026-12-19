// SPDX-License-Identifier: GPL-3.0-only
//! Runtime wiring for signed update downloads, apply/restart launches, and the installer
//! AppMutex held for the lifetime of the main process.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use rv_core::{AppConfig, UpdateInfo};
use rv_ui::shell::{UpdateDownloadEvent, UpdateDownloadHandle};

use crate::updater::{
    DownloadError, DownloadOptions, InstallKind, UpdateApplyPlan, UreqDownloadTransport,
    build_portable_helper_args, download_and_verify, extract_portable_update_zip,
    manifest_extra_hosts, plan_update_apply, portable_staged_dir, select_update_asset,
    staged_asset_path,
};

/// Named mutex shared with the Inno Setup `AppMutex` directive.
pub const SINGLE_INSTANCE_MUTEX_NAME: &str = "RookieViewSingleMutex";

/// Owned named mutex handle; released explicitly before launching an installer/helper.
pub struct SingleInstanceMutex {
    #[cfg(target_os = "windows")]
    handle: usize,
}

impl SingleInstanceMutex {
    /// Creates or opens the named mutex. Returns `None` only when the OS call fails.
    pub fn acquire() -> Option<Self> {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::System::Threading::CreateMutexW;
            let name: Vec<u16> = SINGLE_INSTANCE_MUTEX_NAME
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            // SAFETY: `name` is NUL-terminated UTF-16 and alive across the call.
            let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if handle.is_null() {
                None
            } else {
                Some(Self {
                    handle: handle as usize,
                })
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Some(Self {})
        }
    }

    /// Releases and closes the mutex handle exactly once.
    pub fn release(&mut self) {
        #[cfg(target_os = "windows")]
        if self.handle != 0 {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::ReleaseMutex;
            // SAFETY: handle came from CreateMutexW and is released/closed only once.
            unsafe {
                let handle = self.handle as *mut std::ffi::c_void;
                ReleaseMutex(handle);
                CloseHandle(handle);
            }
            self.handle = 0;
        }
    }
}

impl Drop for SingleInstanceMutex {
    fn drop(&mut self) {
        self.release();
    }
}

/// Shared holder for the startup-acquired mutex.
pub type SingleInstanceHandle = Arc<Mutex<Option<SingleInstanceMutex>>>;

/// Acquires the named mutex for the lifetime of the main process.
pub fn acquire_single_instance() -> SingleInstanceHandle {
    Arc::new(Mutex::new(SingleInstanceMutex::acquire()))
}

/// Releases and drops the named mutex before spawning an installer/helper/restart.
pub fn release_single_instance(state: &SingleInstanceHandle) {
    if let Ok(mut guard) = state.lock() {
        if let Some(mutex) = guard.as_mut() {
            mutex.release();
        }
        *guard = None;
    }
}

fn quote_windows_arg(arg: &str) -> String {
    if arg.is_empty() || arg.chars().any(|ch| ch.is_whitespace() || ch == '"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_owned()
    }
}

#[cfg(target_os = "windows")]
fn shell_execute(verb: &str, target: &std::ffi::OsStr, params: Option<&str>) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb_wide: Vec<u16> = verb.encode_utf16().chain(std::iter::once(0)).collect();
    let target_wide: Vec<u16> = target.encode_wide().chain(std::iter::once(0)).collect();
    let params_wide: Vec<u16> = params
        .map(|value| value.encode_utf16().chain(std::iter::once(0)).collect())
        .unwrap_or_default();
    let params_ptr = if params.is_some() {
        params_wide.as_ptr()
    } else {
        std::ptr::null()
    };
    // SAFETY: all pointers are NUL-terminated UTF-16 strings alive across the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_wide.as_ptr(),
            target_wide.as_ptr(),
            params_ptr,
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW failed with code {code}"))
    }
}

#[cfg(not(target_os = "windows"))]
fn shell_execute(
    _verb: &str,
    _target: &std::ffi::OsStr,
    _params: Option<&str>,
) -> Result<(), String> {
    Err("ShellExecuteW is only available on Windows".to_owned())
}

/// Opens an HTTPS URL (or file) with the platform shell.
pub fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        shell_execute("open", std::ffi::OsStr::new(url), None)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Failed to open external URL: {err}"))
    }
}

/// Starts a background verified download (and portable ZIP extraction) for `info`.
pub fn start_update_download(
    install_kind: InstallKind,
    exe_dir: &Path,
    app_cfg: &AppConfig,
    info: &UpdateInfo,
) -> Result<UpdateDownloadHandle, String> {
    if !install_kind.supports_in_app_update() {
        return Err("In-app updates are not supported for this installation.".to_owned());
    }
    let asset = select_update_asset(info, install_kind)
        .ok_or_else(|| "No compatible update asset was found for this installation.".to_owned())?
        .clone();
    let destination = staged_asset_path(install_kind, exe_dir, &info.version)
        .ok_or_else(|| "Invalid update version or staging path.".to_owned())?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Cannot create update staging directory: {err}"))?;
    }
    let options = DownloadOptions {
        extra_allowed_hosts: manifest_extra_hosts(&app_cfg.update_manifest_url),
        ..DownloadOptions::default()
    };
    let version = info.version.clone();
    let exe_dir = exe_dir.to_path_buf();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_for_thread = Arc::clone(&cancel);
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("rv-update-download".into())
        .spawn(move || {
            let transport = UreqDownloadTransport;
            let result = {
                let mut progress = |downloaded: u64, total: u64| {
                    let _ = sender.send(UpdateDownloadEvent::Progress {
                        version: version.clone(),
                        downloaded_bytes: downloaded,
                        total_bytes: total,
                    });
                };
                download_and_verify(
                    &transport,
                    &asset,
                    &destination,
                    &options,
                    &cancel_for_thread,
                    &mut progress,
                )
            };
            match result {
                Ok(verified_path) => {
                    let staging_result = if install_kind == InstallKind::Portable {
                        let staged_dir = portable_staged_dir(&exe_dir);
                        extract_portable_update_zip(&verified_path, &staged_dir).map(|_| ())
                    } else {
                        Ok(())
                    };
                    match staging_result {
                        Ok(()) => {
                            let _ = sender.send(UpdateDownloadEvent::Verified { version });
                        }
                        Err(err) => {
                            let _ = sender.send(UpdateDownloadEvent::Failed(format!(
                                "Update staging failed: {err}"
                            )));
                        }
                    }
                }
                Err(DownloadError::Cancelled) => {
                    let _ = sender.send(UpdateDownloadEvent::Cancelled);
                }
                Err(err) => {
                    let _ = sender.send(UpdateDownloadEvent::Failed(err.to_string()));
                }
            }
        })
        .map_err(|err| format!("Cannot start update download thread: {err}"))?;
    Ok(UpdateDownloadHandle {
        events: receiver,
        cancel,
    })
}

/// Launches the installer/portable helper for a verified update, or opens the release page.
pub fn apply_update(
    install_kind: InstallKind,
    exe_path: &Path,
    single_instance: &SingleInstanceHandle,
    info: &UpdateInfo,
) -> Result<bool, String> {
    match plan_update_apply(install_kind, exe_path, info, std::process::id()) {
        UpdateApplyPlan::RunInstaller {
            installer_path,
            args,
            requires_elevation,
            ..
        } => {
            release_single_instance(single_instance);
            let mut launch_args = args;
            // Ask our Inno Setup script to relaunch the installed app with --post-update
            // after silent upgrade. /RESTARTAPPLICATIONS alone cannot be relied on because
            // this process exits before Setup's Restart Manager scan and silent [Run] is skipped.
            launch_args.push("/RVPOSTUPDATE=1".to_owned());
            if requires_elevation {
                let params = launch_args
                    .iter()
                    .map(|arg| quote_windows_arg(arg))
                    .collect::<Vec<_>>()
                    .join(" ");
                shell_execute("runas", installer_path.as_os_str(), Some(&params))?;
            } else {
                std::process::Command::new(&installer_path)
                    .args(&launch_args)
                    .spawn()
                    .map_err(|err| format!("Failed to launch installer: {err}"))?;
            }
            Ok(true)
        }
        UpdateApplyPlan::RunPortableHelper {
            helper_path,
            parent_pid,
            install_dir,
            staged_dir,
            version,
        } => {
            release_single_instance(single_instance);
            let args = build_portable_helper_args(parent_pid, &install_dir, &staged_dir, &version);
            std::process::Command::new(&helper_path)
                .args(&args)
                .spawn()
                .map_err(|err| format!("Failed to launch portable update helper: {err}"))?;
            Ok(true)
        }
        UpdateApplyPlan::OpenExternalUrl { url } => {
            open_external_url(&url)?;
            Ok(false)
        }
    }
}

/// Returns CLI arguments for a plain restart, dropping `--post-update` before `--`.
pub fn restart_args(args: &[String]) -> Vec<String> {
    let mut output = Vec::new();
    let mut positional_only = false;
    for arg in args {
        if !positional_only && arg == "--" {
            positional_only = true;
            output.push(arg.clone());
            continue;
        }
        if !positional_only && arg == "--post-update" {
            continue;
        }
        output.push(arg.clone());
    }
    output
}

/// Spawns a fresh copy of the executable (without `--post-update`) and reports exit needed.
pub fn restart_app(
    exe_path: &Path,
    args: &[String],
    single_instance: &SingleInstanceHandle,
) -> Result<bool, String> {
    release_single_instance(single_instance);
    std::process::Command::new(exe_path)
        .args(restart_args(args))
        .spawn()
        .map_err(|err| format!("Failed to restart RookieView: {err}"))?;
    Ok(true)
}

/// Returns the expected installer path used by tests and QA to compute staging locations.
pub fn expected_staged_path(kind: InstallKind, exe_dir: &Path, version: &str) -> Option<PathBuf> {
    staged_asset_path(kind, exe_dir, version)
}

/// Returns whether the cancellation flag has been set (used by background task helpers).
pub fn is_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_args_strip_post_update_only_before_double_dash() {
        let args: Vec<String> = [
            "--debug-log",
            "--post-update",
            "--",
            "--post-update",
            "photo.png",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert_eq!(
            restart_args(&args),
            vec![
                "--debug-log".to_owned(),
                "--".to_owned(),
                "--post-update".to_owned(),
                "photo.png".to_owned()
            ]
        );
    }

    #[test]
    fn download_rejects_unsupported_install_kinds_before_spawning() {
        let config = AppConfig::default();
        let info = UpdateInfo {
            version: "0.2.0".to_owned(),
            channel: rv_core::UpdateChannel::Stable,
            release_notes_url: "https://example.invalid".to_owned(),
            assets: Default::default(),
            notes: None,
        };
        for kind in [InstallKind::Linux, InstallKind::PortableReadOnly] {
            let result = start_update_download(kind, Path::new("."), &config, &info);
            assert!(result.is_err());
        }
        assert!(
            start_update_download(InstallKind::Portable, Path::new("."), &config, &info).is_err()
        );
    }

    #[test]
    fn windows_arg_quoting_wraps_spaces_and_quotes() {
        assert_eq!(quote_windows_arg("/VERYSILENT"), "/VERYSILENT");
        assert_eq!(
            quote_windows_arg("C:\\Program Files\\RookieView"),
            "\"C:\\Program Files\\RookieView\""
        );
        assert_eq!(quote_windows_arg("a\"b"), "\"a\\\"b\"");
    }
}
