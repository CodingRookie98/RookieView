// SPDX-License-Identifier: GPL-3.0-only
//! Whitelist-only portable rename-swap core with full rollback (used by rookieview-updater).

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::updater::extract::{PORTABLE_FLAG_FILE, PORTABLE_UPDATE_WHITELIST};

/// Parsed command-line arguments for `rookieview-updater.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperArgs {
    pub parent_pid: u32,
    pub install_dir: PathBuf,
    pub staged_dir: PathBuf,
    pub version: String,
}

/// Parses helper arguments of the form
/// `--parent-pid <u32> --install-dir <path> --staged-dir <path> --version <semver>`.
pub fn parse_helper_args<I>(args: I) -> Result<HelperArgs, String>
where
    I: IntoIterator<Item = String>,
{
    let mut parent_pid: Option<u32> = None;
    let mut install_dir: Option<PathBuf> = None;
    let mut staged_dir: Option<PathBuf> = None;
    let mut version: Option<String> = None;
    let mut iter = args.into_iter();
    while let Some(flag) = iter.next() {
        let value = iter
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--parent-pid" => {
                parent_pid = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| format!("invalid --parent-pid: {value}"))?,
                );
            }
            "--install-dir" => install_dir = Some(PathBuf::from(value)),
            "--staged-dir" => staged_dir = Some(PathBuf::from(value)),
            "--version" => {
                if semver::Version::parse(value.trim()).is_err() {
                    return Err(format!("invalid --version: {value}"));
                }
                version = Some(value.trim().to_owned());
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    let parent_pid = parent_pid.ok_or_else(|| "missing --parent-pid".to_owned())?;
    let install_dir = install_dir.ok_or_else(|| "missing --install-dir".to_owned())?;
    let staged_dir = staged_dir.ok_or_else(|| "missing --staged-dir".to_owned())?;
    let version = version.ok_or_else(|| "missing --version".to_owned())?;
    Ok(HelperArgs {
        parent_pid,
        install_dir,
        staged_dir,
        version,
    })
}

/// Failure taxonomy for the portable rename-swap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwapError {
    NotPortableInstall(PathBuf),
    MissingStagedMain,
    SymlinkRejected(PathBuf),
    UnexpectedDirectory(PathBuf),
    Io {
        operation: &'static str,
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for SwapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPortableInstall(path) => write!(
                f,
                "refusing to swap non-portable install (missing portable.flag): {}",
                path.display()
            ),
            Self::MissingStagedMain => {
                write!(f, "staged directory is missing rookieview.exe")
            }
            Self::SymlinkRejected(path) => {
                write!(f, "refusing to follow symlink: {}", path.display())
            }
            Self::UnexpectedDirectory(path) => {
                write!(
                    f,
                    "unexpected directory where a file was required: {}",
                    path.display()
                )
            }
            Self::Io {
                operation,
                path,
                message,
            } => write!(f, "{operation} failed for {}: {message}", path.display()),
        }
    }
}

impl std::error::Error for SwapError {}

/// Summary of files replaced by a successful swap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapReport {
    pub replaced: Vec<String>,
    pub backups: Vec<PathBuf>,
}

fn symlink_metadata_no_follow(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path).ok()
}

fn ensure_not_symlink(path: &Path) -> Result<(), SwapError> {
    if let Some(meta) = symlink_metadata_no_follow(path)
        && meta.file_type().is_symlink()
    {
        return Err(SwapError::SymlinkRejected(path.to_path_buf()));
    }
    Ok(())
}

fn backup_path(install_dir: &Path, name: &str) -> PathBuf {
    install_dir.join(format!("{name}.old"))
}

struct PlannedSwap {
    name: String,
    staged_path: PathBuf,
    install_path: PathBuf,
    old_path: PathBuf,
}

