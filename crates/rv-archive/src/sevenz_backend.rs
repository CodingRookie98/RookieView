// SPDX-License-Identifier: GPL-3.0-only
//! Pure-Rust 7Z / CB7 backend with bounded metadata parsing and solid-block serialization.

use std::io::{Read, Seek};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rv_core::document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveLimits,
};
use rv_core::{ArchiveListing, FormatKind, ImageError};
use sevenz_rust2::{Archive, ArchiveEntry, Block, EncoderMethod, Error as SevenZError, Password};

use crate::common::{archive_err, check_cancel, layer_message, redact_secret_text};
use crate::safety::{SessionQuota, read_bounded, sanitize_archive_entry_path};

use crate::solid_cache::{SolidBlockCache, solid_block_cache, solid_cache_key};

pub use crate::solid_cache::{reset_solid_block_cache, solid_block_scan_count_for};

#[derive(Debug)]
pub(crate) struct SevenZEntry {
    pub index: usize,
    pub raw_name: Vec<u8>,
    pub display_name: String,
    pub logical_parent: String,
    pub size: u64,
    pub modified_unix_secs: Option<i64>,
    pub is_encrypted: bool,
}

#[derive(Debug)]
pub(crate) struct SevenZIndex {
    pub entries: Vec<SevenZEntry>,
    pub is_solid: bool,
    pub has_encrypted_header: bool,
}

impl SevenZIndex {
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
            format: ArchiveFormat::SevenZ,
            nested_chain: nested_chain.to_vec(),
            entries,
            is_solid: self.is_solid,
            has_encrypted_header: self.has_encrypted_header,
            used_external_tool: false,
        }
    }
}

pub(crate) fn open_sevenz<R: Read + Seek>(
    mut reader: R,
    limits: &ArchiveLimits,
    password: Option<&[u8]>,
    cancel: &AtomicBool,
    layer: usize,
) -> Result<SevenZIndex, ImageError> {
    check_cancel(cancel)?;
    let detected_encrypted_header = detect_encoded_header(&mut reader)?;
    let pw = sevenz_password(password);
    let archive =
        match Archive::read_with_memory_limit(&mut reader, &pw, header_memory_limit_kib(limits)) {
            Ok(archive) => archive,
            Err(err) => {
                // 7z encrypted headers can surface a compressed-header checksum failure through
                // either MaybeBadPassword or an inner IO wrapper. Keep the layer classification
                // stable while retaining a redacted message.
                if detected_encrypted_header
                    && password.is_some_and(|value| !value.is_empty())
                    && matches!(
                        err,
                        SevenZError::ChecksumVerificationFailed
                            | SevenZError::NextHeaderCrcMismatch
                            | SevenZError::Io(_, _)
                            | SevenZError::Other(_)
                    )
                {
                    return Err(archive_err(
                        ArchiveErrorKind::WrongPassword,
                        layer_message(
                            layer,
                            "7z encrypted header password check or authentication failed",
                        ),
                    ));
                }
                return Err(map_sevenz_error(
                    err,
                    layer,
                    detected_encrypted_header,
                    password,
                ));
            }
        };
    check_cancel(cancel)?;
    if archive.files.len() > limits.max_entries {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "7z entry count exceeds max_entries",
        ));
    }
    let mut entries = Vec::with_capacity(archive.files.len());
    let mut total_name_bytes = 0usize;
    for (index, file) in archive.files.iter().enumerate() {
        check_cancel(cancel)?;
        let raw_name = file.name.as_bytes().to_vec();
        total_name_bytes = total_name_bytes
            .checked_add(raw_name.len())
            .ok_or_else(|| {
                archive_err(
                    ArchiveErrorKind::UnsafeEntryPath,
                    "7z name metadata overflows",
                )
            })?;
        if total_name_bytes > limits.max_metadata_bytes {
            return Err(archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "7z name metadata exceeds max_metadata_bytes",
            ));
        }
        let (logical_parent, display_name) =
            sanitize_archive_entry_path(&raw_name, &file.name, limits)?;
        entries.push(SevenZEntry {
            index,
            raw_name,
            display_name,
            logical_parent,
            size: file.size(),
            modified_unix_secs: sevenz_modified_unix_secs(file),
            is_encrypted: archive.is_file_encrypted(index),
        });
    }
    for block in &archive.blocks {
        validate_sevenz_block(block, layer)?;
    }
    Ok(SevenZIndex {
        entries,
        is_solid: archive.is_solid,
        has_encrypted_header: detected_encrypted_header,
    })
}

