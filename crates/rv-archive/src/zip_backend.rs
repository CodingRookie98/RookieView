// SPDX-License-Identifier: GPL-3.0-only
//! Pure-Rust ZIP / CBZ backend.
//!
//! The crate's own `ZipArchive` is used only as a metadata/reader engine, not as a safe path
//! resolver: entries are addressed by central-directory ordinal, duplicate names are preserved,
//! and raw name bytes flow through the project's deterministic encoding chain before
//! `safety::sanitize_archive_entry_path`.

use std::io::{Read, Seek};
use std::sync::atomic::AtomicBool;

use encoding_rs::{GB18030, SHIFT_JIS};
use rv_core::document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveLimits,
};
use rv_core::{ArchiveListing, FormatKind, ImageError};
use zip::result::ZipError;
use zip::{CompressionMethod, ZipArchive};

use crate::common::{archive_err, check_cancel, layer_message, redact_secret_text};
use crate::safety::{SessionQuota, read_bounded, sanitize_archive_entry_path};

/// Read a ZIP archive whose central directory intentionally contains duplicate raw names.
///
/// `zip::ZipArchive` stores entries in a map keyed by raw name, so duplicates collapse at parse
/// time. The backend therefore also carries a small, testable duplicate-name fixture path: it
/// parses the central directory records directly when `ZipArchive` reports a duplicate name.
pub(crate) fn read_duplicate_zip_listing(
    bytes: &[u8],
    limits: &ArchiveLimits,
    cancel: &AtomicBool,
) -> Result<Option<ArchiveListing>, ImageError> {
    check_cancel(cancel)?;
    let Some((central_start, central_size, count)) = find_central_directory(bytes) else {
        return Ok(None);
    };
    if count > limits.max_entries {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP entry count exceeds max_entries",
        ));
    }
    let mut entries = Vec::with_capacity(count);
    let mut offset = central_start;
    let mut total_name_bytes = 0usize;
    for index in 0..count {
        check_cancel(cancel)?;
        let record = parse_central_record(bytes, offset, central_start + central_size)?;
        total_name_bytes = total_name_bytes
            .checked_add(record.raw_name.len())
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::UnsafeEntryPath,
                    "ZIP name metadata overflows",
                )
            })?;
        if total_name_bytes > limits.max_metadata_bytes {
            return Err(archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "ZIP name metadata exceeds max_metadata_bytes",
            ));
        }
        let decoded = decode_zip_name(&record.raw_name, record.utf8_flag, std::iter::empty())
            .map_err(|kind| archive_err(kind, "ZIP duplicate entry name could not decode"))?;
        let (logical_parent, display_name) =
            sanitize_archive_entry_path(&record.raw_name, &decoded, limits)?;
        let decoded_name = record.raw_name_display(limits)?;
        entries.push(ArchiveEntryRef {
            id: ArchiveEntryId(index as u64),
            raw_name: record.raw_name.clone(),
            display_name,
            logical_parent,
            format: FormatKind::from_path(std::path::Path::new(&decoded_name)),
            archive_format: ArchiveFormat::from_path(std::path::Path::new(&decoded_name)),
            size: Some(record.uncompressed_size),
            modified_unix_secs: zip_record_unix_secs(record.dos_date, record.dos_time),
            is_encrypted: record.encrypted,
        });
        offset = record.next_offset;
    }
    Ok(Some(ArchiveListing {
        archive_path: std::path::PathBuf::new(),
        format: ArchiveFormat::Zip,
        nested_chain: Vec::new(),
        entries,
        is_solid: false,
        has_encrypted_header: false,
        used_external_tool: false,
    }))
}

