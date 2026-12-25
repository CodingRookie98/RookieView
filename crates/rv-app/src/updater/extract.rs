// SPDX-License-Identifier: GPL-3.0-only
//! Strict whitelist extraction for portable update ZIP archives (Zip-Slip / symlink safe).

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::ZipArchive;

/// Portable ZIP entry whitelist. Only these files may ever be extracted or swapped.
pub const PORTABLE_UPDATE_WHITELIST: &[&str] = &[
    "rookieview.exe",
    "rookieview-cli.exe",
    "rookieview-updater.exe",
    "rv-codec-host.exe",
    "raw_r.dll",
    "LICENSE",
    "NOTICE",
    "THIRD_PARTY_NOTICES.md",
    "THIRD_PARTY_LICENSES.txt",
    "ATTRIBUTION.md",
];

/// Marker file that portable updates must never touch.
pub const PORTABLE_FLAG_FILE: &str = "portable.flag";
/// Per-entry uncompressed size cap (256 MiB).
pub const MAX_ZIP_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
/// Total uncompressed size cap across the archive (512 MiB).
pub const MAX_ZIP_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

/// Strict extraction error taxonomy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractError {
    Io(String),
    Zip(String),
    UnexpectedEntry(String),
    UnsafeEntry(String),
    UnsupportedCompression(String),
    EncryptedEntry(String),
    DuplicateEntry(String),
    EntryTooLarge(String),
    ArchiveTooLarge,
    SizeMismatch {
        name: String,
        expected: u64,
        actual: u64,
    },
    MissingRequiredFile(&'static str),
    SymlinkDestination(String),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "portable update I/O error: {msg}"),
            Self::Zip(msg) => write!(f, "portable update archive error: {msg}"),
            Self::UnexpectedEntry(name) => write!(f, "archive entry is not allow-listed: {name}"),
            Self::UnsafeEntry(name) => write!(f, "archive entry path is unsafe: {name}"),
            Self::UnsupportedCompression(name) => {
                write!(f, "archive entry uses unsupported compression: {name}")
            }
            Self::EncryptedEntry(name) => write!(f, "encrypted archive entry rejected: {name}"),
            Self::DuplicateEntry(name) => write!(f, "duplicate archive entry rejected: {name}"),
            Self::EntryTooLarge(name) => write!(f, "archive entry too large: {name}"),
            Self::ArchiveTooLarge => write!(f, "archive exceeds maximum total uncompressed size"),
            Self::SizeMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "archive entry size mismatch for {name}: expected {expected}, got {actual}"
            ),
            Self::MissingRequiredFile(name) => {
                write!(f, "archive is missing required file: {name}")
            }
            Self::SymlinkDestination(path) => {
                write!(f, "refusing to write through symlink destination: {path}")
            }
        }
    }
}

impl std::error::Error for ExtractError {}

/// Returns `true` when `name` is an exact portable update whitelist entry.
pub fn is_whitelisted_portable_name(name: &str) -> bool {
    PORTABLE_UPDATE_WHITELIST.contains(&name)
}

fn has_unsafe_path_shape(name: &str) -> bool {
    name.is_empty()
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
}

struct PlannedEntry {
    index: usize,
    name: String,
    size: u64,
}