fn detect_encoded_header<R: Read + Seek>(reader: &mut R) -> Result<bool, ImageError> {
    // 7z signature(6), version(2), start-header-crc(4), then next-header-offset(8). The first
    // byte at 32 + next_header_offset is K_ENCODED_HEADER (0x17) for encrypted headers.
    // Restore the caller's position on every exit so probing is observationally pure.
    let caller_position = reader.stream_position().map_err(ImageError::Io)?;
    let result = detect_encoded_header_at(reader);
    // The restore seek is issued even when the probe failed, so the stream is always rewound
    // to the caller's position unless the reader itself is unusable.
    let restore = reader.seek(std::io::SeekFrom::Start(caller_position));
    let detected = result?;
    restore.map_err(ImageError::Io)?;
    Ok(detected)
}

fn detect_encoded_header_at<R: Read + Seek>(reader: &mut R) -> Result<bool, ImageError> {
    reader
        .seek(std::io::SeekFrom::Start(12))
        .map_err(ImageError::Io)?;
    let mut offset_bytes = [0u8; 8];
    reader.read_exact(&mut offset_bytes).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(0, "7z start header is truncated"),
        )
    })?;
    let next_header_offset = u64::from_le_bytes(offset_bytes);
    let probe = next_header_offset
        .checked_add(32)
        .ok_or_else(|| archive_err(ArchiveErrorKind::Corrupt, "7z next-header offset overflows"))?;
    // Ext4 rejects seeks past EOF with EINVAL, while Windows tolerates them and lets the
    // following read fail. Check the stream length first so both platforms return the same
    // `Corrupt("7z header marker is truncated")` classification.
    let stream_len = reader
        .seek(std::io::SeekFrom::End(0))
        .map_err(ImageError::Io)?;
    if probe >= stream_len {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(0, "7z header marker is truncated"),
        ));
    }
    reader
        .seek(std::io::SeekFrom::Start(probe))
        .map_err(ImageError::Io)?;
    let mut marker = [0u8; 1];
    reader.read_exact(&mut marker).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(0, "7z header marker is truncated"),
        )
    })?;
    // K_ENCODED_HEADER = 0x17 at the beginning of next-header data.
    Ok(marker[0] == 0x17)
}

fn sevenz_password(password: Option<&[u8]>) -> Password {
    match password {
        Some(bytes) if !bytes.is_empty() => {
            // The 7z encoder in the dependency stores UTF-8 strings as UTF-16LE. Raw input is
            // defined by this backend as UTF-8 password bytes; fall back to raw bytes for a
            // non-UTF-8 caller so secret bytes are never discarded.
            match std::str::from_utf8(bytes) {
                Ok(text) => Password::new(text),
                Err(_) => Password::from_raw(bytes),
            }
        }
        _ => Password::empty(),
    }
}

fn header_memory_limit_kib(limits: &ArchiveLimits) -> usize {
    let metadata = limits.max_metadata_bytes.max(1);
    let kib = metadata.div_ceil(1024);
    let cap = 256 * 1024;
    kib.min(cap).max(1)
}

fn validate_sevenz_block(block: &Block, layer: usize) -> Result<(), ImageError> {
    for coder in &block.coders {
        let id = coder.encoder_method_id();
        if is_supported_sevenz_method(id) {
            continue;
        }
        return Err(archive_err(
            ArchiveErrorKind::UnsupportedCompression,
            layer_message(
                layer,
                &format!("7z compression method {id:?} is not supported"),
            ),
        ));
    }
    Ok(())
}

