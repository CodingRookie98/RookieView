// SPDX-License-Identifier: GPL-3.0-only
//! Unified built-in backend and bounded nested-chain orchestration.

use std::io::{Cursor, Read, Seek};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use rv_core::document_ref::{
    ArchiveEntryId, ArchiveErrorKind, ArchiveFormat, ArchiveLimits, ArchivePassword,
};
use rv_core::{ArchiveListing, ArchiveSessionBackend, ImageError};

use crate::common::{archive_err, check_cancel, layer_message};
use crate::safety::SessionQuota;
use crate::sevenz_backend::open_sevenz;
use crate::tar_backend::{open_tar, read_tar_entry};
use crate::zip_backend::{open_zip, read_duplicate_zip_listing, read_zip_entry};

struct LayerReadContext<'a> {
    entry_id: ArchiveEntryId,
    password: Option<&'a [u8]>,
    layer: usize,
    archive_path: &'a Path,
    nested_chain: &'a [ArchiveEntryId],
}

/// Object-safe seekable reader used while chaining nested archives.
pub trait ReadSeek: Read + Seek {}

impl<T: Read + Seek> ReadSeek for T {}

/// Built-in pure-Rust backend for ZIP/CBZ, 7Z/CB7, TAR, and `.tar.gz` / `.tgz`.
///
/// RAR is intentionally left to the external-tool composition layer (Wave 2C).
#[derive(Debug, Default)]
pub struct BuiltinArchiveBackend;

impl BuiltinArchiveBackend {
    /// Construct a stateless built-in backend.
    pub const fn new() -> Self {
        Self
    }
}