/// Extracts only whitelisted program/document files from `zip_path` into `staged_dir`.
///
/// The archive is validated completely before any file is written. `portable.flag` entries
/// are accepted and skipped without ever touching the install directory. Any path traversal,
/// absolute/drive path, symlink, encrypted entry, unsupported compression, duplicate entry,
/// unknown file, or oversized entry/sum rejects the entire archive.
pub fn extract_portable_update_zip(
    zip_path: &Path,
    staged_dir: &Path,
) -> Result<Vec<String>, ExtractError> {
    let file = File::open(zip_path).map_err(|err| ExtractError::Io(err.to_string()))?;
    let mut archive = ZipArchive::new(file).map_err(|err| ExtractError::Zip(err.to_string()))?;
    if let Ok(meta) = fs::symlink_metadata(staged_dir)
        && meta.file_type().is_symlink()
    {
        return Err(ExtractError::SymlinkDestination(
            staged_dir.display().to_string(),
        ));
    }

    let mut planned: Vec<PlannedEntry> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive
            .by_index_raw(index)
            .map_err(|err| ExtractError::Zip(err.to_string()))?;
        let name = entry
            .name()
            .map_err(|err| ExtractError::Zip(err.to_string()))?
            .into_owned();
        if has_unsafe_path_shape(&name) {
            return Err(ExtractError::UnsafeEntry(name));
        }
        if name == PORTABLE_FLAG_FILE {
            seen.push(name);
            continue;
        }
        if !is_whitelisted_portable_name(&name) {
            return Err(ExtractError::UnexpectedEntry(name));
        }
        if entry.is_dir() {
            return Err(ExtractError::UnsafeEntry(name));
        }
        if entry.is_symlink() {
            return Err(ExtractError::UnsafeEntry(name));
        }
        if let Some(mode) = entry.unix_mode()
            && (mode & 0o170000) == 0o120000
        {
            return Err(ExtractError::UnsafeEntry(name));
        }
        if entry.encrypted() {
            return Err(ExtractError::EncryptedEntry(name));
        }
        if !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(ExtractError::UnsupportedCompression(name));
        }
        if seen.iter().any(|existing| existing == &name) {
            return Err(ExtractError::DuplicateEntry(name));
        }
        let size = entry.size();
        if size > MAX_ZIP_ENTRY_BYTES {
            return Err(ExtractError::EntryTooLarge(name));
        }
        total = total.saturating_add(size);
        if total > MAX_ZIP_TOTAL_BYTES {
            return Err(ExtractError::ArchiveTooLarge);
        }
        seen.push(name.clone());
        planned.push(PlannedEntry { index, name, size });
    }

    for required in ["rookieview.exe", "rookieview-updater.exe"] {
        if !planned.iter().any(|entry| entry.name == required) {
            return Err(ExtractError::MissingRequiredFile(required));
        }
    }

    if let Some(parent) = staged_dir.parent() {
        if let Ok(meta) = fs::symlink_metadata(parent)
            && meta.file_type().is_symlink()
        {
            return Err(ExtractError::SymlinkDestination(
                parent.display().to_string(),
            ));
        }
        fs::create_dir_all(parent).map_err(|err| ExtractError::Io(err.to_string()))?;
    }
    fs::create_dir_all(staged_dir).map_err(|err| ExtractError::Io(err.to_string()))?;
    if let Ok(meta) = fs::symlink_metadata(staged_dir)
        && meta.file_type().is_symlink()
    {
        return Err(ExtractError::SymlinkDestination(
            staged_dir.display().to_string(),
        ));
    }

    let mut extracted = Vec::new();
    for planned_entry in &planned {
        let entry = archive
            .by_index(planned_entry.index)
            .map_err(|err| ExtractError::Zip(err.to_string()))?;
        let destination = staged_dir.join(&planned_entry.name);
        if let Ok(meta) = fs::symlink_metadata(&destination) {
            if meta.file_type().is_symlink() {
                return Err(ExtractError::SymlinkDestination(
                    destination.display().to_string(),
                ));
            }
            if meta.is_dir() {
                return Err(ExtractError::UnsafeEntry(planned_entry.name.clone()));
            }
        }
        let part_path = append_part_suffix(&destination);
        let mut out = File::create(&part_path).map_err(|err| ExtractError::Io(err.to_string()))?;
        let mut limited = entry.take(planned_entry.size.saturating_add(1));
        let copied = io::copy(&mut limited, &mut out).map_err(|err| {
            let _ = fs::remove_file(&part_path);
            ExtractError::Io(err.to_string())
        })?;
        if let Err(err) = out.flush() {
            let _ = fs::remove_file(&part_path);
            return Err(ExtractError::Io(err.to_string()));
        }
        drop(out);
        if copied != planned_entry.size {
            let _ = fs::remove_file(&part_path);
            return Err(ExtractError::SizeMismatch {
                name: planned_entry.name.clone(),
                expected: planned_entry.size,
                actual: copied,
            });
        }
        if destination.exists() {
            fs::remove_file(&destination).map_err(|err| {
                let _ = fs::remove_file(&part_path);
                ExtractError::Io(err.to_string())
            })?;
        }
        fs::rename(&part_path, &destination).map_err(|err| {
            let _ = fs::remove_file(&part_path);
            ExtractError::Io(err.to_string())
        })?;
        extracted.push(planned_entry.name.clone());
    }
    Ok(extracted)
}