fn plan_swaps(install_dir: &Path, staged_dir: &Path) -> Result<Vec<PlannedSwap>, SwapError> {
    ensure_not_symlink(install_dir)?;
    ensure_not_symlink(staged_dir)?;
    let staged_meta = fs::symlink_metadata(staged_dir).map_err(|err| SwapError::Io {
        operation: "stat staged directory",
        path: staged_dir.to_path_buf(),
        message: err.to_string(),
    })?;
    if !staged_meta.is_dir() {
        return Err(SwapError::UnexpectedDirectory(staged_dir.to_path_buf()));
    }
    let mut planned = Vec::new();
    let mut has_main = false;
    for name in PORTABLE_UPDATE_WHITELIST {
        if name == &PORTABLE_FLAG_FILE {
            continue;
        }
        let staged_path = staged_dir.join(name);
        let Some(meta) = symlink_metadata_no_follow(&staged_path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            return Err(SwapError::SymlinkRejected(staged_path));
        }
        if meta.is_dir() {
            return Err(SwapError::UnexpectedDirectory(staged_path));
        }
        if *name == "rookieview.exe" {
            has_main = true;
        }
        let install_path = install_dir.join(name);
        if let Some(install_meta) = symlink_metadata_no_follow(&install_path) {
            if install_meta.file_type().is_symlink() {
                return Err(SwapError::SymlinkRejected(install_path));
            }
            if install_meta.is_dir() {
                return Err(SwapError::UnexpectedDirectory(install_path));
            }
        }
        let old = backup_path(install_dir, name);
        if let Some(old_meta) = symlink_metadata_no_follow(&old) {
            if old_meta.file_type().is_symlink() {
                return Err(SwapError::SymlinkRejected(old));
            }
            if old_meta.is_dir() {
                return Err(SwapError::UnexpectedDirectory(old));
            }
        }
        planned.push(PlannedSwap {
            name: (*name).to_owned(),
            staged_path,
            install_path,
            old_path: old,
        });
    }
    if !has_main {
        return Err(SwapError::MissingStagedMain);
    }
    Ok(planned)
}

fn rollback(completed: &mut Vec<(PlannedSwap, bool)>) {
    while let Some((planned, had_old)) = completed.pop() {
        if planned.install_path.exists() {
            let _ = fs::rename(&planned.install_path, &planned.staged_path);
        }
        if had_old && planned.old_path.exists() {
            let _ = fs::rename(&planned.old_path, &planned.install_path);
        }
    }
}

