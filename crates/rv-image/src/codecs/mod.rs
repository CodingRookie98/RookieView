// SPDX-License-Identifier: GPL-3.0-only
//! Tier-1 pure-Rust codec registry: magic/declaration cross-check, resource prechecks,
//! decode dispatch, and header-only metadata probing.
//!
//! Every decoder runs inside the `catch_unwind` boundary in [`crate::decode_bytes`].

pub(crate) mod avif;
pub(crate) mod builtin;
pub(crate) mod dds;
pub(crate) mod exr;
pub(crate) mod hdr;
pub(crate) mod jp2;
pub(crate) mod jxl;
pub(crate) mod pcx;
pub(crate) mod psd;
pub(crate) mod svg;

use std::panic::{AssertUnwindSafe, catch_unwind};

use image::ColorType;
use rv_core::{DecodedImage, FormatKind, ImageError};

use crate::DecodeLimits;

/// Header-only metadata probe result (never allocates pixel buffers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct HeaderInfo {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bit_depth: Option<u32>,
    pub pixel_format: Option<String>,
}

impl HeaderInfo {
    pub(crate) fn with_dims(width: u32, height: u32) -> Self {
        Self {
            width: Some(width),
            height: Some(height),
            bit_depth: None,
            pixel_format: None,
        }
    }

    pub(crate) fn dimensions(&self) -> Option<(u32, u32)> {
        Some((self.width?, self.height?))
    }
}

/// Outcome of magic-byte sniffing, shared with declared-format validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SniffResult {
    Supported(FormatKind),
    UnsupportedMagic,
    Unknown,
}

/// Decoder registry: one authoritative dispatch point for all supported formats.
#[derive(Debug, Default, Clone, Copy)]
pub struct CodecRegistry;

impl CodecRegistry {
    pub const fn new() -> Self {
        Self
    }

    /// Whether a built-in pure-Rust decoder is wired for the declared format.
    ///
    /// HEIF/HEIC (WIC probe) and camera RAW (out-of-process `rv-codec-host`) are
    /// intentionally not decoded in the pure-Rust registry.
    pub fn supports(&self, format: FormatKind) -> bool {
        !matches!(format, FormatKind::Heif | FormatKind::Raw)
    }

    /// Header-only dimension probe for a byte slice, safe against malformed data.
    pub fn probe_dimensions(&self, bytes: &[u8], format: FormatKind) -> Option<(u32, u32)> {
        let info = catch_unwind(AssertUnwindSafe(|| self.probe_header_info(bytes, format)))
            .ok()
            .flatten()?;
        let (width, height) = info.dimensions()?;
        crate::check_dimensions(width, height).ok()?;
        Some((width, height))
    }

    /// Sniff the declared format from magic bytes, including the new E-2A containers.
    pub(crate) fn sniff(&self, bytes: &[u8]) -> SniffResult {
        if bytes.starts_with(b"8BPS") {
            return SniffResult::Supported(FormatKind::Psd);
        }
        if jxl::has_magic(bytes) {
            return SniffResult::Supported(FormatKind::Jxl);
        }
        if jp2::has_magic(bytes) {
            return SniffResult::Supported(FormatKind::Jp2);
        }
        if let Some(kind) = avif::classify_ftyp(bytes) {
            return SniffResult::Supported(kind);
        }
        if svg::has_magic(bytes) {
            return SniffResult::Supported(FormatKind::Svg);
        }

        match image::guess_format(bytes) {
            Ok(image::ImageFormat::Png) => SniffResult::Supported(FormatKind::Png),
            Ok(image::ImageFormat::Jpeg) => SniffResult::Supported(FormatKind::Jpeg),
            Ok(image::ImageFormat::Bmp) => SniffResult::Supported(FormatKind::Bmp),
            Ok(image::ImageFormat::WebP) => SniffResult::Supported(FormatKind::Webp),
            Ok(image::ImageFormat::Gif) => SniffResult::Supported(FormatKind::Gif),
            Ok(image::ImageFormat::Tiff) => SniffResult::Supported(FormatKind::Tiff),
            Ok(image::ImageFormat::Ico) => SniffResult::Supported(FormatKind::Ico),
            Ok(image::ImageFormat::Tga) => SniffResult::Supported(FormatKind::Tga),
            Ok(image::ImageFormat::Qoi) => SniffResult::Supported(FormatKind::Qoi),
            Ok(image::ImageFormat::Pnm) => SniffResult::Supported(FormatKind::Pnm),
            Ok(image::ImageFormat::Hdr) => SniffResult::Supported(FormatKind::Hdr),
            Ok(image::ImageFormat::OpenExr) => SniffResult::Supported(FormatKind::Exr),
            Ok(image::ImageFormat::Dds) => SniffResult::Supported(FormatKind::Dds),
            Ok(image::ImageFormat::Avif) => SniffResult::Supported(FormatKind::Avif),
            Ok(_) => SniffResult::UnsupportedMagic,
            Err(_) => {
                if builtin::has_tga_footer(bytes) {
                    SniffResult::Supported(FormatKind::Tga)
                } else if pcx::has_magic(bytes) {
                    SniffResult::Supported(FormatKind::Pcx)
                } else {
                    SniffResult::Unknown
                }
            }
        }
    }

