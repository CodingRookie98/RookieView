// SPDX-License-Identifier: GPL-3.0-only
//! Portable rename-swap helper (Windows GUI subsystem, no console flash, no UPX).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("rookieview-updater: portable update helper is only supported on Windows");
    std::process::exit(1);
}

#[cfg(target_os = "windows")]
mod windows_helper {
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use std::time::Duration;

    use rv_app::updater_swap::{apply_staged_update, parse_helper_args};

    const WAIT_TIMEOUT: Duration = Duration::from_secs(60);
    const STATUS_FILE_NAME: &str = "update-status.json";
    const STAGED_RELATIVE_PATH: [&str; 2] = [".update", "staged"];

    pub fn write_status(install_dir: &Path, status: &str, version: &str, detail: &str) {
        let update_dir = install_dir.join(".update");
        if fs::create_dir_all(&update_dir).is_err() {
            return;
        }
        let payload = serde_json::json!({
            "status": status,
            "version": version,
            "detail": detail,
        })
        .to_string();
        let tmp = update_dir.join(format!("{STATUS_FILE_NAME}.tmp"));
        let final_path = update_dir.join(STATUS_FILE_NAME);
        if fs::write(&tmp, payload.as_bytes()).is_ok() {
            let _ = fs::remove_file(&final_path);
            let _ = fs::rename(&tmp, &final_path);
        }
    }

    fn wait_for_process_exit(pid: u32, timeout: Duration) -> bool {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::Storage::FileSystem::SYNCHRONIZE;
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
        if pid == 0 {
            return true;
        }
        // SAFETY: OpenProcess returns an owned handle or null; the handle is closed below.
        let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        if handle.is_null() {
            return true;
        }
        let timeout_ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: handle is a valid process handle and timeout_ms fits in u32.
        let wait_result = unsafe { WaitForSingleObject(handle, timeout_ms) };
        // SAFETY: handle is closed exactly once.
        unsafe {
            CloseHandle(handle);
        }
        wait_result == 0
    }

    fn launch_rookieview(install_dir: &Path, post_update: bool) -> bool {
        let exe = install_dir.join("rookieview.exe");
        let mut command = Command::new(exe);
        if post_update {
            command.arg("--post-update");
        }
        command.current_dir(install_dir);
        command.spawn().is_ok()
    }

    pub fn run() -> i32 {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let parsed = match parse_helper_args(args) {
            Ok(parsed) => parsed,
            Err(err) => {
                eprintln!("rookieview-updater: {err}");
                return 2;
            }
        };
        let Ok(install_dir) = fs::canonicalize(&parsed.install_dir) else {
            eprintln!("rookieview-updater: install directory is not accessible");
            return 2;
        };
        let Ok(staged_dir) = fs::canonicalize(&parsed.staged_dir) else {
            write_status(
                &install_dir,
                "failed",
                &parsed.version,
                "staged directory is missing",
            );
            return 4;
        };
        let mut expected_staged = install_dir.clone();
        for component in STAGED_RELATIVE_PATH {
            expected_staged.push(component);
        }
        if staged_dir != expected_staged {
            write_status(
                &install_dir,
                "rejected",
                &parsed.version,
                "staged directory must equal <install-dir>/.update/staged",
            );
            return 2;
        }
        if !wait_for_process_exit(parsed.parent_pid, WAIT_TIMEOUT) {
            write_status(
                &install_dir,
                "wait-timeout",
                &parsed.version,
                "parent process did not exit before timeout",
            );
            return 3;
        }
        match apply_staged_update(&install_dir, &staged_dir) {
            Ok(report) => {
                write_status(
                    &install_dir,
                    "applied",
                    &parsed.version,
                    &format!("replaced {} files", report.replaced.len()),
                );
                if launch_rookieview(&install_dir, true) {
                    0
                } else {
                    write_status(
                        &install_dir,
                        "relaunch-failed",
                        &parsed.version,
                        "new version applied but relaunch failed",
                    );
                    5
                }
            }
            Err(err) => {
                write_status(&install_dir, "failed", &parsed.version, &err.to_string());
                let _ = launch_rookieview(&install_dir, false);
                4
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn main() {
    std::process::exit(windows_helper::run());
}
