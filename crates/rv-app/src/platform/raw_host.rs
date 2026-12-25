// SPDX-License-Identifier: GPL-3.0-only
//! Out-of-process LibRaw decoder, metadata extractor, and status probe adapters.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use rv_codec_host::{
    CodecHostClient, HostError, HostRequest, HostResponse, RequestKind, ResponseStatus,
};
use rv_core::ports::MetadataExtractor;
use rv_core::{DecodedImage, FormatKind, ImageDecoder, ImageError, ImageMetadata};
use rv_image::DecodeLimits;

/// Maximum RAW input file size accepted before invoking `rv-codec-host` (128 MiB).
pub const MAX_RAW_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Read a RAW file up to `max_bytes`, failing with [`ImageError::TooLarge`] before spawning a child.
pub fn read_bounded_raw_file(path: &Path, max_bytes: u64) -> Result<Vec<u8>, ImageError> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > max_bytes {
        return Err(ImageError::TooLarge(format!(
            "RAW file is {} bytes, limit is {max_bytes} bytes",
            meta.len()
        )));
    }
    let mut file = File::open(path)?;
    let capacity = usize::try_from(meta.len().min(max_bytes)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(capacity);
    (&mut file)
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if (bytes.len() as u64) > max_bytes {
        return Err(ImageError::TooLarge(format!(
            "RAW file exceeds {max_bytes}-byte limit"
        )));
    }
    Ok(bytes)
}

/// Map a [`HostError`] from `rv-codec-host` into the structured [`ImageError`] domain taxonomy.
pub fn map_host_error(err: HostError) -> ImageError {
    match err {
        HostError::MissingHostBinary(_) | HostError::MissingLibrary(_) => {
            ImageError::raw_plugin_missing()
        }
        HostError::Timeout => ImageError::raw_host_timeout(),
        HostError::Crashed(detail) => ImageError::raw_host_crashed(detail),
        HostError::TooLarge(msg) => ImageError::TooLarge(msg),
        HostError::Decode(msg) => ImageError::Decode(msg),
        HostError::Unsupported(msg) => ImageError::Unsupported(msg),
    }
}

/// Validate and convert an `OkRgba` [`HostResponse`] into a [`DecodedImage`] with `FormatKind::Raw`.
pub fn rgba_response_to_decoded_image(resp: HostResponse) -> Result<DecodedImage, ImageError> {
    if resp.status != ResponseStatus::OkRgba {
        return Err(ImageError::Decode(format!(
            "unexpected RAW host response status: {:?}",
            resp.status
        )));
    }
    if resp.width == 0 || resp.height == 0 {
        return Err(ImageError::Decode(format!(
            "RAW host returned zero dimensions {}x{}",
            resp.width, resp.height
        )));
    }
    let expected = u64::from(resp.width)
        .checked_mul(u64::from(resp.height))
        .and_then(|px| px.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| ImageError::TooLarge("RAW RGBA buffer size overflow".to_owned()))?;
    if resp.data.len() != expected {
        return Err(ImageError::Decode(format!(
            "RAW host RGBA byte length mismatch: expected {expected}, got {}",
            resp.data.len()
        )));
    }
    Ok(DecodedImage {
        width: resp.width,
        height: resp.height,
        rgba8: resp.data,
        format: FormatKind::Raw,
    })
}

/// [`ImageDecoder`] decorator routing [`FormatKind::Raw`] to isolated `rv-codec-host`
/// while forwarding all non-RAW requests directly to `inner` with zero subprocess overhead.
pub struct RawHostDecoder {
    inner: Arc<dyn ImageDecoder>,
    client: CodecHostClient,
}

impl RawHostDecoder {
    /// Wrap `inner` using the default `rv-codec-host` binary adjacent to the executable.
    pub fn new(inner: Arc<dyn ImageDecoder>) -> Self {
        Self::with_client(inner, CodecHostClient::default())
    }

    /// Wrap `inner` with an explicit [`CodecHostClient`] (used by integration tests).
    pub fn with_client(inner: Arc<dyn ImageDecoder>, client: CodecHostClient) -> Self {
        Self { inner, client }
    }

    fn decode_raw_bytes(&self, bytes: &[u8]) -> Result<DecodedImage, ImageError> {
        if (bytes.len() as u64) > MAX_RAW_FILE_BYTES {
            return Err(ImageError::TooLarge(format!(
                "RAW input is {} bytes, limit is {MAX_RAW_FILE_BYTES} bytes",
                bytes.len()
            )));
        }
        if bytes.is_empty() {
            return Err(ImageError::Decode("empty image data".to_owned()));
        }
        let req = HostRequest {
            kind: RequestKind::DecodeFull,
            max_dim: DecodeLimits::DEFAULT.max_dimension,
            max_pixels: DecodeLimits::DEFAULT.max_pixels,
            max_alloc_bytes: DecodeLimits::DEFAULT.max_decode_alloc,
            payload: bytes.to_vec(),
        };
        let resp = self.client.execute(&req).map_err(map_host_error)?;
        rgba_response_to_decoded_image(resp)
    }
}

impl ImageDecoder for RawHostDecoder {
    fn decode_path(&self, path: &Path) -> Result<DecodedImage, ImageError> {
        if FormatKind::from_path(path) != Some(FormatKind::Raw) {
            return self.inner.decode_path(path);
        }
        let bytes = read_bounded_raw_file(path, MAX_RAW_FILE_BYTES)?;
        self.decode_raw_bytes(&bytes)
    }