    /// Sniff a decodable format from magic bytes (HEIF is included so it can produce a
    /// readable Unsupported error rather than being reported as an unknown format).
    pub(crate) fn sniff_format(&self, bytes: &[u8]) -> Option<FormatKind> {
        match self.sniff(bytes) {
            SniffResult::Supported(kind) => Some(kind),
            SniffResult::UnsupportedMagic | SniffResult::Unknown => None,
        }
    }

    /// Validate the declared format against the content magic bytes (or sniff when `None`).
    pub(crate) fn resolve_format(
        &self,
        bytes: &[u8],
        declared: Option<FormatKind>,
    ) -> Result<FormatKind, ImageError> {
        match (declared, self.sniff(bytes)) {
            (Some(d), SniffResult::Supported(actual)) if d == actual => Ok(d),
            (Some(d), SniffResult::Supported(actual)) => Err(ImageError::Decode(format!(
                "format mismatch: declared {d:?} but content is {actual:?}"
            ))),
            (Some(d), SniffResult::UnsupportedMagic) => Err(ImageError::Decode(format!(
                "content does not match declared format {d:?}"
            ))),
            (Some(FormatKind::Tga), SniffResult::Unknown) => {
                builtin::validate_tga_header(bytes)?;
                Ok(FormatKind::Tga)
            }
            (Some(d), SniffResult::Unknown) => Err(ImageError::Decode(format!(
                "content does not match declared format {d:?}"
            ))),
            (None, SniffResult::Supported(actual)) => Ok(actual),
            (None, SniffResult::UnsupportedMagic | SniffResult::Unknown) => Err(
                ImageError::Unsupported("unrecognized or unsupported image format".into()),
            ),
        }
    }

    /// Ensure the declared format has a pure-Rust decoder; HEIF and RAW return readable errors.
    pub(crate) fn ensure_supported(&self, format: FormatKind) -> Result<(), ImageError> {
        match format {
            FormatKind::Heif => Err(heif_unsupported_error()),
            FormatKind::Raw => Err(ImageError::raw_plugin_missing()),
            _ => Ok(()),
        }
    }

    /// Dispatch decoding for an already validated (sniff/declared agreed) format.
    pub(crate) fn decode_resolved(
        &self,
        bytes: &[u8],
        format: FormatKind,
    ) -> Result<DecodedImage, ImageError> {
        self.decode_resolved_with_limits(bytes, format, DecodeLimits::DEFAULT)
    }

    /// Dispatch decoding for an already validated format with explicit resource limits.
    pub(crate) fn decode_resolved_with_limits(
        &self,
        bytes: &[u8],
        format: FormatKind,
        limits: DecodeLimits,
    ) -> Result<DecodedImage, ImageError> {
        match format {
            FormatKind::Png
            | FormatKind::Jpeg
            | FormatKind::Bmp
            | FormatKind::Webp
            | FormatKind::Gif
            | FormatKind::Tiff
            | FormatKind::Ico
            | FormatKind::Tga
            | FormatKind::Qoi
            | FormatKind::Pnm => builtin::decode(bytes, format, limits),
            FormatKind::Hdr => hdr::decode(bytes, limits),
            FormatKind::Exr => exr::decode(bytes, limits),
            FormatKind::Dds => dds::decode(bytes, limits),
            FormatKind::Jxl => jxl::decode(bytes, limits),
            FormatKind::Psd => psd::decode(bytes, limits),
            FormatKind::Svg => svg::decode(bytes, limits),
            FormatKind::Jp2 => jp2::decode(bytes, limits),
            FormatKind::Pcx => pcx::decode(bytes, limits),
            FormatKind::Avif => avif::decode(bytes, limits),
            FormatKind::Heif => Err(heif_unsupported_error()),
            FormatKind::Raw => Err(ImageError::raw_plugin_missing()),
        }
    }

