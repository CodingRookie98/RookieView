// SPDX-License-Identifier: GPL-3.0-only
//! rv-image — multi-format decode facade, GIF/WebP animation streaming, EXIF extraction,
//! and prefetch pool.
//!
//! # Contract
//!
//! * Supported formats: PNG, JPEG, BMP, WebP, GIF, TIFF, ICO, TGA, QOI, PNM, plus the
//!   v0.2.0 pure-Rust codecs HDR, EXR, DDS, JPEG XL, PSD, SVG, JPEG 2000, PCX, and AVIF.
//! * HEIF/HEIC is recognized as [`FormatKind::Heif`] and returns a readable
//!   [`ImageError::Unsupported`] hint; Windows WIC runtime probing is wired in E-4.
//! * Formats are identified by magic bytes (with TGA footer/header validation) and must agree
//!   with the declared format. `decode_path` derives the declared format from the file
//!   extension; `decode_bytes` takes it as an argument (or sniffs it when `None`).
//! * EXIF orientation is applied before returning, so `width`, `height`, and `pixels`
//!   describe the upright image.
//! * Resource limits (see the `MAX_*` constants) are enforced before pixel decoding;
//!   violations return [`ImageError::TooLarge`]. Decoder panics on malformed input are
//!   contained and returned as [`ImageError::Decode`].

pub mod animation;
pub mod codecs;
pub mod color;
mod color_metadata;
pub mod date_taken;
pub mod encode;
pub mod gain_map;
pub mod jpeg_guard;
pub mod metadata;
pub mod prefetch;
pub mod thumbnail;
pub mod transform;

use std::fs::File;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

pub use animation::DefaultAnimationOpener;
pub use date_taken::ExifDateTakenProvider;
pub use encode::{encode_cf_dib_rgba8, encode_png_rgba8, encode_rgba8, save_rgba8_atomic};
pub use metadata::ExifMetadataExtractor;
pub use prefetch::PrefetchPool;
pub use rv_core::{
    AnimatedImageStream, AnimationFrame, AnimationOpener, DecodedImage, FormatKind, ImageDecoder,
    ImageError, ImageMetadata, ImageTransform, MetadataExtractor,
};
pub use transform::{transform_decoded, transform_rgba8, transform_rgba16f};

/// Default [`ImageDecoder`] implementation backed by the [`codecs::CodecRegistry`] pipeline.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultDecoder;

impl ImageDecoder for DefaultDecoder {
    fn decode_path(&self, path: &Path) -> Result<DecodedImage, ImageError> {
        decode_path(path)
    }

    fn decode_bytes(
        &self,
        bytes: &[u8],
        declared: Option<FormatKind>,
    ) -> Result<DecodedImage, ImageError> {
        decode_bytes(bytes, declared)
    }
}

/// Maximum input size accepted from a file or byte slice: 64 MiB.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Maximum width or height of a decoded image: 16,384 px.
pub const MAX_DIMENSION: u32 = 16_384;

/// Maximum total pixels per image: 50,000,000 (~50 MP).
pub const MAX_PIXELS: u64 = 50_000_000;

/// Maximum estimated decode memory (native decoder buffer + RGBA output): 512 MiB.
pub const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;

/// Decode resource limits applied before pixel allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeLimits {
    /// Maximum input size accepted from a file or byte slice.
    pub max_file_bytes: u64,
    /// Maximum decoded width or height, in pixels.
    pub max_dimension: u32,
    /// Maximum total pixel count.
    pub max_pixels: u64,
    /// Maximum estimated decode memory, in bytes.
    pub max_decode_alloc: u64,
    /// When `true`, thumbnail AVIF decodes serialize through a process-wide gate so two
    /// worker threads cannot spawn two `min(32, CPU)` rav1d pools simultaneously.
    pub serialize_avif: bool,
}

impl DecodeLimits {
    /// Default limits for full-size image decoding.
    pub const DEFAULT: Self = Self {
        max_file_bytes: MAX_FILE_BYTES,
        max_dimension: MAX_DIMENSION,
        max_pixels: MAX_PIXELS,
        max_decode_alloc: MAX_DECODE_ALLOC,
        serialize_avif: false,
    };

    /// Limits for background thumbnail decoding.
    pub const THUMBNAIL: Self = Self {
        max_file_bytes: 32 * 1024 * 1024,
        max_dimension: 8_192,
        max_pixels: 16_000_000,
        max_decode_alloc: 256 * 1024 * 1024,
        serialize_avif: true,
    };
}

