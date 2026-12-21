// SPDX-License-Identifier: GPL-3.0-only
//! rv-image — 10-format decode facade, GIF/WebP animation streaming, EXIF extraction, and prefetch pool.
//!
//! # Contract
//!
//! * Supported formats: PNG, JPEG, BMP, WebP, GIF, TIFF, ICO, TGA, QOI, PNM.
//! * E-1 declared formats (HDR, EXR, DDS, JPEG XL, PSD, SVG, JPEG 2000, PCX, AVIF,
//!   HEIF) are recognized as [`FormatKind`] but return [`ImageError::Unsupported`]
//!   until dedicated decoders are wired in E-2A.
//! * Formats are identified by magic bytes (with TGA footer/header validation) and must agree
//!   with the declared format. `decode_path` derives the declared format from the file
//!   extension; `decode_bytes` takes it as an argument (or sniffs it when `None`).
//! * EXIF orientation is applied before returning, so `width`, `height`, and `rgba8`
//!   describe the upright image.
//! * Resource limits (see the `MAX_*` constants) are enforced before pixel decoding;
//!   violations return [`ImageError::TooLarge`]. Decoder panics on malformed input are
//!   contained and returned as [`ImageError::Decode`].

pub mod animation;
pub mod date_taken;
pub mod metadata;
pub mod prefetch;
pub mod thumbnail;
pub mod transform;

use std::fs::File;
use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use image::ImageDecoder as _;
use image::{DynamicImage, ImageFormat, ImageReader, Limits};

pub use animation::DefaultAnimationOpener;
pub use date_taken::ExifDateTakenProvider;
pub use metadata::ExifMetadataExtractor;
pub use prefetch::PrefetchPool;
pub use rv_core::{
    AnimatedImageStream, AnimationFrame, AnimationOpener, DecodedImage, FormatKind, ImageDecoder,
    ImageError, ImageMetadata, ImageTransform, MetadataExtractor,
};
pub use transform::{transform_decoded, transform_rgba8};

/// Default [`ImageDecoder`] implementation backed by the 10-format pixel decode pipeline.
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

const TGA_FOOTER_SIGNATURE: &[u8; 18] = b"TRUEVISION-XFILE.\0";

/// Decode a supported image file from disk.
///
/// Returns [`ImageError::Io`] if the path cannot be read, [`ImageError::Unsupported`] for
/// an unsupported extension, [`ImageError::TooLarge`] when the file or its decoded size
/// exceeds the limits, and [`ImageError::Decode`] for empty, corrupt, truncated, or
/// extension/content-mismatched data.
pub fn decode_path(path: &Path) -> Result<DecodedImage, ImageError> {
    let metadata = std::fs::metadata(path)?;
    let declared = FormatKind::from_path(path).ok_or_else(|| {
        ImageError::Unsupported(format!("unsupported file extension: {}", path.display()))
    })?;
    ensure_decode_supported(declared)?;
    let bytes = read_capped_file(path, metadata.len())?;
    decode_bytes(&bytes, Some(declared))
}