    /// Header-only probe used by `metadata.rs` and the public dimension helper.
    pub(crate) fn probe_header_info(&self, bytes: &[u8], format: FormatKind) -> Option<HeaderInfo> {
        let info = match format {
            FormatKind::Png
            | FormatKind::Jpeg
            | FormatKind::Bmp
            | FormatKind::Webp
            | FormatKind::Gif
            | FormatKind::Tiff
            | FormatKind::Ico
            | FormatKind::Tga
            | FormatKind::Qoi
            | FormatKind::Pnm => builtin::probe_header(bytes, format),
            FormatKind::Hdr => hdr::probe_header(bytes),
            FormatKind::Exr => exr::probe_header(bytes),
            FormatKind::Dds => dds::probe_header(bytes),
            FormatKind::Jxl => jxl::probe_header(bytes),
            FormatKind::Psd => psd::probe_header(bytes),
            FormatKind::Svg => svg::probe_header(bytes),
            FormatKind::Jp2 => jp2::probe_header(bytes),
            FormatKind::Pcx => pcx::probe_header(bytes),
            FormatKind::Avif => avif::probe_header(bytes),
            FormatKind::Heif | FormatKind::Raw => HeaderInfo::default(),
        };
        Some(info)
    }
}

fn heif_unsupported_error() -> ImageError {
    ImageError::Unsupported(
        "HEIF/HEIC decoding is not built in; RookieView v0.2.0 only probes Windows WIC \
         availability and does not decode HEIC pixels in-process yet (no bundled HEVC decoder)"
            .into(),
    )
}

/// Map an `image::ColorType` into metadata bit-depth and pixel-format hints.
pub(crate) fn header_info_from_color_type(
    width: u32,
    height: u32,
    color_type: ColorType,
) -> HeaderInfo {
    let channels = u32::from(color_type.channel_count().max(1));
    let bytes_per_pixel = u32::from(color_type.bytes_per_pixel());
    let bit_depth = (bytes_per_pixel * 8)
        .checked_div(channels)
        .filter(|depth| *depth > 0);
    let pixel_format = match color_type {
        ColorType::L8 | ColorType::L16 => Some("Gray"),
        ColorType::La8 | ColorType::La16 => Some("GrayAlpha"),
        ColorType::Rgb8 | ColorType::Rgb16 | ColorType::Rgb32F => Some("RGB"),
        ColorType::Rgba8 | ColorType::Rgba16 | ColorType::Rgba32F => Some("RGBA"),
        _ => None,
    };
    HeaderInfo {
        width: Some(width),
        height: Some(height),
        bit_depth,
        pixel_format: pixel_format.map(str::to_owned),
    }
}

/// Extract dimensions, bit depth, and pixel format from any `image::ImageDecoder` without
/// reading pixel data.
pub(crate) fn header_info_from_decoder<D: image::ImageDecoder>(decoder: &D) -> HeaderInfo {
    let (width, height) = decoder.dimensions();
    header_info_from_color_type(width, height, decoder.color_type())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::ImageErrorKind;

    #[test]
    fn codec_registry_treats_raw_as_external_plugin_stub() {
        let registry = CodecRegistry::new();
        assert!(!registry.supports(FormatKind::Raw));
        assert_eq!(
            registry.probe_header_info(b"II*\0", FormatKind::Raw),
            Some(HeaderInfo::default())
        );

        let err = registry
            .decode_resolved_with_limits(b"II*\0", FormatKind::Raw, DecodeLimits::DEFAULT)
            .expect_err("pure-Rust registry must not decode RAW directly");
        assert_eq!(err.kind(), ImageErrorKind::RawPluginMissing);
    }
}