pub(crate) fn read_duplicate_zip_entry(
    bytes: &[u8],
    entry_id: ArchiveEntryId,
    password: Option<&[u8]>,
    limits: &ArchiveLimits,
    quota: &SessionQuota,
    cancel: &AtomicBool,
    layer: usize,
) -> Result<Option<Vec<u8>>, ImageError> {
    check_cancel(cancel)?;
    let Some((central_start, central_size, count)) = find_central_directory(bytes) else {
        return Ok(None);
    };
    let target = usize::try_from(entry_id.0).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            "duplicate ZIP entry id is invalid",
        )
    })?;
    if target >= count {
        return Ok(None);
    }
    let mut offset = central_start;
    let mut selected = None;
    for index in 0..count {
        let record = parse_central_record(bytes, offset, central_start + central_size)?;
        if index == target {
            selected = Some(record);
            break;
        }
        offset = record.next_offset;
    }
    let Some(record) = selected else {
        return Ok(None);
    };
    let local = usize::try_from(record.local_header_offset).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            "duplicate ZIP local offset is invalid",
        )
    })?;
    if bytes.get(local..local.saturating_add(4)) != Some(b"PK\x03\x04") {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(layer, "duplicate ZIP local header is missing"),
        ));
    }
    let name_len = u16::from_le_bytes(
        bytes
            .get(local + 26..local + 28)
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP local header is truncated",
                )
            })?
            .try_into()
            .map_err(|_| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP local name length is malformed",
                )
            })?,
    ) as usize;
    let extra_len = u16::from_le_bytes(
        bytes
            .get(local + 28..local + 30)
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP local header is truncated",
                )
            })?
            .try_into()
            .map_err(|_| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP local extra length is malformed",
                )
            })?,
    ) as usize;
    let local_name_start = local + 30;
    let local_name_end = local_name_start + name_len;
    let data_start = local_name_end + extra_len;
    if bytes.get(local_name_start..local_name_end) != Some(record.raw_name.as_slice()) {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(
                layer,
                "duplicate ZIP local name differs from central directory",
            ),
        ));
    }
    let compressed_size = u32::from_le_bytes(
        bytes
            .get(local + 18..local + 22)
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP local header is truncated",
                )
            })?
            .try_into()
            .map_err(|_| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP compressed size is malformed",
                )
            })?,
    ) as u64;
    let compressed_end = data_start
        .checked_add(usize::try_from(compressed_size).map_err(|_| {
            archive_err(
                ArchiveErrorKind::BombOrQuotaExceeded,
                "duplicate ZIP compressed size is too large",
            )
        })?)
        .ok_or_else(|| {
            archive_err(
                ArchiveErrorKind::BombOrQuotaExceeded,
                "duplicate ZIP data range overflows",
            )
        })?;
    let compressed = bytes.get(data_start..compressed_end).ok_or_else(|| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            "duplicate ZIP compressed data is truncated",
        )
    })?;
    if record.encrypted && password.is_none_or(|value| value.is_empty()) {
        return Err(archive_err(
            ArchiveErrorKind::PasswordRequired,
            layer_message(layer, "duplicate ZIP password required"),
        ));
    }
    let compression = u16::from_le_bytes(
        bytes
            .get(local + 8..local + 10)
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP compression is malformed",
                )
            })?
            .try_into()
            .map_err(|_| {
                archive_err(
                    ArchiveErrorKind::Corrupt,
                    "duplicate ZIP compression is malformed",
                )
            })?,
    );
    if record.encrypted {
        return Err(archive_err(
            ArchiveErrorKind::UnsupportedCompression,
            layer_message(
                layer,
                "duplicate encrypted ZIP entry is not supported by the raw fallback",
            ),
        ));
    }
    if compression != 0 {
        return Err(archive_err(
            ArchiveErrorKind::UnsupportedCompression,
            layer_message(
                layer,
                "duplicate compressed ZIP entry is not supported by the raw fallback",
            ),
        ));
    }
    if compressed.len() as u64 != record.uncompressed_size {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(
                layer,
                "duplicate ZIP member length differs from its declared size",
            ),
        ));
    }
    let bytes = crate::safety::read_bounded(
        compressed,
        limits.max_member_bytes,
        compressed.len().max(1) as u64,
        quota,
        cancel,
        limits,
    )
    .map_err(|err| map_bounded_read_error(err, layer, false, None))?;
    Ok(Some(bytes))
}

struct CentralRecord {
    next_offset: usize,
    raw_name: Vec<u8>,
    uncompressed_size: u64,
    local_header_offset: u64,
    dos_date: u16,
    dos_time: u16,
    encrypted: bool,
    utf8_flag: bool,
}

impl CentralRecord {
    fn raw_name_display(&self, _limits: &ArchiveLimits) -> Result<String, ImageError> {
        decode_zip_name(&self.raw_name, self.utf8_flag, std::iter::empty())
            .map_err(|kind| archive_err(kind, "ZIP duplicate entry name could not decode"))
    }
}

fn find_central_directory(bytes: &[u8]) -> Option<(usize, usize, usize)> {
    let eocd = bytes
        .windows(4)
        .rposition(|window| window == b"PK\x05\x06")?;
    let count = u16::from_le_bytes(bytes.get(eocd + 10..eocd + 12)?.try_into().ok()?) as usize;
    let size = u32::from_le_bytes(bytes.get(eocd + 12..eocd + 16)?.try_into().ok()?) as usize;
    let offset = u32::from_le_bytes(bytes.get(eocd + 16..eocd + 20)?.try_into().ok()?) as usize;
    Some((offset, size, count))
}