fn append_part_suffix(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let cursor = Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("start file");
            writer.write_all(data).expect("write file");
        }
        writer.finish().expect("finish zip").into_inner()
    }

    fn temp_root(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("rv-extract-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&root).expect("create temp root");
        root
    }

    fn write_zip(root: &Path, bytes: &[u8]) -> PathBuf {
        let path = root.join("update.zip");
        fs::write(&path, bytes).expect("write zip");
        path
    }

    #[test]
    fn extracts_only_whitelisted_files_and_never_writes_portable_flag() {
        let root = temp_root("ok");
        let zip = write_zip(
            &root,
            &build_zip(&[
                ("rookieview.exe", b"new-main"),
                ("rookieview-updater.exe", b"new-helper"),
                ("LICENSE", b"license"),
                ("portable.flag", b"OVERWRITE-ATTEMPT"),
            ]),
        );
        let staged = root.join("install\\.update\\staged");
        fs::create_dir_all(root.join("install")).expect("install dir");
        fs::write(root.join("install\\portable.flag"), b"original-flag").expect("flag");
        let extracted = extract_portable_update_zip(&zip, &staged).expect("extract");
        assert_eq!(
            extracted,
            vec![
                "rookieview.exe".to_owned(),
                "rookieview-updater.exe".to_owned(),
                "LICENSE".to_owned()
            ]
        );
        assert_eq!(
            fs::read(staged.join("rookieview.exe")).unwrap(),
            b"new-main"
        );
        assert!(!staged.join("portable.flag").exists());
        assert_eq!(
            fs::read(root.join("install\\portable.flag")).unwrap(),
            b"original-flag"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_zip_slip_absolute_drive_unknown_and_symlink_entries() {
        let cases: [(&str, &[u8]); 5] = [
            ("../evil.exe", b"x"),
            ("sub/rookieview.exe", b"x"),
            ("C:evil.exe", b"x"),
            ("..\\evil.exe", b"x"),
            ("unexpected.dll", b"x"),
        ];
        for (index, (bad_name, data)) in cases.iter().enumerate() {
            let root = temp_root(&format!("bad{index}"));
            let zip = write_zip(
                &root,
                &build_zip(&[
                    ("rookieview.exe", b"main"),
                    ("rookieview-updater.exe", b"helper"),
                    (bad_name, data),
                ]),
            );
            let staged = root.join("staged");
            let err = extract_portable_update_zip(&zip, &staged).unwrap_err();
            assert!(
                matches!(
                    err,
                    ExtractError::UnsafeEntry(_) | ExtractError::UnexpectedEntry(_)
                ),
                "unexpected error for {bad_name}: {err:?}"
            );
            assert!(
                !staged.join("rookieview.exe").exists(),
                "validation must precede writes"
            );
            let _ = fs::remove_dir_all(&root);
        }

        // Symlink entry crafted with ZipWriter::add_symlink.
        let root = temp_root("symlink");
        let cursor = Cursor::new(Vec::new());
        let mut writer = ZipWriter::new(cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file("rookieview.exe", options).unwrap();
        writer.write_all(b"main").unwrap();
        writer
            .start_file("rookieview-updater.exe", options)
            .unwrap();
        writer.write_all(b"helper").unwrap();
        writer
            .add_symlink("LICENSE", "C:\\Windows\\win.ini", options)
            .unwrap();
        let zip_bytes = writer.finish().unwrap().into_inner();
        let zip = write_zip(&root, &zip_bytes);
        let err = extract_portable_update_zip(&zip, &root.join("staged")).unwrap_err();
        assert!(matches!(err, ExtractError::UnsafeEntry(_)), "got {err:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_missing_required_files() {
        let root = temp_root("missing");
        let zip = write_zip(&root, &build_zip(&[("rookieview.exe", b"main")]));
        let err = extract_portable_update_zip(&zip, &root.join("staged")).unwrap_err();
        assert_eq!(
            err,
            ExtractError::MissingRequiredFile("rookieview-updater.exe")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn extracts_raw_codec_host_and_libraw_dll_while_rejecting_nested_paths() {
        let root = temp_root("raw_bundle");
        let zip = write_zip(
            &root,
            &build_zip(&[
                ("rookieview.exe", b"new-main"),
                ("rookieview-updater.exe", b"new-helper"),
                ("rv-codec-host.exe", b"new-codec-host"),
                ("raw_r.dll", b"new-raw-dll"),
            ]),
        );
        let staged = root.join("install\\.update\\staged");
        let extracted = extract_portable_update_zip(&zip, &staged).expect("extract");
        assert_eq!(
            extracted,
            vec![
                "rookieview.exe".to_owned(),
                "rookieview-updater.exe".to_owned(),
                "rv-codec-host.exe".to_owned(),
                "raw_r.dll".to_owned(),
            ]
        );
        assert_eq!(
            fs::read(staged.join("rv-codec-host.exe")).unwrap(),
            b"new-codec-host"
        );
        assert_eq!(fs::read(staged.join("raw_r.dll")).unwrap(), b"new-raw-dll");

        for bad in ["sub/raw_r.dll", "sub\\rv-codec-host.exe", "other.dll"] {
            let bad_zip = write_zip(
                &root,
                &build_zip(&[
                    ("rookieview.exe", b"m"),
                    ("rookieview-updater.exe", b"h"),
                    (bad, b"x"),
                ]),
            );
            let err = extract_portable_update_zip(&bad_zip, &root.join("bad_staged")).unwrap_err();
            assert!(
                matches!(
                    err,
                    ExtractError::UnsafeEntry(_) | ExtractError::UnexpectedEntry(_)
                ),
                "unexpected error for {bad}: {err:?}"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }
}