fn is_supported_sevenz_method(id: &[u8]) -> bool {
    matches!(
        id,
        EncoderMethod::ID_COPY
            | EncoderMethod::ID_LZMA
            | EncoderMethod::ID_LZMA2
            | EncoderMethod::ID_DEFLATE
            | EncoderMethod::ID_BCJ_X86
            | EncoderMethod::ID_BCJ_PPC
            | EncoderMethod::ID_BCJ_IA64
            | EncoderMethod::ID_BCJ_ARM
            | EncoderMethod::ID_BCJ_ARM64
            | EncoderMethod::ID_BCJ_ARM_THUMB
            | EncoderMethod::ID_BCJ_SPARC
            | EncoderMethod::ID_BCJ_RISCV
            | EncoderMethod::ID_DELTA
            | EncoderMethod::ID_AES256_SHA256
    )
}

fn sevenz_modified_unix_secs(entry: &ArchiveEntry) -> Option<i64> {
    if !entry.has_last_modified_date {
        return None;
    }
    let raw = u64::from(entry.last_modified_date);
    if raw == 0 {
        return None;
    }
    let unix_epoch = u64::from(sevenz_rust2::NtTime::UNIX_EPOCH);
    if raw >= unix_epoch {
        i64::try_from((raw - unix_epoch) / 10_000_000).ok()
    } else {
        let delta = (unix_epoch - raw) / 10_000_000;
        i64::try_from(delta)
            .ok()
            .and_then(|value| value.checked_neg())
    }
}

pub(crate) struct SevenZReadEnv<'a> {
    pub limits: &'a ArchiveLimits,
    pub entry_id: ArchiveEntryId,
    pub password: Option<&'a [u8]>,
    pub quota: &'a SessionQuota,
    pub cancel: &'a AtomicBool,
    pub layer: usize,
}

/// Identity of the container when reading a member, enabling bounded solid-block caching.
#[derive(Clone, Copy)]
pub(crate) struct SolidCacheIdentity<'a> {
    pub archive_path: &'a Path,
    pub nested_chain: &'a [ArchiveEntryId],
}

/// Read one entry with optional solid-block caching keyed by archive identity.
///
/// `identity` identifies the container so two different archives (or the same archive at
/// different nesting levels) never share a cached block.
pub(crate) fn read_sevenz_entry_cached<R: Read + Seek>(
    reader: R,
    env: SevenZReadEnv<'_>,
    identity: SolidCacheIdentity<'_>,
) -> Result<Vec<u8>, ImageError> {
    if env.limits.max_solid_cache_bytes == 0 {
        return read_sevenz_entry_inner(reader, env, None);
    }
    let cache = solid_block_cache();
    read_sevenz_entry_inner(
        reader,
        env,
        Some((identity.archive_path, identity.nested_chain, cache)),
    )
}

type SolidCacheContext<'a> = Option<(&'a Path, &'a [ArchiveEntryId], &'static SolidBlockCache)>;

fn read_sevenz_entry_inner<R: Read + Seek>(
    mut reader: R,
    env: SevenZReadEnv<'_>,
    cache_context: SolidCacheContext<'_>,
) -> Result<Vec<u8>, ImageError> {
    let SevenZReadEnv {
        limits,
        entry_id,
        password,
        quota,
        cancel,
        layer,
    } = env;
    check_cancel(cancel)?;
    let encrypted_header = detect_encoded_header(&mut reader)?;
    let pw = sevenz_password(password);
    let archive =
        match Archive::read_with_memory_limit(&mut reader, &pw, header_memory_limit_kib(limits)) {
            Ok(archive) => archive,
            Err(err) => {
                if encrypted_header
                    && password.is_some_and(|value| !value.is_empty())
                    && matches!(
                        err,
                        SevenZError::ChecksumVerificationFailed
                            | SevenZError::NextHeaderCrcMismatch
                            | SevenZError::Io(_, _)
                            | SevenZError::Other(_)
                    )
                {
                    return Err(archive_err(
                        ArchiveErrorKind::WrongPassword,
                        layer_message(
                            layer,
                            "7z encrypted header password check or authentication failed",
                        ),
                    ));
                }
                return Err(map_sevenz_error(err, layer, encrypted_header, password));
            }
        };
    check_cancel(cancel)?;
    let index = usize::try_from(entry_id.0).map_err(|_| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            "7z entry id does not fit this platform",
        )
    })?;
    if index >= archive.files.len() {
        return Err(archive_err(
            ArchiveErrorKind::Corrupt,
            "7z entry id is out of range",
        ));
    }
    for block in &archive.blocks {
        validate_sevenz_block(block, layer)?;
    }
    if archive.is_file_encrypted(index) && password.is_none_or(|p| p.is_empty()) {
        return Err(archive_err(
            ArchiveErrorKind::PasswordRequired,
            layer_message(layer, "7z member password required"),
        ));
    }
    let mut block_index = None;
    let mut block_start = 0usize;
    for (candidate, &first) in archive.stream_map.block_first_file_index.iter().enumerate() {
        if !archive
            .stream_map
            .file_block_index
            .get(index)
            .is_some_and(|mapped| *mapped == Some(candidate))
        {
            continue;
        }
        block_index = Some(candidate);
        block_start = first;
        break;
    }
    let Some(block_index) = block_index else {
        return Ok(Vec::new());
    };
    let start = block_start;
    let end = archive
        .stream_map
        .block_first_file_index
        .get(block_index.saturating_add(1))
        .copied()
        .unwrap_or(archive.files.len());
    if start <= index && index < end {
        let request = SevenZBlockRequest {
            block_index,
            target_index: index,
            start,
            end,
            limits,
            password,
            quota,
            cancel,
            layer,
        };
        // Cache lookup is only valid when the caller supplied an archive identity; when it is
        // absent (legacy callers) we decode directly without caching.
        return read_sevenz_block_entry(reader, archive, request, cache_context);
    }
    Err(archive_err(
        ArchiveErrorKind::Corrupt,
        layer_message(layer, "7z entry is not mapped to its block"),
    ))
}

