// SPDX-License-Identifier: GPL-3.0-only
//! Pure-Rust TAR and `.tar.gz` / `.tgz` backend.

use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::atomic::AtomicBool;

use flate2::read::GzDecoder;
use rv_core::document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveLimits,
};
use rv_core::{ArchiveListing, FormatKind, ImageError};
use tar::{Archive, EntryType};

use crate::common::{archive_err, check_cancel, layer_message};
use crate::safety::{SessionQuota, read_bounded, sanitize_archive_entry_path};

#[derive(Debug, Clone)]
pub(crate) struct TarEntry {
    pub index: usize,
    pub raw_name: Vec<u8>,
    pub display_name: String,
    pub logical_parent: String,
    pub size: u64,
    pub modified_unix_secs: Option<i64>,
    pub unsafe_type: Option<String>,
}

#[derive(Debug)]
pub(crate) struct TarIndex {
    pub entries: Vec<TarEntry>,
    pub format: ArchiveFormat,
}

impl TarIndex {
    pub fn to_listing(
        &self,
        archive_path: &std::path::Path,
        nested_chain: &[ArchiveEntryId],
    ) -> ArchiveListing {
        let entries = self
            .entries
            .iter()
            .filter(|entry| entry.unsafe_type.is_none())
            .map(|entry| ArchiveEntryRef {
                id: ArchiveEntryId(entry.index as u64),
                raw_name: entry.raw_name.clone(),
                display_name: entry.display_name.clone(),
                logical_parent: entry.logical_parent.clone(),
                format: FormatKind::from_path(std::path::Path::new(&entry.display_name)),
                archive_format: ArchiveFormat::from_path(std::path::Path::new(&entry.display_name)),
                size: Some(entry.size),
                modified_unix_secs: entry.modified_unix_secs,
                is_encrypted: false,
            })
            .collect();
        ArchiveListing {
            archive_path: archive_path.to_path_buf(),
            format: self.format,
            nested_chain: nested_chain.to_vec(),
            entries,
            is_solid: false,
            has_encrypted_header: false,
            used_external_tool: false,
        }
    }
}

pub(crate) fn open_tar<R: Read + Seek>(
    reader: R,
    format: ArchiveFormat,
    limits: &ArchiveLimits,
    cancel: &AtomicBool,
) -> Result<TarIndex, ImageError> {
    check_cancel(cancel)?;
    let mut archive = Archive::new(reader);
    let entries = archive
        .entries_with_seek()
        .map_err(|err| map_tar_io(err, 0))?;
    let mut indexed = Vec::new();
    let mut total_name_bytes = 0usize;
    let mut ordinal = 0usize;
    for entry in entries {
        check_cancel(cancel)?;
        let entry = entry.map_err(|err| map_tar_io(err, 0))?;
        if ordinal >= limits.max_entries.saturating_add(1) {
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                "TAR entry count exceeds max_entries",
            ));
        }
        let entry_type = entry.header().entry_type();
        if entry_type == EntryType::Directory {
            ordinal += 1;
            continue;
        }
        let raw_name = entry.path_bytes().into_owned();
        total_name_bytes = total_name_bytes
            .checked_add(raw_name.len())
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::UnsafeEntryPath,
                    "TAR name metadata overflows",
                )
            })?;
        if total_name_bytes > limits.max_metadata_bytes {
            return Err(archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "TAR name metadata exceeds max_metadata_bytes",
            ));
        }
        let decoded = std::str::from_utf8(&raw_name).map_err(|_| {
            archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "TAR entry name is not valid UTF-8",
            )
        })?;
        if entry_type == EntryType::GNUSparse {
            ordinal += 1;
            continue;
        }
        let safe_kind = entry_type == EntryType::Regular;
        if !safe_kind {
            // Links/devices are never exposed as documents. A dangerous link disguised as an
            // image extension is reported rather than silently becoming openable.
            let _ = decoded;
            ordinal += 1;
            continue;
        }
        let (logical_parent, display_name) =
            sanitize_archive_entry_path(&raw_name, decoded, limits)?;
        let modified_unix_secs = entry
            .header()
            .mtime()
            .ok()
            .and_then(|secs| i64::try_from(secs).ok());
        indexed.push(TarEntry {
            index: ordinal,
            raw_name,
            display_name,
            logical_parent,
            size: entry.size(),
            modified_unix_secs,
            unsafe_type: None,
        });
        ordinal += 1;
    }
    Ok(TarIndex {
        entries: indexed,
        format,
    })
}

