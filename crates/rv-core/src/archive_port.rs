// SPDX-License-Identifier: GPL-3.0-only
//! Archive adapter seams and unified open-target classification for `rv-core`.
//!
//! This module stays pure `std`: archive decoding implementations live in adapter crates.
//! `decode` and `extract` ports are intentionally object-safe and `Send + Sync` so sessions
//! and background workers can hold shared trait objects.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveFormat, ArchiveLimits, ArchivePassword,
};
use crate::{FormatKind, ImageError};

/// Best-effort classification of a path passed to an open command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenTargetKind {
    /// A directory that can be scanned by the directory document provider.
    Directory,
    /// A supported standalone image file.
    ImageFile(FormatKind),
    /// A recognized archive container (may be unsupported until Wave 3A mounts `rv-archive`).
    ArchiveFile(ArchiveFormat),
    /// Anything else (plain `.gz`, unknown extensions, or unsupported targets).
    Unsupported,
}

/// Classify an open target using the caller's directory probe result.
///
/// Ordering is deliberate: directories first, then archive containers (including `.tar.gz`
/// and `.tgz`, while plain `.gz` stays unsupported), then standalone image files.
pub fn classify_open_path(path: &Path, is_dir: bool) -> OpenTargetKind {
    if is_dir {
        return OpenTargetKind::Directory;
    }
    if let Some(format) = ArchiveFormat::from_path(path) {
        return OpenTargetKind::ArchiveFile(format);
    }
    if let Some(format) = FormatKind::from_path(path) {
        return OpenTargetKind::ImageFile(format);
    }
    OpenTargetKind::Unsupported
}

/// Listing of one archive container (or nested archive chain) under [`ArchiveLimits`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveListing {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub nested_chain: Vec<ArchiveEntryId>,
    pub entries: Vec<ArchiveEntryRef>,
    pub is_solid: bool,
    pub has_encrypted_header: bool,
    pub used_external_tool: bool,
}

/// Request to read one archive entry without materializing a host filesystem path.
///
/// `password_chain` is ordered outermost-to-innermost; each `ArchivePassword` has redacted
/// `Debug` formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveReadRequest {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub nested_chain: Vec<ArchiveEntryId>,
    pub entry_id: ArchiveEntryId,
    pub raw_name: Vec<u8>,
    pub password_chain: Vec<ArchivePassword>,
}

/// Object-safe archive container backend: list and decode entries with limits and cancellation.
pub trait ArchiveSessionBackend: Send + Sync {
    /// List entries in `archive_path` (or a nested archive indicated by `nested_chain`).
    fn list_archive(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError>;

    /// Read the raw bytes of one archive entry described by `req`.
    fn read_entry_bytes(
        &self,
        req: &ArchiveReadRequest,
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, ImageError>;
}

/// Convenience alias for archive backends injected into the app/UI layer.
pub trait ArchiveCatalog: ArchiveSessionBackend {}

impl<T: ArchiveSessionBackend + ?Sized> ArchiveCatalog for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_open_path_recognizes_all_archive_and_image_cases() {
        assert_eq!(
            classify_open_path(Path::new("folder"), true),
            OpenTargetKind::Directory
        );
        assert_eq!(
            classify_open_path(Path::new("photo.JPG"), false),
            OpenTargetKind::ImageFile(FormatKind::Jpeg)
        );
        for (name, expected) in [
            ("a.zip", ArchiveFormat::Zip),
            ("a.cbz", ArchiveFormat::Zip),
            ("a.7z", ArchiveFormat::SevenZ),
            ("a.cb7", ArchiveFormat::SevenZ),
            ("a.tar", ArchiveFormat::Tar),
            ("a.tar.gz", ArchiveFormat::TarGz),
            ("a.tgz", ArchiveFormat::TarGz),
            ("a.rar", ArchiveFormat::Rar),
            ("a.cbr", ArchiveFormat::Rar),
        ] {
            assert_eq!(
                classify_open_path(Path::new(name), false),
                OpenTargetKind::ArchiveFile(expected),
                "{name}"
            );
        }
        assert_eq!(
            classify_open_path(Path::new("plain.gz"), false),
            OpenTargetKind::Unsupported
        );
        assert_eq!(
            classify_open_path(Path::new("notes.txt"), false),
            OpenTargetKind::Unsupported
        );
    }

    #[test]
    fn archive_read_request_debug_redacts_password_bytes() {
        let req = ArchiveReadRequest {
            archive_path: PathBuf::from("secret.cbz"),
            format: ArchiveFormat::Zip,
            nested_chain: Vec::new(),
            entry_id: ArchiveEntryId(1),
            raw_name: b"001.jpg".to_vec(),
            password_chain: vec![ArchivePassword::new(b"top-secret".to_vec())],
        };
        let debug = format!("{req:?}");
        assert!(!debug.contains("top-secret"));
        assert!(debug.contains("ArchivePassword([REDACTED])"));
    }
}