struct SevenZBlockRequest<'a> {
    block_index: usize,
    target_index: usize,
    start: usize,
    end: usize,
    limits: &'a ArchiveLimits,
    password: Option<&'a [u8]>,
    quota: &'a SessionQuota,
    cancel: &'a AtomicBool,
    layer: usize,
}

fn read_sevenz_block_entry<R: Read + Seek>(
    mut reader: R,
    archive: Archive,
    request: SevenZBlockRequest<'_>,
    cache_context: SolidCacheContext<'_>,
) -> Result<Vec<u8>, ImageError> {
    let SevenZBlockRequest {
        block_index: _block_index,
        target_index,
        start,
        end,
        limits,
        password,
        quota,
        cancel,
        layer,
    } = request;
    // Cache hit: serve the already-decoded member from the bounded solid-block cache without
    // re-running the block decoder.
    let cache_key = cache_context.map(|(archive_path, nested_chain, _)| {
        solid_cache_key(archive_path, nested_chain, _block_index, password, limits)
    });
    if let (Some(key), Some((_, _, cache))) = (&cache_key, cache_context)
        && let Some(block) = cache.get(key)
        && let Some((_, bytes)) = block.iter().find(|(index, _)| *index == target_index)
    {
        return Ok(bytes.clone());
    }
    let pw = sevenz_password(password);
    let target_name = archive_name_for_index(&archive, target_index);
    let block_first = archive
        .stream_map
        .block_first_file_index
        .get(_block_index)
        .copied()
        .unwrap_or(start);
    let block_end = archive
        .stream_map
        .block_first_file_index
        .get(_block_index.saturating_add(1))
        .copied()
        .unwrap_or(end);
    let reader_length = (block_end.saturating_sub(block_first)).max(1);
    let block_decoder =
        sevenz_rust2::BlockDecoder::new(1, _block_index, &archive, &pw, &mut reader);
    let mut wanted: Option<Vec<u8>> = None;
    let mut collected: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut seen_names = 0usize;
    let mut callback_error: Option<ImageError> = None;
    block_decoder
        .for_each_entries(&mut |entry: &ArchiveEntry, stream: &mut dyn Read| {
            let occurrence = seen_names;
            seen_names += 1;
            let is_target = entry.name == target_name
                && occurrence < reader_length
                && block_first + occurrence == target_index;
            // Only collect siblings for caching when the caller supplied an archive identity.
            let collect_for_cache = cache_context.is_some() && occurrence < reader_length;
            if is_target || collect_for_cache {
                if cancel.load(std::sync::atomic::Ordering::Acquire) {
                    callback_error = Some(ImageError::Cancelled);
                    return Err(to_sevenz_io_error(ImageError::Cancelled));
                }
                let compressed_hint = entry.compressed_size.max(1);
                let bytes = match read_bounded(
                    &mut *stream,
                    limits.max_member_bytes,
                    compressed_hint,
                    quota,
                    cancel,
                    limits,
                ) {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        callback_error = Some(err);
                        return Err(to_sevenz_io_error(ImageError::Cancelled));
                    }
                };
                if is_target {
                    wanted = Some(bytes.clone());
                }
                if collect_for_cache {
                    collected.push((block_first + occurrence, bytes));
                }
                // Continue consuming this block if it is solid; the crate's callback contract
                // requires unread entries to be drained so solid stream state and CRCs verify.
                return Ok(true);
            }
            // Every preceding member in a solid block must be consumed to reach the target; the
            // crate drains callback exits itself, while the target callback keeps bounded reads.
            Ok(true)
        })
        .map_err(|err| {
            let password_supplied = password.is_some_and(|value| !value.is_empty());
            if let Some(original) = callback_error.take() {
                // A wrong member password surfaces inside the bounded read as an I/O error
                // wrapping `ChecksumVerificationFailed`; reclassify it when a password was
                // supplied so callers get WrongPassword rather than a generic IO error.
                if password_supplied
                    && format!("{original:?}").contains("ChecksumVerificationFailed")
                {
                    return archive_err(
                        ArchiveErrorKind::WrongPassword,
                        layer_message(
                            layer,
                            "7z member password check or checksum verification failed",
                        ),
                    );
                }
                return original;
            }
            // A wrong member password in a solid block surfaces as a CRC/checksum failure
            // inside the block decoder's I/O error. Classify it as WrongPassword whenever a
            // password was supplied; without a password the same symptom is corruption.
            if password_supplied && format!("{err:?}").contains("ChecksumVerificationFailed") {
                return archive_err(
                    ArchiveErrorKind::WrongPassword,
                    layer_message(
                        layer,
                        "7z member password check or checksum verification failed",
                    ),
                );
            }
            map_sevenz_error(err, layer, false, password)
        })?;
    if let (Some(key), Some((archive_path, _, cache))) = (cache_key, cache_context) {
        cache.record_scan(archive_path);
        cache.insert(key, Arc::new(collected), limits.max_solid_cache_bytes);
    }
    wanted.ok_or_else(|| {
        archive_err(
            ArchiveErrorKind::Corrupt,
            layer_message(layer, "7z target entry was not yielded by its block"),
        )
    })
}