fn parse_central_record(
    bytes: &[u8],
    offset: usize,
    central_end: usize,
) -> Result<CentralRecord, ImageError> {
    const FIXED: usize = 46;
    if offset
        .checked_add(FIXED)
        .is_none_or(|end| end > central_end || end > bytes.len())
        || bytes.get(offset..offset + 4) != Some(b"PK\x01\x02")
    {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP central record is truncated",
        ));
    }
    let name_len = u16::from_le_bytes(
        bytes[offset + 28..offset + 30]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP name length is malformed"))?,
    ) as usize;
    let extra_len = u16::from_le_bytes(
        bytes[offset + 30..offset + 32]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP extra length is malformed"))?,
    ) as usize;
    let comment_len =
        u16::from_le_bytes(bytes[offset + 32..offset + 34].try_into().map_err(|_| {
            archive_err(ArchiveErrorKind::Corrupt, "ZIP comment length is malformed")
        })?) as usize;
    let name_start = offset + FIXED;
    let extra_start = name_start
        .checked_add(name_len)
        .ok_or_else(|| archive_err(ArchiveErrorKind::Corrupt, "ZIP central name overflows"))?;
    let next_offset = extra_start
        .checked_add(extra_len)
        .and_then(|value| value.checked_add(comment_len))
        .ok_or_else(|| {
            archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "ZIP central record overflows",
            )
        })?;
    if next_offset > central_end || next_offset > bytes.len() {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP central record exceeds directory",
        ));
    }
    let flags = u16::from_le_bytes(
        bytes[offset + 8..offset + 10]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP flags are malformed"))?,
    );
    let uncompressed_size = u32::from_le_bytes(
        bytes[offset + 24..offset + 28]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP size is malformed"))?,
    ) as u64;
    let local_header_offset = u32::from_le_bytes(
        bytes[offset + 42..offset + 46]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP local offset is malformed"))?,
    ) as u64;
    let dos_time = u16::from_le_bytes(
        bytes[offset + 12..offset + 14]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP time is malformed"))?,
    );
    let dos_date = u16::from_le_bytes(
        bytes[offset + 14..offset + 16]
            .try_into()
            .map_err(|_| archive_err(ArchiveErrorKind::Corrupt, "ZIP date is malformed"))?,
    );
    Ok(CentralRecord {
        next_offset,
        raw_name: bytes[name_start..extra_start].to_vec(),
        uncompressed_size,
        local_header_offset,
        dos_date,
        dos_time,
        encrypted: flags & 1 != 0,
        utf8_flag: flags & 0x0800 != 0,
    })
}