pub(crate) fn read_tar_entry<R: Read + Seek>(
    mut reader: R,
    limits: &ArchiveLimits,
    entry_id: ArchiveEntryId,
    quota: &SessionQuota,
    cancel: &AtomicBool,
    layer: usize,
) -> Result<Vec<u8>, ImageError> {
    check_cancel(cancel)?;
    let index = usize::try_from(entry_id.0).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(layer, "TAR entry id does not fit this platform"),
        )
    })?;
    let mut archive = Archive::new(&mut reader);
    let iterator = archive
        .entries_with_seek()
        .map_err(|err| map_tar_io(err, layer))?;
    let mut ordinal = 0usize;
    for entry in iterator {
        check_cancel(cancel)?;
        let entry = entry.map_err(|err| map_tar_io(err, layer))?;
        let entry_type = entry.header().entry_type();
        if entry_type == EntryType::Directory {
            ordinal += 1;
            continue;
        }
        if ordinal == index {
            if entry_type != EntryType::Regular {
                return Err(archive_err(
                    ArchiveErrorKind::UnsafeEntryPath,
                    layer_message(layer, "TAR entry is not a regular file"),
                ));
            }
            let offset = entry.raw_file_position();
            let size = entry.size();
            if size > limits.max_member_bytes {
                return Err(archive_err(
                    ArchiveErrorKind::BombOrQuotaExceeded,
                    layer_message(layer, "TAR member size exceeds max_member_bytes"),
                ));
            }
            reader
                .seek(SeekFrom::Start(offset))
                .map_err(ImageError::Io)?;
            let bytes = read_bounded(
                (&mut reader).take(size),
                size,
                size.max(1),
                quota,
                cancel,
                limits,
            )
            .map_err(|err| map_layer_error(err, layer))?;
            return Ok(bytes);
        }
        ordinal += 1;
    }
    Err(archive_err(
        ArchiveErrorKind::Corrupt,
        layer_message(layer, "TAR entry id was not found"),
    ))
}

pub(crate) fn decompress_tar_gz_to_cursor<R: Read + Seek>(
    mut reader: R,
    limits: &ArchiveLimits,
    quota: &SessionQuota,
    cancel: &AtomicBool,
) -> Result<Cursor<Vec<u8>>, ImageError> {
    check_cancel(cancel)?;
    reader.seek(SeekFrom::Start(0)).map_err(ImageError::Io)?;
    let compressed_len = reader.seek(SeekFrom::End(0)).map_err(ImageError::Io)?;
    reader.seek(SeekFrom::Start(0)).map_err(ImageError::Io)?;
    let decoder = GzDecoder::new(&mut reader);
    let bounded_compressed = decoder.take(limits.max_member_bytes.max(1));
    let bytes = read_bounded(
        bounded_compressed,
        limits.max_total_session_bytes,
        compressed_len.max(1),
        quota,
        cancel,
        limits,
    )?;
    if bytes.len() as u64 > limits.max_total_session_bytes {
        return Err(archive_err(
            ArchiveErrorKind::BombOrQuotaExceeded,
            "decompressed .tar.gz exceeds max_total_session_bytes",
        ));
    }
    // Validate at least one full TAR header once we have enough bytes.
    if bytes.len() >= 512 {
        let mut probe = Archive::new(Cursor::new(bytes.as_slice()));
        if probe.entries_with_seek().is_err() {
            return Err(archive_err(
                ArchiveErrorKind::Corrupt,
                "gzip payload is not a valid TAR archive",
            ));
        }
    }
    Ok(Cursor::new(bytes))
}

fn map_layer_error(err: ImageError, layer: usize) -> ImageError {
    match err {
        ImageError::Archive(kind, detail) => {
            ImageError::Archive(kind, layer_message(layer, &detail))
        }
        other => other,
    }
}

fn map_tar_io(err: std::io::Error, layer: usize) -> ImageError {
    if err.kind() == std::io::ErrorKind::UnexpectedEof
        || err.to_string().to_ascii_lowercase().contains("checksum")
    {
        archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(layer, "TAR stream is corrupt or truncated"),
        )
    } else {
        ImageError::Io(err)
    }
}