fn archive_name_for_index(archive: &Archive, index: usize) -> String {
    archive
        .files
        .get(index)
        .map_or_else(String::new, |entry| entry.name.clone())
}

fn to_sevenz_io_error(err: ImageError) -> SevenZError {
    SevenZError::Io(
        std::io::Error::other(format!("archive-bound: {err:?}")),
        "bounded archive member read failed".into(),
    )
}

fn map_sevenz_error(
    err: SevenZError,
    layer: usize,
    encrypted_header: bool,
    password: Option<&[u8]>,
) -> ImageError {
    let kind = match &err {
        SevenZError::PasswordRequired => {
            if encrypted_header {
                ArchiveErrorKind::EncryptedHeader
            } else {
                ArchiveErrorKind::PasswordRequired
            }
        }
        SevenZError::MaybeBadPassword(_) => {
            if password.is_none_or(|value| value.is_empty()) {
                if encrypted_header {
                    ArchiveErrorKind::EncryptedHeader
                } else {
                    ArchiveErrorKind::PasswordRequired
                }
            } else {
                ArchiveErrorKind::WrongPassword
            }
        }
        SevenZError::UnsupportedCompressionMethod(_) => ArchiveErrorKind::UnsupportedCompression,
        SevenZError::MaxMemLimited { .. }
        | SevenZError::TotalSizeLimitExceeded { .. }
        | SevenZError::EntryLimitExceeded { .. } => ArchiveErrorKind::BombOrQuotaExceeded,
        SevenZError::ExternalUnsupported | SevenZError::Unsupported(_) => {
            ArchiveErrorKind::UnsupportedCompression
        }
        SevenZError::BadSignature(_)
        | SevenZError::UnsupportedVersion { .. }
        | SevenZError::ChecksumVerificationFailed
        | SevenZError::NextHeaderCrcMismatch
        | SevenZError::BadTerminatedStreamsInfo(_)
        | SevenZError::BadTerminatedUnpackInfo
        | SevenZError::BadTerminatedPackInfo(_)
        | SevenZError::BadTerminatedSubStreamsInfo
        | SevenZError::BadTerminatedHeader(_)
        | SevenZError::FileNotFound
        | SevenZError::Io(_, _)
        | SevenZError::FileOpen(_, _)
        | SevenZError::Other(_) => ArchiveErrorKind::Corrupt,
    };
    if matches!(err, SevenZError::Io(_, _)) {
        if password.is_some_and(|value| !value.is_empty()) {
            return archive_err(
                ArchiveErrorKind::WrongPassword,
                layer_message(layer, "7z password check or authentication failed"),
            );
        }
        if encrypted_header && password.is_some_and(|value| !value.is_empty()) {
            return archive_err(
                ArchiveErrorKind::WrongPassword,
                layer_message(
                    layer,
                    "7z encrypted header password check or authentication failed",
                ),
            );
        }
        if let SevenZError::Io(inner, _) = &err
            && format!("{inner:?}").contains("ChecksumVerificationFailed")
        {
            return archive_err(
                if password.is_some_and(|value| !value.is_empty()) {
                    ArchiveErrorKind::WrongPassword
                } else {
                    ArchiveErrorKind::Corrupt
                },
                layer_message(layer, "7z password or checksum verification failed"),
            );
        }
    }
    if encrypted_header
        && password.is_some_and(|value| !value.is_empty())
        && matches!(
            err,
            SevenZError::ChecksumVerificationFailed
                | SevenZError::NextHeaderCrcMismatch
                | SevenZError::Other(_)
        )
    {
        return archive_err(
            ArchiveErrorKind::WrongPassword,
            layer_message(
                layer,
                "7z encrypted header password check or authentication failed",
            ),
        );
    }
    let detail = sevenz_error_detail(&err, encrypted_header, password);
    archive_err(kind, layer_message(layer, &detail))
}