/// Decode a supported image file from disk.
///
/// Returns [`ImageError::Io`] if the path cannot be read, [`ImageError::Unsupported`] for
/// an unsupported extension or HEIF format, [`ImageError::TooLarge`] when the file or its
/// decoded size exceeds the limits, and [`ImageError::Decode`] for empty, corrupt,
/// truncated, or extension/content-mismatched data.
pub fn decode_path(path: &Path) -> Result<DecodedImage, ImageError> {
    decode_path_with_limits(path, DecodeLimits::DEFAULT)
}

/// Decode a supported image file from disk with explicit resource limits.
pub fn decode_path_with_limits(
    path: &Path,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let metadata = std::fs::metadata(path)?;
    let declared = FormatKind::from_path(path).ok_or_else(|| {
        ImageError::Unsupported(format!("unsupported file extension: {}", path.display()))
    })?;
    codecs::CodecRegistry::new().ensure_supported(declared)?;
    let bytes = read_capped_file_with(path, metadata.len(), limits.max_file_bytes)?;
    decode_bytes_with_limits(&bytes, Some(declared), limits)
}

pub(crate) fn read_capped_file(path: &Path, metadata_len: u64) -> Result<Vec<u8>, ImageError> {
    read_capped_file_with(path, metadata_len, MAX_FILE_BYTES)
}

pub(crate) fn read_capped_file_with(
    path: &Path,
    metadata_len: u64,
    max_file_bytes: u64,
) -> Result<Vec<u8>, ImageError> {
    if metadata_len > max_file_bytes {
        return Err(ImageError::TooLarge(format!(
            "file is {metadata_len} bytes, limit is {max_file_bytes} bytes"
        )));
    }

    let mut file = File::open(path)?;
    let mut bytes = Vec::with_capacity(metadata_len as usize);
    // Read at most limit + 1 bytes so a file growing after the metadata check cannot
    // bypass the cap.
    (&mut file)
        .take(max_file_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_file_bytes {
        return Err(ImageError::TooLarge(format!(
            "input exceeds the {max_file_bytes}-byte limit"
        )));
    }
    Ok(bytes)
}

/// Decode a supported image from memory.
///
/// `format` is the declared format: when `Some`, the content signature must match it or
/// the call fails with [`ImageError::Decode`]. When `None`, the format is sniffed from
/// the magic bytes. GIF/WebP animations yield their first frame; EXIF orientation is
/// applied to the returned pixels.
pub fn decode_bytes(bytes: &[u8], format: Option<FormatKind>) -> Result<DecodedImage, ImageError> {
    decode_bytes_with_limits(bytes, format, DecodeLimits::DEFAULT)
}

/// Decode a supported image from memory with explicit resource limits.
pub fn decode_bytes_with_limits(
    bytes: &[u8],
    format: Option<FormatKind>,
    limits: DecodeLimits,
) -> Result<DecodedImage, ImageError> {
    let registry = codecs::CodecRegistry::new();
    if let Some(declared) = format {
        registry.ensure_supported(declared)?;
    }
    if bytes.len() as u64 > limits.max_file_bytes {
        return Err(ImageError::TooLarge(format!(
            "input is {} bytes, limit is {} bytes",
            bytes.len(),
            limits.max_file_bytes
        )));
    }
    if bytes.is_empty() {
        return Err(ImageError::Decode("empty image data".into()));
    }

    // Third-party decoders are not panic-free by contract. Contain any panic across
    // validation and dispatch so malformed input can only ever surface as a Decode error
    // at this facade boundary.
    match catch_unwind(AssertUnwindSafe(|| {
        let resolved = registry.resolve_format(bytes, format)?;
        if limits == DecodeLimits::DEFAULT {
            registry.decode_resolved(bytes, resolved)
        } else {
            registry.decode_resolved_with_limits(bytes, resolved, limits)
        }
    })) {
        Ok(result) => result,
        Err(_) => Err(ImageError::Decode(
            "decoder panicked while validating or decoding image data".into(),
        )),
    }
}

pub(crate) fn sniff_format(bytes: &[u8]) -> Option<FormatKind> {
    codecs::CodecRegistry::new().sniff_format(bytes)
}

pub(crate) fn check_dimensions(width: u32, height: u32) -> Result<(), ImageError> {
    check_dimensions_with(width, height, DecodeLimits::DEFAULT)
}

pub(crate) fn check_dimensions_with(
    width: u32,
    height: u32,
    limits: DecodeLimits,
) -> Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Decode(format!(
            "invalid zero dimension: {width}x{height}"
        )));
    }
    if width > limits.max_dimension || height > limits.max_dimension {
        return Err(ImageError::TooLarge(format!(
            "dimensions {width}x{height} exceed the {}px edge limit",
            limits.max_dimension
        )));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > limits.max_pixels {
        return Err(ImageError::TooLarge(format!(
            "dimensions {width}x{height} = {pixels} pixels exceed the {}-pixel limit",
            limits.max_pixels
        )));
    }
    Ok(())
}