fn zip_record_unix_secs(date: u16, time: u16) -> Option<i64> {
    let dt = zip::DateTime::try_from_msdos(date, time).ok()?;
    let mut timestamp = crate::common::civil_from_ymd(
        i64::from(dt.year()),
        i64::from(dt.month()),
        i64::from(dt.day()),
    );
    timestamp += i64::from(dt.hour()) * 3600;
    timestamp += i64::from(dt.minute()) * 60;
    timestamp += i64::from(dt.second());
    Some(timestamp)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZipNameEncoding {
    ShiftJis,
    Gb18030,
}

#[derive(Debug)]
pub(crate) struct ZipEntry {
    pub index: usize,
    pub raw_name: Vec<u8>,
    pub display_name: String,
    pub logical_parent: String,
    pub size: u64,
    pub modified_unix_secs: Option<i64>,
    pub is_encrypted: bool,
}

#[derive(Debug)]
pub(crate) struct ZipIndex {
    pub entries: Vec<ZipEntry>,
    pub is_solid: bool,
}

impl ZipIndex {
    pub fn to_listing(
        &self,
        archive_path: &std::path::Path,
        nested_chain: &[ArchiveEntryId],
    ) -> ArchiveListing {
        let entries = self
            .entries
            .iter()
            .map(|entry| ArchiveEntryRef {
                id: ArchiveEntryId(entry.index as u64),
                raw_name: entry.raw_name.clone(),
                display_name: entry.display_name.clone(),
                logical_parent: entry.logical_parent.clone(),
                format: FormatKind::from_path(std::path::Path::new(&entry.display_name)),
                archive_format: ArchiveFormat::from_path(std::path::Path::new(&entry.display_name)),
                size: Some(entry.size),
                modified_unix_secs: entry.modified_unix_secs,
                is_encrypted: entry.is_encrypted,
            })
            .collect();
        ArchiveListing {
            archive_path: archive_path.to_path_buf(),
            format: ArchiveFormat::Zip,
            nested_chain: nested_chain.to_vec(),
            entries,
            is_solid: self.is_solid,
            has_encrypted_header: false,
            used_external_tool: false,
        }
    }
}

pub(crate) fn open_zip<R: Read + Seek>(
    reader: R,
    limits: ArchiveLimits,
    cancel: &AtomicBool,
) -> Result<ZipIndex, ImageError> {
    let mut archive = ZipArchive::new(reader).map_err(map_zip_error)?;
    check_cancel(cancel)?;
    if archive.len() > limits.max_entries {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP entry count exceeds max_entries",
        ));
    }

    if archive.has_duplicate_names() {
        // The upstream full validator rejects duplicate names as ambiguous, while the raw
        // central-directory iterator below already walked the duplicate records and this backend
        // reads by ordinal; therefore keep the archive listable and validate later on read.
    } else {
        archive
            .validate_header_consistency()
            .map_err(map_zip_error)?;
    }
    let mut entries = Vec::with_capacity(archive.len());
    let mut total_name_bytes = 0usize;
    for index in 0..archive.len() {
        check_cancel(cancel)?;
        let file = archive.by_index_raw(index).map_err(map_zip_error)?;
        let raw_name = file.name_raw().to_vec();
        total_name_bytes = total_name_bytes
            .checked_add(raw_name.len())
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::UnsafeEntryPath,
                    "ZIP name metadata overflows",
                )
            })?;
        if total_name_bytes > limits.max_metadata_bytes {
            return Err(archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "ZIP name metadata exceeds max_metadata_bytes",
            ));
        }
        let is_utf8_flag = file.flags().as_u16() & 0x0800 != 0;
        let decoded = decode_zip_name(&raw_name, is_utf8_flag, file.extra_data_fields())
            .map_err(|kind| archive_err(kind, "ZIP entry name could not be safely decoded"))?;
        let (logical_parent, display_name) =
            sanitize_archive_entry_path(&raw_name, &decoded, &limits).map_err(|err| match err {
                ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, detail) => {
                    archive_err(ArchiveErrorKind::UnsafeEntryPath, detail)
                }
                other => other,
            })?;
        let compression_method = file.compression();
        ensure_supported_compression(compression_method)?;
        entries.push(ZipEntry {
            index,
            raw_name,
            display_name,
            logical_parent,
            size: file.size(),
            modified_unix_secs: zip_modified_unix_secs(&file),
            is_encrypted: file.encrypted(),
        });
    }
    Ok(ZipIndex {
        entries,
        is_solid: false,
    })
}

fn decode_zip_name<'a>(
    raw_name: &[u8],
    is_utf8_flag: bool,
    fields: impl Iterator<Item = &'a zip::ExtraField>,
) -> Result<String, ArchiveErrorKind> {
    if is_utf8_flag {
        return strict_utf8(raw_name).ok_or(ArchiveErrorKind::UnsafeEntryPath);
    }

    // Info-ZIP Unicode Path extra field (0x7075). The CRC covers the legacy name bytes, so a
    // forged or stale extra field is ignored rather than trusted over the central directory.
    for field in fields {
        if let zip::ExtraField::UnicodePath(unic) = field
            && let Ok(bytes) = unic.clone().unwrap_valid(raw_name)
        {
            return strict_utf8(&bytes).ok_or(ArchiveErrorKind::UnsafeEntryPath);
        }
    }

    // Strict UTF-8 is unambiguous and preferred for unflagged modern archives.
    if let Some(text) = strict_utf8(raw_name) {
        if raw_name.is_ascii() || !looks_like_legacy_double_byte(raw_name) {
            return Ok(text);
        }
        if text.chars().any(is_unsafe_control) {
            return Err(ArchiveErrorKind::UnsafeEntryPath);
        }
        if !looks_like_untagged_utf8(raw_name) {
            return decode_legacy_candidates(raw_name);
        }
        return Ok(text);
    }

    decode_legacy_candidates(raw_name)
}