fn sevenz_error_detail(
    err: &SevenZError,
    encrypted_header: bool,
    password: Option<&[u8]>,
) -> String {
    let raw = match err {
        SevenZError::PasswordRequired => {
            if encrypted_header {
                "7z encrypted header requires a password".to_owned()
            } else {
                "7z member requires a password".to_owned()
            }
        }
        SevenZError::MaybeBadPassword(inner) => {
            let message = inner.to_string();
            if encrypted_header {
                format!("7z header password check or authentication failed: {message}")
            } else {
                format!("7z member password check or authentication failed: {message}")
            }
        }
        SevenZError::UnsupportedCompressionMethod(method) => {
            format!("7z compression method {method} is not supported")
        }
        SevenZError::MaxMemLimited { max_kb, actaul_kb } => {
            format!("7z header or decoder memory limit exceeded ({actaul_kb} KiB > {max_kb} KiB)")
        }
        SevenZError::TotalSizeLimitExceeded { max, actual } => {
            format!("7z declared size budget exceeded ({actual} > {max})")
        }
        SevenZError::EntryLimitExceeded { max, actual } => {
            format!("7z entry limit exceeded ({actual} > {max})")
        }
        SevenZError::ExternalUnsupported | SevenZError::Unsupported(_) => {
            "7z uses an unsupported archive feature".to_owned()
        }
        SevenZError::BadSignature(_)
        | SevenZError::UnsupportedVersion { .. }
        | SevenZError::ChecksumVerificationFailed
        | SevenZError::NextHeaderCrcMismatch
        | SevenZError::BadTerminatedStreamsInfo(_)
        | SevenZError::BadTerminatedUnpackInfo
        | SevenZError::BadTerminatedPackInfo(_)
        | SevenZError::BadTerminatedSubStreamsInfo
        | SevenZError::BadTerminatedHeader(_)
        | SevenZError::FileNotFound
        | SevenZError::Io(_, _)
        | SevenZError::FileOpen(_, _)
        | SevenZError::Other(_) => "7z archive is corrupt or malformed".to_owned(),
    };
    redact_secret_text(&raw, password.unwrap_or(&[]))
}