/// Native decoder buffers and the final RGBA buffer can coexist briefly while converting,
/// so budget for both even though the RGBA buffer is often moved rather than copied.
pub(crate) fn check_memory(width: u32, height: u32, native_bytes: u64) -> Result<(), ImageError> {
    check_memory_with(width, height, native_bytes, DecodeLimits::DEFAULT)
}

pub(crate) fn check_memory_with(
    width: u32,
    height: u32,
    native_bytes: u64,
    limits: DecodeLimits,
) -> Result<(), ImageError> {
    check_memory_with_output(width, height, native_bytes, 4, limits)
}

/// Estimate native buffers plus the final pixel buffer using the actual output bytes per
/// pixel (4 for RGBA8, 8 for RGBA16F). Rgba16F budgets must never under-count as RGBA8.
pub(crate) fn check_memory_with_output(
    width: u32,
    height: u32,
    native_bytes: u64,
    output_bytes_per_pixel: u64,
    limits: DecodeLimits,
) -> Result<(), ImageError> {
    let output_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(output_bytes_per_pixel);
    let estimated = native_bytes.saturating_add(output_bytes);
    if estimated > limits.max_decode_alloc {
        return Err(ImageError::TooLarge(format!(
            "estimated decode memory {estimated} bytes exceeds the {}-byte limit",
            limits.max_decode_alloc
        )));
    }
    Ok(())
}

/// Charge the real peak of high-precision decoders: native decoder bytes, the f32
/// conversion buffer (16 B/px for `to_rgba32f`, 12 B/px for `to_rgb32f`, which may also
/// clone the native image) and the final 8 B/px Rgba16F output.
pub(crate) fn check_memory_with_float_conversion(
    width: u32,
    height: u32,
    native_bytes: u64,
    conversion_bytes_per_pixel: u64,
    limits: DecodeLimits,
) -> Result<(), ImageError> {
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    let conversion_bytes = pixels.saturating_mul(conversion_bytes_per_pixel);
    let charged_native = native_bytes.saturating_add(conversion_bytes);
    check_memory_with_output(width, height, charged_native, 8, limits)
}