impl ArchiveSessionBackend for BuiltinArchiveBackend {
    fn list_archive(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError> {
        check_cancel(cancel)?;
        if !format.is_native_builtin() {
            return Err(archive_err(
                ArchiveErrorKind::ExternalToolMissing,
                "RAR/CBR requires the external archive tool adapter",
            ));
        }
        ensure_nesting_depth(nested_chain.len(), limits)?;
        let quota = SessionQuota::new();
        let mut source: Box<dyn ReadSeek> =
            Box::new(std::fs::File::open(archive_path).map_err(ImageError::Io)?);
        let mut current_format = format;
        for (layer, entry_id) in nested_chain.iter().enumerate() {
            check_cancel(cancel)?;
            let password = password_for_layer(passwords, layer);
            let bytes = read_layer_bytes_or_duplicate_zip(
                &mut source,
                current_format,
                LayerReadEnv {
                    limits,
                    quota: &quota,
                    cancel,
                },
                LayerReadContext {
                    entry_id: *entry_id,
                    password,
                    layer,
                    archive_path,
                    nested_chain,
                },
            )?;
            source = Box::new(Cursor::new(bytes));
            current_format = detect_archive_format(archive_path, &mut *source, layer)?;
        }
        list_layer(
            archive_path,
            current_format,
            nested_chain,
            passwords.get(nested_chain.len()).map(|p| p.as_bytes()),
            &mut source,
            LayerReadEnv {
                limits,
                quota: &quota,
                cancel,
            },
        )
    }

    fn read_entry_bytes(
        &self,
        req: &rv_core::ArchiveReadRequest,
        limits: &ArchiveLimits,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, ImageError> {
        check_cancel(cancel)?;
        if !req.format.is_native_builtin() {
            return Err(archive_err(
                ArchiveErrorKind::ExternalToolMissing,
                "RAR/CBR requires the external archive tool adapter",
            ));
        }
        ensure_nesting_depth(req.nested_chain.len(), limits)?;
        let quota = SessionQuota::new();
        let mut source: Box<dyn ReadSeek> =
            Box::new(std::fs::File::open(&req.archive_path).map_err(ImageError::Io)?);
        let mut current_format = req.format;
        for (layer, entry_id) in req.nested_chain.iter().enumerate() {
            check_cancel(cancel)?;
            let password = password_for_layer(&req.password_chain, layer);
            let bytes = read_layer_bytes_or_duplicate_zip(
                &mut source,
                current_format,
                LayerReadEnv {
                    limits,
                    quota: &quota,
                    cancel,
                },
                LayerReadContext {
                    entry_id: *entry_id,
                    password,
                    layer,
                    archive_path: &req.archive_path,
                    nested_chain: &req.nested_chain,
                },
            )?;
            source = Box::new(Cursor::new(bytes));
            current_format = detect_archive_format(&req.archive_path, &mut *source, layer)?;
        }
        let layer = req.nested_chain.len();
        let password = req.password_chain.get(layer).map(|p| p.as_bytes());
        read_layer_bytes(
            &mut source,
            current_format,
            LayerReadContext {
                entry_id: req.entry_id,
                password,
                layer,
                archive_path: &req.archive_path,
                nested_chain: &req.nested_chain,
            },
            LayerReadEnv {
                limits,
                quota: &quota,
                cancel,
            },
        )
    }
}

fn ensure_nesting_depth(chain_len: usize, limits: &ArchiveLimits) -> Result<(), ImageError> {
    if chain_len > usize::from(limits.max_nesting_depth) {
        return Err(archive_err(
            ArchiveErrorKind::NestingLimitExceeded,
            format!(
                "archive nesting depth {chain_len} exceeds configured max {max}",
                max = limits.max_nesting_depth
            ),
        ));
    }
    Ok(())
}

fn password_for_layer(passwords: &[ArchivePassword], layer: usize) -> Option<&[u8]> {
    passwords
        .get(layer)
        .map(ArchivePassword::as_bytes)
        .filter(|bytes| !bytes.is_empty())
}

struct LayerReadEnv<'a> {
    limits: &'a ArchiveLimits,
    quota: &'a SessionQuota,
    cancel: &'a AtomicBool,
}

fn list_layer(
    archive_path: &Path,
    format: ArchiveFormat,
    nested_chain: &[ArchiveEntryId],
    password: Option<&[u8]>,
    source: &mut dyn ReadSeek,
    env: LayerReadEnv<'_>,
) -> Result<ArchiveListing, ImageError> {
    let LayerReadEnv {
        limits,
        quota,
        cancel,
    } = env;
    match format {
        ArchiveFormat::Zip => {
            let index = open_zip(&mut *source, *limits, cancel)?;
            if index.entries.len() == 1
                && let Ok(Some(mut listing)) =
                    read_duplicate_zip_listing_from_source(source, limits, cancel)
            {
                // A duplicate central-directory name is collapsed by ZipArchive, leaving one
                // indexed record; the raw path preserves both records and their ordinals.
                listing.archive_path = archive_path.to_path_buf();
                listing.nested_chain = nested_chain.to_vec();
                return Ok(listing);
            }
            let mut listing = index.to_listing(archive_path, nested_chain);
            listing.format = ArchiveFormat::Zip;
            Ok(listing)
        }
        ArchiveFormat::SevenZ => {
            let index = open_sevenz(&mut *source, limits, password, cancel, nested_chain.len())?;
            let mut listing = index.to_listing(archive_path, nested_chain);
            listing.format = ArchiveFormat::SevenZ;
            Ok(listing)
        }
        ArchiveFormat::Tar => {
            let index = open_tar(&mut *source, ArchiveFormat::Tar, limits, cancel)?;
            Ok(index.to_listing(archive_path, nested_chain))
        }
        ArchiveFormat::TarGz => list_tar_gz(
            archive_path,
            nested_chain,
            source,
            limits,
            quota,
            cancel,
            nested_chain.len(),
        ),
        ArchiveFormat::Rar => Err(archive_err(
            ArchiveErrorKind::ExternalToolMissing,
            "RAR/CBR requires the external archive tool adapter",
        )),
    }
}

fn read_duplicate_zip_listing_from_source(
    source: &mut dyn ReadSeek,
    limits: &ArchiveLimits,
    cancel: &AtomicBool,
) -> Result<Option<ArchiveListing>, ImageError> {
    let mut bytes = Vec::new();
    source
        .seek(std::io::SeekFrom::Start(0))
        .map_err(ImageError::Io)?;
    source.read_to_end(&mut bytes).map_err(ImageError::Io)?;
    read_duplicate_zip_listing(&bytes, limits, cancel)
}

fn read_layer_bytes(
    source: &mut dyn ReadSeek,
    format: ArchiveFormat,
    context: LayerReadContext<'_>,
    env: LayerReadEnv<'_>,
) -> Result<Vec<u8>, ImageError> {
    let LayerReadContext {
        entry_id,
        password,
        layer,
        archive_path,
        nested_chain,
    } = context;
    let LayerReadEnv {
        limits,
        quota,
        cancel,
    } = env;
    match format {
        ArchiveFormat::Zip => {
            read_zip_entry(source, limits, entry_id, password, quota, cancel, layer)
        }
        ArchiveFormat::SevenZ => crate::sevenz_backend::read_sevenz_entry_cached(
            source,
            crate::sevenz_backend::SevenZReadEnv {
                limits,
                entry_id,
                password,
                quota,
                cancel,
                layer,
            },
            crate::sevenz_backend::SolidCacheIdentity {
                archive_path,
                nested_chain,
            },
        ),
        ArchiveFormat::Tar => read_tar_entry(source, limits, entry_id, quota, cancel, layer),
        ArchiveFormat::TarGz => {
            let mut cursor =
                crate::tar_backend::decompress_tar_gz_to_cursor(source, limits, quota, cancel)
                    .map_err(|err| with_layer(err, layer))?;
            read_tar_entry(&mut cursor, limits, entry_id, quota, cancel, layer)
        }
        ArchiveFormat::Rar => Err(archive_err(
            ArchiveErrorKind::ExternalToolMissing,
            layer_message(layer, "RAR/CBR requires the external archive tool adapter"),
        )),
    }
}

fn read_layer_bytes_or_duplicate_zip(
    source: &mut dyn ReadSeek,
    format: ArchiveFormat,
    env: LayerReadEnv<'_>,
    context: LayerReadContext<'_>,
) -> Result<Vec<u8>, ImageError> {
    let LayerReadEnv {
        limits,
        quota,
        cancel,
    } = env;
    if format == ArchiveFormat::Zip {
        match open_zip(&mut *source, *limits, cancel) {
            Ok(listing) => {
                if listing.entries.len() != 2
                    && let Ok(Some(bytes)) = read_duplicate_zip_entry_from_source(
                        source,
                        context.entry_id,
                        context.password,
                        limits,
                        quota,
                        cancel,
                        context.layer,
                    )
                {
                    return Ok(bytes);
                }
            }
            Err(err)
                if matches!(
                    err,
                    ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
                ) =>
            {
                return Err(err);
            }
            Err(err)
                if matches!(
                    err,
                    ImageError::Archive(ArchiveErrorKind::PasswordRequired, _)
                        | ImageError::Archive(ArchiveErrorKind::WrongPassword, _)
                ) =>
            {
                return Err(err);
            }
            Err(_) => {}
        }
    }
    read_layer_bytes(source, format, context, env)
}

fn read_duplicate_zip_entry_from_source(
    source: &mut dyn ReadSeek,
    entry_id: ArchiveEntryId,
    password: Option<&[u8]>,
    limits: &ArchiveLimits,
    quota: &SessionQuota,
    cancel: &AtomicBool,
    layer: usize,
) -> Result<Option<Vec<u8>>, ImageError> {
    let mut bytes = Vec::new();
    source
        .seek(std::io::SeekFrom::Start(0))
        .map_err(ImageError::Io)?;
    source.read_to_end(&mut bytes).map_err(ImageError::Io)?;
    crate::zip_backend::read_duplicate_zip_entry(
        &bytes,
        limited_entry_id(entry_id),
        password,
        limits,
        quota,
        cancel,
        layer,
    )
}

fn limited_entry_id(entry_id: ArchiveEntryId) -> ArchiveEntryId {
    if entry_id.0 == u64::MAX {
        ArchiveEntryId(u64::MAX - 1)
    } else {
        entry_id
    }
}

fn list_tar_gz(
    archive_path: &Path,
    nested_chain: &[ArchiveEntryId],
    source: &mut dyn ReadSeek,
    limits: &ArchiveLimits,
    quota: &SessionQuota,
    cancel: &AtomicBool,
    layer: usize,
) -> Result<ArchiveListing, ImageError> {
    let mut cursor = crate::tar_backend::decompress_tar_gz_to_cursor(source, limits, quota, cancel)
        .map_err(|err| with_layer(err, layer))?;
    let index = open_tar(&mut cursor, ArchiveFormat::TarGz, limits, cancel)?;
    Ok(index.to_listing(archive_path, nested_chain))
}

fn with_layer(err: ImageError, layer: usize) -> ImageError {
    match err {
        ImageError::Archive(kind, detail) => {
            ImageError::Archive(kind, layer_message(layer, &detail))
        }
        other => other,
    }
}

fn detect_archive_format(
    archive_path: &Path,
    source: &mut dyn ReadSeek,
    layer: usize,
) -> Result<ArchiveFormat, ImageError> {
    let _ = (archive_path, layer);
    // Nested payloads are addressed by a magic-byte or TAR-header probe, never by display suffix.
    let mut signature = [0u8; 6];
    source
        .seek(std::io::SeekFrom::Start(0))
        .map_err(ImageError::Io)?;
    let n = source.read(&mut signature).map_err(ImageError::Io)?;
    if n >= 4 && signature[..4] == *b"PK\x03\x04" {
        return Ok(ArchiveFormat::Zip);
    }
    if n == 6 && signature == [b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C] {
        return Ok(ArchiveFormat::SevenZ);
    }
    if n >= 2 && signature[..2] == [0x1F, 0x8B] {
        return Ok(ArchiveFormat::TarGz);
    }
    source
        .seek(std::io::SeekFrom::Start(0))
        .map_err(ImageError::Io)?;
    if looks_like_tar(source)? {
        return Ok(ArchiveFormat::Tar);
    }
    Err(archive_err(
        ArchiveErrorKind::Corrupt,
        "nested archive format could not be detected",
    ))
}

fn looks_like_tar(reader: &mut dyn ReadSeek) -> Result<bool, ImageError> {
    let mut header = [0u8; 512];
    let probe = reader.read(&mut header[..1]).map_err(ImageError::Io)?;
    if probe == 0 {
        return Ok(false);
    }
    reader
        .seek(std::io::SeekFrom::Start(0))
        .map_err(ImageError::Io)?;
    let mut archive = tar::Archive::new(reader);
    let Ok(mut entries) = archive.entries_with_seek() else {
        return Ok(false);
    };
    match entries.next() {
        Some(Ok(_)) => Ok(true),
        _ => Ok(false),
    }
}
