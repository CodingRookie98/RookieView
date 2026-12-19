// SPDX-License-Identifier: GPL-3.0-only
//! Console-subsystem launcher for scripted invocations on Windows.
//!
//! `rookieview.exe` release builds use the Windows GUI subsystem so launching
//! from Explorer never opens a console window. Console-subsystem callers such
//! as PowerShell wait for this wrapper, which forwards arguments to the sibling
//! executable and relays its exit status, keeping `rookieview-cli.exe --version`
//! and other CLI output reliable from scripts.

use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let child_name = if cfg!(windows) {
        "rookieview.exe"
    } else {
        "rookieview"
    };
    let exe = match std::env::current_exe() {
        Ok(path) => path.with_file_name(child_name),
        Err(err) => {
            eprintln!("rookieview-cli: failed to locate executable: {err}");
            return ExitCode::from(1);
        }
    };
    match Command::new(&exe)
        .args(std::env::args_os().skip(1))
        .status()
    {
        Ok(status) => ExitCode::from((status.code().unwrap_or(1) & 0xff) as u8),
        Err(err) => {
            eprintln!(
                "rookieview-cli: failed to launch '{}': {err}",
                exe.display()
            );
            ExitCode::from(1)
        }
    }
}