pub(crate) fn map_image_error(error: image::ImageError) -> ImageError {
    use image::ImageError as E;
    match error {
        // Decoding reads from an in-memory cursor, so an IO error here means the decoder
        // hit end-of-input: that is a truncated image (Decode), not a file-system failure.
        // Real OS IO errors are produced by `decode_path` before decoding starts.
        E::IoError(e) => ImageError::Decode(format!("unexpected end of input: {e}")),
        E::Limits(e) => ImageError::TooLarge(e.to_string()),
        E::Unsupported(e) => ImageError::Unsupported(e.to_string()),
        E::Decoding(e) => ImageError::Decode(e.to_string()),
        E::Encoding(e) => ImageError::Decode(e.to_string()),
        E::Parameter(e) => ImageError::Decode(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_png_roundtrip_pixel() {
        let im = image::RgbaImage::from_pixel(2, 1, image::Rgba([255, 0, 0, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(im)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let out = decode_bytes(buf.get_ref(), Some(FormatKind::Png)).unwrap();
        assert_eq!((out.width, out.height), (2, 1));
        assert_eq!(out.format, FormatKind::Png);
        assert_eq!(
            out.as_rgba8().map(|pixels| &pixels[..4]),
            Some(&[255, 0, 0, 255][..])
        );
    }

    #[test]
    fn codec_registry_supports_all_wired_formats_except_heif() {
        let registry = codecs::CodecRegistry::new();
        let supported = [
            FormatKind::Png,
            FormatKind::Jpeg,
            FormatKind::Bmp,
            FormatKind::Webp,
            FormatKind::Gif,
            FormatKind::Tiff,
            FormatKind::Ico,
            FormatKind::Tga,
            FormatKind::Qoi,
            FormatKind::Pnm,
            FormatKind::Hdr,
            FormatKind::Exr,
            FormatKind::Dds,
            FormatKind::Jxl,
            FormatKind::Psd,
            FormatKind::Svg,
            FormatKind::Jp2,
            FormatKind::Pcx,
            FormatKind::Avif,
        ];
        for kind in supported {
            assert!(registry.supports(kind), "{kind:?} should be supported");
        }
        assert!(!registry.supports(FormatKind::Heif));
    }

    #[test]
    fn decode_bytes_keeps_only_heif_unsupported_for_new_formats() {
        let png_magic = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let newly_wired = [
            FormatKind::Hdr,
            FormatKind::Exr,
            FormatKind::Dds,
            FormatKind::Jxl,
            FormatKind::Psd,
            FormatKind::Svg,
            FormatKind::Jp2,
            FormatKind::Pcx,
            FormatKind::Avif,
        ];
        for kind in newly_wired {
            let mismatch = decode_bytes(&png_magic, Some(kind));
            assert!(
                matches!(mismatch, Err(ImageError::Decode(_))),
                "{kind:?} declared with PNG bytes should be a Decode mismatch"
            );
            let empty = decode_bytes(&[], Some(kind));
            assert!(
                matches!(empty, Err(ImageError::Decode(_))),
                "{kind:?} declared with empty bytes should be Decode"
            );
        }
        for bytes in [png_magic.as_slice(), &[]] {
            let heif = decode_bytes(bytes, Some(FormatKind::Heif));
            assert!(matches!(heif, Err(ImageError::Unsupported(_))));
        }
    }

    #[test]
    fn decode_path_rejects_only_heif_extensions_and_psb_as_unsupported() {
        let dir = std::env::temp_dir().join(format!("rv-image-e1-contract-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok(), "create temp dir");
        let wired_extensions = [
            "hdr", "exr", "dds", "jxl", "psd", "svg", "jp2", "j2k", "j2c", "pcx", "avif", "avifs",
        ];
        for extension in wired_extensions {
            let path = dir.join(format!("declared.{extension}"));
            assert!(std::fs::write(&path, [0u8; 8]).is_ok(), "write {extension}");
            let decoded = decode_path(&path);
            assert!(
                matches!(decoded, Err(ImageError::Decode(_))),
                "declared .{extension} with invalid bytes should be Decode"
            );
        }
        for extension in ["heic", "heif", "hif", "psb"] {
            let path = dir.join(format!("declared.{extension}"));
            assert!(std::fs::write(&path, [0u8; 8]).is_ok(), "write {extension}");
            let decoded = decode_path(&path);
            assert!(
                matches!(decoded, Err(ImageError::Unsupported(_))),
                ".{extension} must remain Unsupported"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rgba16f_output_memory_budget_charges_eight_bytes_per_pixel() {
        let (width, height) = (64u32, 64u32);
        let pixels = u64::from(width) * u64::from(height);
        let rgba8_limit = DecodeLimits {
            max_decode_alloc: pixels * 4,
            ..DecodeLimits::DEFAULT
        };
        assert!(check_memory_with_output(width, height, 0, 4, rgba8_limit).is_ok());
        let err = check_memory_with_output(width, height, 0, 8, rgba8_limit)
            .expect_err("64x64 RGBA16F is 32 KiB, not 16 KiB");
        assert!(matches!(err, ImageError::TooLarge(_)));
        let exact_rgba16f_limit = DecodeLimits {
            max_decode_alloc: pixels * 8,
            ..DecodeLimits::DEFAULT
        };
        assert!(check_memory_with_output(width, height, 0, 8, exact_rgba16f_limit).is_ok());
        let with_native_limit = DecodeLimits {
            max_decode_alloc: pixels * 8 + pixels * 2,
            ..DecodeLimits::DEFAULT
        };
        assert!(check_memory_with_output(width, height, pixels * 2, 8, with_native_limit).is_ok());
        let short_limit = DecodeLimits {
            max_decode_alloc: pixels * 8 + pixels * 2 - 1,
            ..DecodeLimits::DEFAULT
        };
        assert!(matches!(
            check_memory_with_output(width, height, pixels * 2, 8, short_limit),
            Err(ImageError::TooLarge(_))
        ));
    }
}