pub(crate) fn read_capped_file(path: &Path, metadata_len: u64) -> Result<Vec<u8>, ImageError> {
    if metadata_len > MAX_FILE_BYTES {
        return Err(ImageError::TooLarge(format!(
            "file is {metadata_len} bytes, limit is {MAX_FILE_BYTES} bytes"
        )));
    }

    let mut file = File::open(path)?;
    let mut bytes = Vec::with_capacity(metadata_len as usize);
    // Read at most limit + 1 bytes so a file growing after the metadata check cannot
    // bypass the cap.
    (&mut file)
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ImageError::TooLarge(format!(
            "input exceeds the {MAX_FILE_BYTES}-byte limit"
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
    if let Some(declared) = format {
        ensure_decode_supported(declared)?;
    }
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(ImageError::TooLarge(format!(
            "input is {} bytes, limit is {MAX_FILE_BYTES} bytes",
            bytes.len()
        )));
    }
    if bytes.is_empty() {
        return Err(ImageError::Decode("empty image data".into()));
    }

    let resolved = resolve_format(bytes, format)?;

    // Third-party decoders are not panic-free by contract. Contain any panic so malformed
    // input can only ever surface as a Decode error at this facade boundary.
    match catch_unwind(AssertUnwindSafe(|| decode_validated(bytes, resolved))) {
        Ok(result) => result,
        Err(_) => Err(ImageError::Decode(format!(
            "decoder panicked while decoding {resolved:?} data"
        ))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SniffResult {
    Supported(FormatKind),
    UnsupportedMagic,
    Unknown,
}

fn sniff_magic(bytes: &[u8]) -> SniffResult {
    match image::guess_format(bytes) {
        Ok(ImageFormat::Png) => SniffResult::Supported(FormatKind::Png),
        Ok(ImageFormat::Jpeg) => SniffResult::Supported(FormatKind::Jpeg),
        Ok(ImageFormat::Bmp) => SniffResult::Supported(FormatKind::Bmp),
        Ok(ImageFormat::WebP) => SniffResult::Supported(FormatKind::Webp),
        Ok(ImageFormat::Gif) => SniffResult::Supported(FormatKind::Gif),
        Ok(ImageFormat::Tiff) => SniffResult::Supported(FormatKind::Tiff),
        Ok(ImageFormat::Ico) => SniffResult::Supported(FormatKind::Ico),
        Ok(ImageFormat::Qoi) => SniffResult::Supported(FormatKind::Qoi),
        Ok(ImageFormat::Pnm) => SniffResult::Supported(FormatKind::Pnm),
        Ok(_) => SniffResult::UnsupportedMagic,
        Err(_) => {
            if bytes.len() >= 26 && &bytes[bytes.len() - 18..] == TGA_FOOTER_SIGNATURE {
                SniffResult::Supported(FormatKind::Tga)
            } else {
                SniffResult::Unknown
            }
        }
    }
}

pub(crate) fn sniff_format(bytes: &[u8]) -> Option<FormatKind> {
    match sniff_magic(bytes) {
        SniffResult::Supported(kind) => Some(kind),
        SniffResult::UnsupportedMagic | SniffResult::Unknown => None,
    }
}

fn resolve_format(bytes: &[u8], declared: Option<FormatKind>) -> Result<FormatKind, ImageError> {
    match (declared, sniff_magic(bytes)) {
        (Some(d), SniffResult::Supported(actual)) if d == actual => Ok(d),
        (Some(d), SniffResult::Supported(actual)) => Err(ImageError::Decode(format!(
            "format mismatch: declared {d:?} but content is {actual:?}"
        ))),
        (Some(d), SniffResult::UnsupportedMagic) => Err(ImageError::Decode(format!(
            "content does not match declared format {d:?}"
        ))),
        (Some(FormatKind::Tga), SniffResult::Unknown) => {
            validate_tga_header(bytes)?;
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

fn validate_tga_header(bytes: &[u8]) -> Result<(), ImageError> {
    if bytes.len() < 18 {
        return Err(ImageError::Decode("truncated TGA header".into()));
    }
    let map_type = bytes[1];
    let image_type = bytes[2];
    let map_entry_size = bytes[7];
    let width = u16::from_le_bytes([bytes[12], bytes[13]]);
    let height = u16::from_le_bytes([bytes[14], bytes[15]]);
    let pixel_depth = bytes[16];
    let image_desc = bytes[17];

    if !matches!(map_type, 0 | 1) {
        return Err(ImageError::Decode("invalid TGA color map type".into()));
    }
    if !matches!(image_type, 1 | 2 | 3 | 9 | 10 | 11) {
        return Err(ImageError::Decode("invalid TGA image type".into()));
    }
    let is_color_mapped = matches!(image_type, 1 | 9);
    if is_color_mapped && map_type != 1 {
        return Err(ImageError::Decode(
            "color-mapped TGA missing color map".into(),
        ));
    }
    if map_type == 1 && !matches!(map_entry_size, 15 | 16 | 24 | 32) {
        return Err(ImageError::Decode(
            "invalid TGA color map entry size".into(),
        ));
    }
    if width == 0 || height == 0 {
        return Err(ImageError::Decode("invalid zero TGA dimensions".into()));
    }
    if !matches!(pixel_depth, 8 | 15 | 16 | 24 | 32) {
        return Err(ImageError::Decode("invalid TGA pixel depth".into()));
    }
    if (image_desc & 0b1100_0000) != 0 {
        return Err(ImageError::Decode(
            "invalid TGA image descriptor bits".into(),
        ));
    }
    Ok(())
}

fn decode_validated(bytes: &[u8], format: FormatKind) -> Result<DecodedImage, ImageError> {
    let Some(image_format) = to_image_format::<Option<ImageFormat>>(format) else {
        return Err(ImageError::Unsupported(format!(
            "no decoder is available yet for {format:?}"
        )));
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);

    let mut reader = ImageReader::with_format(Cursor::new(bytes), image_format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(map_image_error)?;

    let (width, height) = decoder.dimensions();
    check_dimensions(width, height)?;
    check_memory(width, height, decoder.total_bytes())?;

    // Read EXIF orientation before consuming the decoder for pixels.
    let orientation = decoder.orientation().map_err(map_image_error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(map_image_error)?;
    if image.width() != width || image.height() != height {
        return Err(ImageError::Decode(format!(
            "decoder reported {width}x{height} but produced {}x{}",
            image.width(),
            image.height()
        )));
    }
    image.apply_orientation(orientation);

    let rgba = image.into_rgba8();
    let (out_width, out_height) = rgba.dimensions();
    let expected_len = usize::try_from(
        u64::from(out_width)
            .saturating_mul(u64::from(out_height))
            .saturating_mul(4),
    )
    .map_err(|_| ImageError::TooLarge("output buffer does not fit in memory".into()))?;
    if rgba.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "decoded RGBA buffer has {} bytes, expected {expected_len}",
            rgba.len()
        )));
    }

    Ok(DecodedImage {
        width: out_width,
        height: out_height,
        rgba8: rgba.into_raw(),
        format,
    })
}

/// Conversion target for [`to_image_format`].
///
/// Compatibility bridge until E-2A wires the CodecRegistry: the decode pipeline asks
/// for `Option<ImageFormat>` so the ten E-1 declared formats (HDR, EXR, DDS, JPEG XL,
/// PSD, SVG, JPEG 2000, PCX, AVIF, HEIF) map to `None`. `metadata.rs`'s header probe
/// still expects a concrete `ImageFormat` and is outside this change's whitelist, so it
/// keeps type-inferring `ImageFormat` and receives an inert probe format for those
/// formats (the guarded probe fails and yields `(None, None)`). Remove this trait once
/// `metadata.rs` consumes the `Option` mapping directly.
pub(crate) trait ImageFormatMapping {
    fn from_format(format: FormatKind) -> Self;
}

impl ImageFormatMapping for Option<ImageFormat> {
    fn from_format(format: FormatKind) -> Self {
        match format {
            FormatKind::Png => Some(ImageFormat::Png),
            FormatKind::Jpeg => Some(ImageFormat::Jpeg),
            FormatKind::Bmp => Some(ImageFormat::Bmp),
            FormatKind::Webp => Some(ImageFormat::WebP),
            FormatKind::Gif => Some(ImageFormat::Gif),
            FormatKind::Tiff => Some(ImageFormat::Tiff),
            FormatKind::Ico => Some(ImageFormat::Ico),
            FormatKind::Tga => Some(ImageFormat::Tga),
            FormatKind::Qoi => Some(ImageFormat::Qoi),
            FormatKind::Pnm => Some(ImageFormat::Pnm),
            FormatKind::Hdr
            | FormatKind::Exr
            | FormatKind::Dds
            | FormatKind::Jxl
            | FormatKind::Psd
            | FormatKind::Svg
            | FormatKind::Jp2
            | FormatKind::Pcx
            | FormatKind::Avif
            | FormatKind::Heif => None,
        }
    }
}

impl ImageFormatMapping for ImageFormat {
    fn from_format(format: FormatKind) -> Self {
        // Reached only by metadata.rs's header probe for not-yet-wired formats; the
        // probe is wrapped in catch_unwind and treats a failed header read as (None, None).
        match Option::<ImageFormat>::from_format(format) {
            Some(image_format) => image_format,
            None => ImageFormat::Png,
        }
    }
}

/// Map a declared format to its decoder target.
///
/// Decode call sites select `T = Option<ImageFormat>`: the ten v0.1 formats return
/// `Some(...)` and the ten E-1 formats return `None`. The `ImageFormat` target exists
/// only for the `metadata.rs` header probe compatibility bridge.
pub(crate) fn to_image_format<T: ImageFormatMapping>(format: FormatKind) -> T {
    T::from_format(format)
}

fn ensure_decode_supported(format: FormatKind) -> Result<(), ImageError> {
    match to_image_format::<Option<ImageFormat>>(format) {
        Some(_) => Ok(()),
        None => Err(ImageError::Unsupported(format!(
            "no decoder is available yet for {format:?}"
        ))),
    }
}

pub(crate) fn check_dimensions(width: u32, height: u32) -> Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Decode(format!(
            "invalid zero dimension: {width}x{height}"
        )));
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(ImageError::TooLarge(format!(
            "dimensions {width}x{height} exceed the {MAX_DIMENSION}px edge limit"
        )));
    }
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MAX_PIXELS {
        return Err(ImageError::TooLarge(format!(
            "dimensions {width}x{height} = {pixels} pixels exceed the {MAX_PIXELS}-pixel limit"
        )));
    }
    Ok(())
}

/// Native decoder buffers and the final RGBA buffer can coexist briefly while converting,
/// so budget for both even though the RGBA buffer is often moved rather than copied.
pub(crate) fn check_memory(width: u32, height: u32, native_bytes: u64) -> Result<(), ImageError> {
    let rgba_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    let estimated = native_bytes.saturating_add(rgba_bytes);
    if estimated > MAX_DECODE_ALLOC {
        return Err(ImageError::TooLarge(format!(
            "estimated decode memory {estimated} bytes exceeds the {MAX_DECODE_ALLOC}-byte limit"
        )));
    }
    Ok(())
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
        assert_eq!(&out.rgba8[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn to_image_format_maps_wired_formats_and_returns_none_for_e1_formats() {
        let wired = [
            (FormatKind::Png, ImageFormat::Png),
            (FormatKind::Jpeg, ImageFormat::Jpeg),
            (FormatKind::Bmp, ImageFormat::Bmp),
            (FormatKind::Webp, ImageFormat::WebP),
            (FormatKind::Gif, ImageFormat::Gif),
            (FormatKind::Tiff, ImageFormat::Tiff),
            (FormatKind::Ico, ImageFormat::Ico),
            (FormatKind::Tga, ImageFormat::Tga),
            (FormatKind::Qoi, ImageFormat::Qoi),
            (FormatKind::Pnm, ImageFormat::Pnm),
        ];
        for (kind, expected) in wired {
            let mapped: Option<ImageFormat> = to_image_format(kind);
            assert_eq!(mapped, Some(expected), "wired format {kind:?}");
        }

        let declared = [
            FormatKind::Hdr,
            FormatKind::Exr,
            FormatKind::Dds,
            FormatKind::Jxl,
            FormatKind::Psd,
            FormatKind::Svg,
            FormatKind::Jp2,
            FormatKind::Pcx,
            FormatKind::Avif,
            FormatKind::Heif,
        ];
        for kind in declared {
            let mapped: Option<ImageFormat> = to_image_format(kind);
            assert_eq!(mapped, None, "declared format {kind:?}");
        }
    }

    #[test]
    fn decode_bytes_rejects_declared_e1_formats_as_unsupported() {
        let png_magic = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let declared = [
            FormatKind::Hdr,
            FormatKind::Exr,
            FormatKind::Dds,
            FormatKind::Jxl,
            FormatKind::Psd,
            FormatKind::Svg,
            FormatKind::Jp2,
            FormatKind::Pcx,
            FormatKind::Avif,
            FormatKind::Heif,
        ];
        for kind in declared {
            let non_empty = decode_bytes(&png_magic, Some(kind));
            assert!(
                matches!(non_empty, Err(ImageError::Unsupported(_))),
                "{kind:?} declared with non-empty bytes"
            );
            let empty = decode_bytes(&[], Some(kind));
            assert!(
                matches!(empty, Err(ImageError::Unsupported(_))),
                "{kind:?} declared with empty bytes"
            );
        }
    }

    #[test]
    fn decode_path_rejects_e1_extensions_as_unsupported() {
        let dir = std::env::temp_dir().join(format!("rv-image-e1-contract-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok(), "create temp dir");
        let extensions = [
            "hdr", "exr", "dds", "jxl", "psd", "svg", "jp2", "j2k", "j2c", "pcx", "avif", "avifs",
            "heic", "heif", "hif",
        ];
        for extension in extensions {
            let path = dir.join(format!("declared.{extension}"));
            assert!(std::fs::write(&path, [0u8; 8]).is_ok(), "write {extension}");
            let decoded = decode_path(&path);
            assert!(
                matches!(decoded, Err(ImageError::Unsupported(_))),
                "declared .{extension}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