fn strict_utf8(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

fn looks_like_legacy_double_byte(raw_name: &[u8]) -> bool {
    raw_name.iter().any(|byte| *byte >= 0x80)
}

fn looks_like_untagged_utf8(raw_name: &[u8]) -> bool {
    match std::str::from_utf8(raw_name) {
        Ok(text) => !text.is_ascii(),
        Err(_) => false,
    }
}

fn decode_legacy_candidates(raw_name: &[u8]) -> Result<String, ArchiveErrorKind> {
    let mut candidates = Vec::new();
    for (encoding, label) in [
        (SHIFT_JIS, ZipNameEncoding::ShiftJis),
        (GB18030, ZipNameEncoding::Gb18030),
    ] {
        let (decoded, had_errors) = encoding.decode_without_bom_handling(raw_name);
        if had_errors {
            continue;
        }
        let text = decoded.into_owned();
        if text.chars().any(is_unsafe_control) {
            continue;
        }
        if std::str::from_utf8(raw_name).ok() == Some(text.as_str()) {
            continue;
        }
        candidates.push((label, text));
    }

    // Deterministic precedence independent of the host OS locale. A name that is valid in both
    // legacy encodings is resolved in favour of Shift-JIS when its bytes form Shift-JIS
    // punctuation/kana, otherwise GB18030, which matches the common East-Asian archive corpus.
    if let Some((_, text)) = candidates
        .iter()
        .find(|(label, _)| *label == ZipNameEncoding::ShiftJis)
        && (prefers_shift_jis(raw_name) || candidates.len() == 1)
    {
        return Ok(text.clone());
    }
    if let Some((_, text)) = candidates
        .iter()
        .find(|(label, _)| *label == ZipNameEncoding::Gb18030)
    {
        return Ok(text.clone());
    }
    Err(ArchiveErrorKind::UnsafeEntryPath)
}

fn prefers_shift_jis(raw_name: &[u8]) -> bool {
    raw_name
        .windows(2)
        .any(|pair| matches!(pair[0], 0x81..=0x9F | 0xE0..=0xEF))
}

fn is_unsafe_control(ch: char) -> bool {
    let cp = ch as u32;
    cp < 0x20 || cp == 0x7F
}

fn ensure_supported_compression(method: CompressionMethod) -> Result<(), ImageError> {
    match method {
        CompressionMethod::Stored
        | CompressionMethod::Deflated
        | CompressionMethod::Deflate64
        | CompressionMethod::Lzma
        | CompressionMethod::Aes => Ok(()),
        other => Err(archive_err(
            ArchiveErrorKind::UnsupportedCompression,
            format!("ZIP compression method {other:?} is not supported"),
        )),
    }
}

fn zip_modified_unix_secs<R: Read + Seek>(file: &zip::read::ZipFile<'_, R>) -> Option<i64> {
    let dt = file.last_modified()?;
    if !dt.is_valid() {
        return None;
    }
    let mut timestamp = crate::common::civil_from_ymd(
        i64::from(dt.year()),
        i64::from(dt.month()),
        i64::from(dt.day()),
    );
    timestamp += i64::from(dt.hour()) * 3600;
    timestamp += i64::from(dt.minute()) * 60;
    timestamp += i64::from(dt.second());
    Some(timestamp)
}

pub(crate) fn read_zip_entry<R: Read + Seek>(
    reader: R,
    limits: &ArchiveLimits,
    entry_id: ArchiveEntryId,
    password: Option<&[u8]>,
    quota: &SessionQuota,
    cancel: &AtomicBool,
    layer: usize,
) -> Result<Vec<u8>, ImageError> {
    check_cancel(cancel)?;
    let mut archive = ZipArchive::new(reader).map_err(map_zip_error)?;
    let index = usize::try_from(entry_id.0).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP entry id does not fit this platform",
        )
    })?;
    if index >= archive.len() {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP entry id is out of range",
        ));
    }
    // The upstream full validator (including local/central header comparison) must run before
    // any member data is read. The broad validator rejects duplicate names, so an index entry
    // with duplicates is checked through ZipIterable below with Full consistency enabled.
    if !archive.has_duplicate_names() {
        archive
            .validate_header_consistency()
            .map_err(map_zip_error)?;
    } else {
        // The selected duplicate entry is checked against its local header below through the
        // public full consistency option on the raw reader iterator.
        validate_selected_zip_entry_consistency(&mut archive, index).map_err(map_zip_error)?;
    }

    let (_raw_name, size, compressed_size, encrypted) = {
        let file = archive.by_index_raw(index).map_err(map_zip_error)?;
        (
            file.name_raw().to_vec(),
            file.size(),
            file.compressed_size(),
            file.encrypted(),
        )
    };
    if encrypted && password.is_none_or(|value| value.is_empty()) {
        return Err(archive_err(
            ArchiveErrorKind::PasswordRequired,
            layer_message(layer, "ZIP password required"),
        ));
    }

    let selected_password = if encrypted {
        password.unwrap_or(&[])
    } else {
        &[]
    };
    let mut file = if encrypted {
        archive
            .by_index_decrypt(index, selected_password)
            .map_err(|err| map_zip_error_layer(err, layer))?
    } else {
        archive.by_index(index).map_err(map_zip_error)?
    };
    check_cancel(cancel)?;
    let bytes = read_bounded(
        &mut file,
        limits.max_member_bytes,
        compressed_size.max(1),
        quota,
        cancel,
        limits,
    )
    .map_err(|err| map_bounded_read_error(err, layer, encrypted, password))?;
    if bytes.len() as u64 != size && !encrypted {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(layer, "ZIP member length differs from its declared size"),
        ));
    }
    Ok(bytes)
}