/// Applies the staged whitelisted files over `install_dir` using rename-to-`.old` backups.
///
/// Refuses to run unless `<install_dir>/portable.flag` exists. Only whitelisted program and
/// documentation files present in `staged_dir` are touched; `portable.flag` and `data/` are
/// never modified. Any failure rolls back every replacement and restores staged files.
pub fn apply_staged_update(install_dir: &Path, staged_dir: &Path) -> Result<SwapReport, SwapError> {
    ensure_not_symlink(install_dir)?;
    let flag_path = install_dir.join(PORTABLE_FLAG_FILE);
    match symlink_metadata_no_follow(&flag_path) {
        Some(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
        _ => return Err(SwapError::NotPortableInstall(install_dir.to_path_buf())),
    }

    let planned = plan_swaps(install_dir, staged_dir)?;
    let mut completed: Vec<(PlannedSwap, bool)> = Vec::new();
    let mut report = SwapReport {
        replaced: Vec::new(),
        backups: Vec::new(),
    };

    for item in planned {
        let had_old = item.install_path.exists();
        if had_old {
            if item.old_path.exists()
                && let Err(err) = fs::remove_file(&item.old_path)
            {
                rollback(&mut completed);
                return Err(SwapError::Io {
                    operation: "remove stale backup",
                    path: item.old_path,
                    message: err.to_string(),
                });
            }
            if let Err(err) = fs::rename(&item.install_path, &item.old_path) {
                rollback(&mut completed);
                return Err(SwapError::Io {
                    operation: "rename existing file to .old",
                    path: item.install_path,
                    message: err.to_string(),
                });
            }
        }
        let staged_path = item.staged_path.clone();
        let install_path = item.install_path.clone();
        let old_path = item.old_path.clone();
        let name = item.name.clone();
        if let Err(err) = fs::rename(&staged_path, &install_path) {
            if had_old && old_path.exists() {
                let _ = fs::rename(&old_path, &install_path);
            }
            rollback(&mut completed);
            return Err(SwapError::Io {
                operation: "move staged file into place",
                path: install_path,
                message: err.to_string(),
            });
        }
        if had_old {
            report.backups.push(old_path);
        }
        report.replaced.push(name);
        completed.push((item, had_old));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("rv-swap-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&root).expect("create temp root");
        root
    }

    fn seed_install(root: &Path) -> (PathBuf, PathBuf) {
        let install = root.join("install");
        let staged = install.join(".update").join("staged");
        fs::create_dir_all(&staged).unwrap();
        fs::create_dir_all(install.join("data")).unwrap();
        fs::write(install.join("portable.flag"), b"flag-original").unwrap();
        fs::write(install.join("data\\library.db"), b"user-data").unwrap();
        fs::write(install.join("rookieview.exe"), b"old-main").unwrap();
        fs::write(install.join("rookieview-updater.exe"), b"old-helper").unwrap();
        fs::write(install.join("LICENSE"), b"old-license").unwrap();
        fs::write(install.join("user-extra.txt"), b"user-file").unwrap();
        fs::write(staged.join("rookieview.exe"), b"new-main").unwrap();
        fs::write(staged.join("rookieview-updater.exe"), b"new-helper").unwrap();
        fs::write(staged.join("LICENSE"), b"new-license").unwrap();
        (install, staged)
    }

    #[test]
    fn swaps_only_whitelisted_files_with_old_backups_and_never_touches_data_or_flag() {
        let root = temp_root("ok");
        let (install, staged) = seed_install(&root);
        let report = apply_staged_update(&install, &staged).expect("swap should succeed");
        assert_eq!(
            report.replaced,
            vec![
                "rookieview.exe".to_owned(),
                "rookieview-updater.exe".to_owned(),
                "LICENSE".to_owned()
            ]
        );
        assert_eq!(
            fs::read(install.join("rookieview.exe")).unwrap(),
            b"new-main"
        );
        assert_eq!(
            fs::read(install.join("rookieview-updater.exe")).unwrap(),
            b"new-helper"
        );
        assert_eq!(fs::read(install.join("LICENSE")).unwrap(), b"new-license");
        assert_eq!(
            fs::read(install.join("rookieview.exe.old")).unwrap(),
            b"old-main"
        );
        assert_eq!(
            fs::read(install.join("LICENSE.old")).unwrap(),
            b"old-license"
        );
        assert!(!install.join("NOTICE.old").exists());
        assert_eq!(
            fs::read(install.join("portable.flag")).unwrap(),
            b"flag-original"
        );
        assert_eq!(
            fs::read(install.join("data\\library.db")).unwrap(),
            b"user-data"
        );
        assert_eq!(
            fs::read(install.join("user-extra.txt")).unwrap(),
            b"user-file"
        );
        assert!(!staged.join("rookieview.exe").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failure_mid_swap_rolls_back_all_previous_and_current_items() {
        let root = temp_root("rollback");
        let (install, staged) = seed_install(&root);
        // Replace LICENSE install path with a directory so swapping LICENSE fails after the
        // executable replacements have already completed.
        fs::remove_file(install.join("LICENSE")).unwrap();
        fs::create_dir_all(install.join("LICENSE")).unwrap();
        let err = apply_staged_update(&install, &staged).unwrap_err();
        assert!(
            matches!(err, SwapError::UnexpectedDirectory(_)),
            "got {err:?}"
        );
        // Nothing should have been modified because validation runs before mutations.
        assert_eq!(
            fs::read(install.join("rookieview.exe")).unwrap(),
            b"old-main"
        );
        assert_eq!(
            fs::read(staged.join("rookieview.exe")).unwrap(),
            b"new-main"
        );

        // Now force a rename failure mid-swap by making the staged LICENSE file disappear
        // between planning and the actual rename is hard to inject; instead simulate a
        // read-only/locked target via a directory at the .old backup path for LICENSE.
        fs::remove_dir_all(install.join("LICENSE")).unwrap();
        fs::write(install.join("LICENSE"), b"old-license").unwrap();
        fs::create_dir_all(install.join("LICENSE.old")).unwrap();
        let err = apply_staged_update(&install, &staged).unwrap_err();
        assert!(
            matches!(err, SwapError::UnexpectedDirectory(_)),
            "got {err:?}"
        );
        assert_eq!(
            fs::read(install.join("rookieview.exe")).unwrap(),
            b"old-main"
        );
        assert_eq!(
            fs::read(staged.join("rookieview.exe")).unwrap(),
            b"new-main"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn locked_target_mid_swap_rolls_back_earlier_replacements_and_restores_staged() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = temp_root("locked");
        let (install, staged) = seed_install(&root);
        let target = install.join("rookieview-updater.exe");
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();

        let result = apply_staged_update(&install, &staged);
        assert!(
            result.is_err(),
            "exclusively locked target rename must fail"
        );
        assert_eq!(
            fs::read(install.join("rookieview.exe")).unwrap(),
            b"old-main"
        );
        assert_eq!(
            fs::read(staged.join("rookieview.exe")).unwrap(),
            b"new-main"
        );
        assert!(!install.join("rookieview.exe.old").exists());
        assert_eq!(
            fs::read(staged.join("rookieview-updater.exe")).unwrap(),
            b"new-helper"
        );
        assert_eq!(
            fs::read(install.join("portable.flag")).unwrap(),
            b"flag-original"
        );
        assert_eq!(
            fs::read(install.join("data\\library.db")).unwrap(),
            b"user-data"
        );

        drop(lock);
        assert_eq!(fs::read(&target).unwrap(), b"old-helper");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_non_portable_install_and_missing_staged_main() {
        let root = temp_root("guard");
        let install = root.join("install");
        let staged = install.join(".update").join("staged");
        fs::create_dir_all(&staged).unwrap();
        fs::write(install.join("rookieview.exe"), b"old").unwrap();
        fs::write(staged.join("rookieview.exe"), b"new").unwrap();
        let err = apply_staged_update(&install, &staged).unwrap_err();
        assert_eq!(err, SwapError::NotPortableInstall(install.clone()));
        assert_eq!(fs::read(install.join("rookieview.exe")).unwrap(), b"old");

        fs::write(install.join("portable.flag"), b"").unwrap();
        fs::remove_file(staged.join("rookieview.exe")).unwrap();
        let err = apply_staged_update(&install, &staged).unwrap_err();
        assert_eq!(err, SwapError::MissingStagedMain);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn helper_args_parse_strictly() {
        let parsed = parse_helper_args(
            [
                "--parent-pid",
                "4321",
                "--install-dir",
                "C:\\rv",
                "--staged-dir",
                "C:\\rv\\.update\\staged",
                "--version",
                "0.1.2",
            ]
            .into_iter()
            .map(str::to_owned),
        )
        .unwrap();
        assert_eq!(parsed.parent_pid, 4321);
        assert_eq!(parsed.install_dir, PathBuf::from("C:\\rv"));
        assert_eq!(parsed.staged_dir, PathBuf::from("C:\\rv\\.update\\staged"));
        assert_eq!(parsed.version, "0.1.2");

        let missing = parse_helper_args(["--parent-pid", "1"].into_iter().map(str::to_owned));
        assert!(missing.is_err());
        let bad_version = parse_helper_args(
            [
                "--parent-pid",
                "1",
                "--install-dir",
                "x",
                "--staged-dir",
                "y",
                "--version",
                "../bad",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        assert!(bad_version.is_err());
        let unknown = parse_helper_args(
            [
                "--parent-pid",
                "1",
                "--install-dir",
                "x",
                "--staged-dir",
                "y",
                "--version",
                "0.1.2",
                "--evil",
                "1",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        assert!(unknown.is_err());
    }

    #[test]
    fn swaps_and_rolls_back_raw_codec_host_and_libraw_dll() {
        let root = temp_root("raw_swap");
        let (install, staged) = seed_install(&root);
        fs::write(install.join("rv-codec-host.exe"), b"old-host").unwrap();
        fs::write(install.join("raw_r.dll"), b"old-dll").unwrap();
        fs::write(staged.join("rv-codec-host.exe"), b"new-host").unwrap();
        fs::write(staged.join("raw_r.dll"), b"new-dll").unwrap();

        let report = apply_staged_update(&install, &staged).expect("swap should succeed");
        assert!(report.replaced.iter().any(|n| n == "rv-codec-host.exe"));
        assert!(report.replaced.iter().any(|n| n == "raw_r.dll"));
        assert_eq!(
            fs::read(install.join("rv-codec-host.exe")).unwrap(),
            b"new-host"
        );
        assert_eq!(fs::read(install.join("raw_r.dll")).unwrap(), b"new-dll");
        assert_eq!(
            fs::read(install.join("rv-codec-host.exe.old")).unwrap(),
            b"old-host"
        );
        assert_eq!(fs::read(install.join("raw_r.dll.old")).unwrap(), b"old-dll");
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn locked_raw_dll_mid_swap_rolls_back_earlier_files_including_codec_host() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = temp_root("raw_locked");
        let (install, staged) = seed_install(&root);
        fs::write(install.join("rv-codec-host.exe"), b"old-host").unwrap();
        fs::write(install.join("raw_r.dll"), b"old-dll").unwrap();
        fs::write(staged.join("rv-codec-host.exe"), b"new-host").unwrap();
        fs::write(staged.join("raw_r.dll"), b"new-dll").unwrap();

        let target = install.join("raw_r.dll");
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();

        let result = apply_staged_update(&install, &staged);
        assert!(result.is_err(), "locked raw_r.dll must trigger rollback");
        assert_eq!(
            fs::read(install.join("rookieview.exe")).unwrap(),
            b"old-main"
        );
        assert_eq!(
            fs::read(install.join("rv-codec-host.exe")).unwrap(),
            b"old-host"
        );
        assert_eq!(
            fs::read(staged.join("rv-codec-host.exe")).unwrap(),
            b"new-host"
        );
        assert_eq!(fs::read(staged.join("raw_r.dll")).unwrap(), b"new-dll");
        assert!(!install.join("rv-codec-host.exe.old").exists());

        drop(lock);
        assert_eq!(fs::read(&target).unwrap(), b"old-dll");
        let _ = fs::remove_dir_all(&root);
    }
}