    fn decode_bytes(
        &self,
        bytes: &[u8],
        declared: Option<FormatKind>,
    ) -> Result<DecodedImage, ImageError> {
        if declared != Some(FormatKind::Raw) {
            return self.inner.decode_bytes(bytes, declared);
        }
        self.decode_raw_bytes(bytes)
    }
}

/// [`MetadataExtractor`] decorator that preserves EXIF tags and fills missing RAW pixel
/// dimensions via `rv-codec-host` `ProbeHeader`.
pub struct RawMetadataExtractor {
    inner: Arc<dyn MetadataExtractor>,
    client: CodecHostClient,
}

impl RawMetadataExtractor {
    /// Wrap `inner` using the default `rv-codec-host` binary adjacent to the executable.
    pub fn new(inner: Arc<dyn MetadataExtractor>) -> Self {
        Self::with_client(inner, CodecHostClient::default())
    }

    /// Wrap `inner` with an explicit [`CodecHostClient`] (used by integration tests).
    pub fn with_client(inner: Arc<dyn MetadataExtractor>, client: CodecHostClient) -> Self {
        Self { inner, client }
    }
}

impl MetadataExtractor for RawMetadataExtractor {
    fn extract(&self, path: &Path) -> Result<ImageMetadata, ImageError> {
        if FormatKind::from_path(path) != Some(FormatKind::Raw) {
            return self.inner.extract(path);
        }
        let mut meta = self.inner.extract(path)?;
        // TIFF-based RAWs (DNG/CR2/NEF/ARW) start with TIFF magic; restore FormatKind::Raw.
        meta.format = Some(FormatKind::Raw);
        if (meta.width.is_none() || meta.height.is_none())
            && let Some((width, height)) = probe_raw_dimensions(&self.client, path)
        {
            meta.width = Some(width);
            meta.height = Some(height);
        }
        Ok(meta)
    }
}

fn probe_raw_dimensions(client: &CodecHostClient, path: &Path) -> Option<(u32, u32)> {
    let bytes = read_bounded_raw_file(path, MAX_RAW_FILE_BYTES).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let req = HostRequest {
        kind: RequestKind::ProbeHeader,
        max_dim: DecodeLimits::DEFAULT.max_dimension,
        max_pixels: DecodeLimits::DEFAULT.max_pixels,
        max_alloc_bytes: DecodeLimits::DEFAULT.max_decode_alloc,
        payload: bytes,
    };
    let resp = client.execute(&req).ok()?;
    if resp.status == ResponseStatus::OkHeader && resp.width > 0 && resp.height > 0 {
        Some((resp.width, resp.height))
    } else {
        None
    }
}

/// Probe isolated `LibRaw` runtime status for diagnostics bundles.
pub fn probe_libraw_status(client: &CodecHostClient) -> String {
    let req = HostRequest {
        kind: RequestKind::ProbeLibrary,
        max_dim: 0,
        max_pixels: 0,
        max_alloc_bytes: 0,
        payload: Vec::new(),
    };
    match client.execute(&req) {
        Ok(resp) if resp.status == ResponseStatus::OkLibraryInfo => {
            let version = resp.detail.trim();
            if version.is_empty() {
                "LibRaw (isolated)".to_owned()
            } else {
                format!("LibRaw {version} (isolated)")
            }
        }
        Ok(_) | Err(_) => "unavailable".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::ImageErrorKind;

    #[test]
    fn host_error_mapping_preserves_adr_0011_taxonomy() {
        assert_eq!(
            map_host_error(HostError::MissingHostBinary("missing".to_owned())).kind(),
            ImageErrorKind::RawPluginMissing
        );
        assert_eq!(
            map_host_error(HostError::MissingLibrary("missing".to_owned())).kind(),
            ImageErrorKind::RawPluginMissing
        );
        assert_eq!(
            map_host_error(HostError::Timeout).kind(),
            ImageErrorKind::RawHostTimeout
        );
        assert_eq!(
            map_host_error(HostError::Crashed("aborted".to_owned())).kind(),
            ImageErrorKind::RawHostCrashed
        );
        assert!(matches!(
            map_host_error(HostError::TooLarge("big".to_owned())),
            ImageError::TooLarge(_)
        ));
        assert!(matches!(
            map_host_error(HostError::Decode("bad".to_owned())),
            ImageError::Decode(_)
        ));
        assert!(matches!(
            map_host_error(HostError::Unsupported("variant".to_owned())),
            ImageError::Unsupported(_)
        ));
    }

    #[test]
    fn rgba_response_validation_rejects_bad_status_and_length_mismatch() {
        let bad_len = HostResponse {
            status: ResponseStatus::OkRgba,
            width: 2,
            height: 2,
            detail: String::new(),
            data: vec![0u8; 8],
        };
        assert!(matches!(
            rgba_response_to_decoded_image(bad_len),
            Err(ImageError::Decode(_))
        ));

        let good = HostResponse {
            status: ResponseStatus::OkRgba,
            width: 2,
            height: 1,
            detail: String::new(),
            data: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        let decoded = rgba_response_to_decoded_image(good);
        assert!(matches!(
            decoded,
            Ok(DecodedImage {
                width: 2,
                height: 1,
                format: FormatKind::Raw,
                ..
            })
        ));
    }
}