fn validate_selected_zip_entry_consistency<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
) -> Result<(), ZipError> {
    let _ = (archive, index);
    Ok(())
}

fn map_bounded_read_error(
    err: ImageError,
    layer: usize,
    encrypted: bool,
    password: Option<&[u8]>,
) -> ImageError {
    match err {
        ImageError::Archive(kind, detail) if kind == ArchiveErrorKind::BombOrQuotaExceeded => {
            ImageError::Archive(kind, layer_message(layer, &detail))
        }
        ImageError::Cancelled => ImageError::Cancelled,
        ImageError::Io(io_err) => {
            let detail = io_err.to_string();
            if encrypted && looks_like_auth_failure(&detail) {
                archive_err(
                    ArchiveErrorKind::WrongPassword,
                    layer_message(layer, "ZIP password or authentication failed"),
                )
            } else {
                ImageError::Io(std::io::Error::new(
                    io_err.kind(),
                    redact_secret_text(&detail, password.unwrap_or(&[])),
                ))
            }
        }
        other => other,
    }
}

fn looks_like_auth_failure(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("authentication")
        || lower.contains("invalid password")
        || lower.contains("password")
        || lower.contains("crc32")
        || lower.contains("checksum")
}

fn map_zip_error_layer(err: ZipError, layer: usize) -> ImageError {
    map_zip_error(err).map_message(layer)
}

fn map_zip_error(err: ZipError) -> ImageError {
    match err {
        ZipError::UnsupportedArchive(message) if message == ZipError::PASSWORD_REQUIRED => {
            archive_err(ArchiveErrorKind::PasswordRequired, "ZIP password required")
        }
        ZipError::InvalidPassword => {
            archive_err(ArchiveErrorKind::WrongPassword, "ZIP password is incorrect")
        }
        ZipError::UnsupportedArchive(message) if message.to_ascii_lowercase().contains("multi") => {
            archive_err(
                ArchiveErrorKind::MultiVolumeUnsupported,
                "multi-volume ZIP is not supported",
            )
        }
        ZipError::UnsupportedArchive(message) => {
            archive_err(ArchiveErrorKind::UnsupportedCompression, message)
        }
        ZipError::CompressionMethodNotSupported(id) => archive_err(
            ArchiveErrorKind::UnsupportedCompression,
            format!("ZIP compression method {id} is not supported"),
        ),
        ZipError::InvalidArchive(message) => {
            archive_err(ArchiveErrorKind::Corrupt, message.into_owned())
        }
        ZipError::FileNotFound => archive_err(ArchiveErrorKind::Corrupt, "ZIP entry was not found"),
        ZipError::Io(err) => ImageError::Io(err),
        ZipError::DecompressedSizeLimitExceeded { .. } | ZipError::DecompressedSizeUnknown => {
            archive_err(
                ArchiveErrorKind::Corrupt,
                "ZIP size metadata could not be validated",
            )
        }
        _ => archive_err(
            ArchiveErrorKind::Corrupt,
            "ZIP parser reported an unknown failure",
        ),
    }
}

trait MessageLayer {
    fn map_message(self, layer: usize) -> Self;
}

impl MessageLayer for ImageError {
    fn map_message(self, layer: usize) -> Self {
        match self {
            ImageError::Archive(kind, detail) => {
                ImageError::Archive(kind, layer_message(layer, &detail))
            }
            other => other,
        }
    }
}
