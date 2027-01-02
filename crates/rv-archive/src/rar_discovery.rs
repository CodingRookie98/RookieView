// SPDX-License-Identifier: GPL-3.0-only
//! External RAR/CBR extractor discovery and version validation (ADR-0014 D-03).
//!
//! This module never links a non-free RAR library or ships an extractor binary. It validates
//! user-installed `7-Zip` or `UnRAR` executables, which `rv-app` can additionally probe via
//! Windows-native registry paths and pass in through the injection seams below.
//!
//! Why candidates are an injectable slice rather than a fixed constant: Windows path discovery
//! needs `windows-sys` registry APIs owned by `rv-app`, while `rv-archive` stays free of
//! platform crates. `rv-app` obtains registry candidates and passes them here; this module
//! performs only the bounded filesystem/process validation.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rv_core::ImageError;
use rv_core::document_ref::ArchiveErrorKind;

use crate::common::archive_err;

/// Supported external extractor flavors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalToolFlavor {
    /// 7-Zip CLI (`7z.exe` on Windows, `7zz`/`7z` on Unix).
    SevenZip,
    /// RARLAB `UnRAR.exe` / `unrar` (never `WinRAR.exe` GUI).
    UnRar,
}

impl ExternalToolFlavor {
    /// Minimum accepted `(major, minor)` version.
    pub const fn minimum_version(self) -> (u32, u32) {
        match self {
            // 7-Zip 24.01+ handles RAR5 and RAR7 large dictionaries (>4 GiB).
            Self::SevenZip => (24, 1),
            // UnRAR 7.00+ supports RAR5; 7.30+ is recommended and logged as a warning.
            Self::UnRar => (7, 0),
        }
    }

    /// Human-readable tool label used in diagnostics (never includes secrets).
    pub const fn label(self) -> &'static str {
        match self {
            Self::SevenZip => "7-Zip",
            Self::UnRar => "UnRAR",
        }
    }
}

/// Validated external extractor descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalToolInfo {
    /// Absolute or caller-provided executable path.
    pub path: PathBuf,
    /// Detected extractor flavor.
    pub flavor: ExternalToolFlavor,
    /// Parsed `(major, minor)` version from the official banner.
    pub version: (u32, u32),
}

/// Minimum recommended UnRAR version for RAR7/archive robustness (advisory, never a hard gate).
pub const RECOMMENDED_UNRAR_VERSION: (u32, u32) = (7, 30);

/// Validate and discover external extractors.
///
/// - When `explicit` is `Some`, **only** that path is validated; any failure is returned
///   directly and no fallback candidate is consulted (no silent fallback).
/// - Otherwise `candidates` (injected by `rv-app` from Windows registry or platform probing) is
///   consulted first; when none pass, safe standard install locations for the current OS are
///   tried. A bare `PATH` lookup is never used on Windows (prevents cwd/PATH hijacking).
pub fn discover_external_tools(
    explicit: Option<&Path>,
    candidates: &[PathBuf],
) -> Result<Vec<ExternalToolInfo>, ImageError> {
    if let Some(path) = explicit {
        return probe_tool(path).map(|tool| vec![tool]);
    }
    let mut tried = Vec::new();
    for candidate in candidates {
        if tried.contains(candidate) {
            continue;
        }
        tried.push(candidate.clone());
        if let Ok(tool) = probe_tool(candidate) {
            return Ok(vec![tool]);
        }
    }
    for candidate in default_candidates() {
        if tried.contains(&candidate) {
            continue;
        }
        if let Ok(tool) = probe_tool(&candidate) {
            return Ok(vec![tool]);
        }
    }
    Err(archive_err(
        ArchiveErrorKind::ExternalToolMissing,
        "no supported 7-Zip (24.01+) or UnRAR (7.00+) executable was found; install one or set an explicit path in Settings",
    ))
}

/// Standard install locations for the current OS (never bare `PATH` on Windows).
pub fn default_candidates() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut out = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(var) {
                out.push(PathBuf::from(&base).join("7-Zip").join("7z.exe"));
                out.push(PathBuf::from(&base).join("WinRAR").join("UnRAR.exe"));
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        let mut out = vec![
            PathBuf::from("/usr/bin/7zz"),
            PathBuf::from("/usr/local/bin/7zz"),
        ];
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                for name in ["7zz", "7z", "unrar"] {
                    let candidate = dir.join(name);
                    if !out.contains(&candidate) {
                        out.push(candidate);
                    }
                }
            }
        }
        out
    }
}

/// Validate one executable path: regular file, no `7zr`, official banner, minimum version.
pub fn probe_tool(path: &Path) -> Result<ExternalToolInfo, ImageError> {
    let metadata = std::fs::metadata(path).map_err(|_| {
        archive_err(
            ArchiveErrorKind::ExternalToolMissing,
            format!("external archive tool not found: {}", path.display()),
        )
    })?;
    if !metadata.is_file() {
        return Err(archive_err(
            ArchiveErrorKind::ExternalToolMissing,
            format!(
                "external archive tool path is not a regular file: {}",
                path.display()
            ),
        ));
    }
    // A 7zr binary rejects RAR by design; refuse it by file name before running it.
    if is_7zr_path(path) {
        return Err(archive_err(
            ArchiveErrorKind::ExternalToolTooOld,
            "7zr is rejected: it has no RAR support; install 7-Zip 24.01+ (7z.exe/7zz)",
        ));
    }
    let banner = read_tool_banner(path)?;
    let (flavor, version, has_rar) = parse_official_banner(&banner).ok_or_else(|| {
        archive_err(
            ArchiveErrorKind::ExternalToolMissing,
            format!(
                "could not identify a supported 7-Zip/UnRAR banner from {}",
                path.display()
            ),
        )
    })?;
    if !has_rar {
        return Err(archive_err(
            ArchiveErrorKind::ExternalToolTooOld,
            format!(
                "{} does not report RAR support; install 7-Zip 24.01+ or UnRAR 7.00+",
                path.display()
            ),
        ));
    }
    let minimum = flavor.minimum_version();
    if version < minimum {
        return Err(archive_err(
            ArchiveErrorKind::ExternalToolTooOld,
            format!(
                "{} {}.{:02} is too old; require >= {}.{:02}",
                flavor.label(),
                version.0,
                version.1,
                minimum.0,
                minimum.1
            ),
        ));
    }
    if flavor == ExternalToolFlavor::UnRar && version < RECOMMENDED_UNRAR_VERSION {
        eprintln!(
            "rv-archive: UnRAR {}.{:02} detected; {} {}.{:02}+ is recommended for RAR7 archives",
            version.0,
            version.1,
            flavor.label(),
            RECOMMENDED_UNRAR_VERSION.0,
            RECOMMENDED_UNRAR_VERSION.1
        );
    }
    Ok(ExternalToolInfo {
        path: path.to_path_buf(),
        flavor,
        version,
    })
}

fn is_7zr_path(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.eq_ignore_ascii_case("7zr"))
}

/// Probe the tool's official non-mutating banner without ever running interactive extraction.
///
/// `UnRAR.exe` without arguments enters an interactive prompt and hangs on `stdin`; therefore
/// UnRAR is probed with `-version` (or `--help`). 7-Zip is probed with `i` which prints its
/// version and supported-format table.
fn read_tool_banner(path: &Path) -> Result<String, ImageError> {
    let probes: &[&[&str]] = if is_unrar_name(path) {
        &[&["-version"], &["--help"]]
    } else {
        &[&["i"]]
    };
    for args in probes {
        let Ok(output) = Command::new(path)
            .args(*args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
        else {
            continue;
        };
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if parse_official_banner(&text).is_some() {
            return Ok(text);
        }
    }
    Err(archive_err(
        ArchiveErrorKind::ExternalToolMissing,
        format!(
            "external archive tool is not executable or did not print a banner: {}",
            path.display()
        ),
    ))
}

fn is_unrar_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            let lower = name.to_ascii_lowercase();
            lower.starts_with("unrar")
        })
}

/// Parse the official banner. Returns `(flavor, (major, minor), supports_rar)`.
fn parse_official_banner(text: &str) -> Option<(ExternalToolFlavor, (u32, u32), bool)> {
    let lower = text.to_ascii_lowercase();
    let has_rar = has_rar_support(&lower);
    if let Some(version) = parse_version_after(text, "7-zip") {
        return Some((ExternalToolFlavor::SevenZip, version, has_rar));
    }
    if let Some(version) = parse_version_after(text, "unrar") {
        return Some((ExternalToolFlavor::UnRar, version, has_rar));
    }
    None
}

/// `7zr` prints "Minimal 7z & xz console version (no RAR support)" and excludes RAR from the
/// format table; require an explicit RAR-capable indicator.
fn has_rar_support(lower: &str) -> bool {
    if lower.contains("no rar support") || lower.contains("does not support rar") {
        return false;
    }
    // Real 7-Zip `i` and already-constructed listings may mention RAR either as a format line
    // (`rar rar5`) or in prose; require a standalone `rar` token so "unrar" brand lines alone
    // do not satisfy the check for a 7-Zip binary.
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token == "rar" || token == "rar5")
}

/// Find `keyword` (case-insensitive) and parse the immediately following `major.minor[.patch]`.
fn parse_version_after(text: &str, keyword: &str) -> Option<(u32, u32)> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find(keyword)?;
    let rest = &text[idx + keyword.len()..];
    let mut chars = rest.char_indices();
    let start = chars.find(|(_, c)| c.is_ascii_digit())?.0;
    let tail = &rest[start..];
    let digits_and_dots: String = tail
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = digits_and_dots.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    Some((major, minor))
}
