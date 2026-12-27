// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 T-2 rv-image encoding contracts: PNG, CF_DIB and atomic file saves.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rv_core::{FormatKind, ImageError};
use rv_image::decode_bytes;
use rv_image::encode::{encode_cf_dib_rgba8, encode_png_rgba8, encode_rgba8, save_rgba8_atomic};

fn sample_rgba() -> (u32, u32, Vec<u8>) {
    // 2x2 RGBA with distinct channels and alpha values.
    let pixels = vec![
        255, 0, 0, 255, // top-left: opaque red
        0, 255, 0, 128, // top-right: translucent green
        0, 0, 255, 0, // bottom-left: transparent blue
        255, 255, 255, 255, // bottom-right: opaque white
    ];
    (2, 2, pixels)
}

fn le_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn le_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rv-image-v040-encode-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap_or_else(|err| panic!("create temp dir: {err}"));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn file_names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.path)
            .unwrap_or_else(|err| panic!("read temp dir: {err}"))
            .map(|entry| {
                entry
                    .unwrap_or_else(|err| panic!("read dir entry: {err}"))
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn png_encode_preserves_dimensions_alpha_and_pixels() {
    let (width, height, pixels) = sample_rgba();
    let png = encode_png_rgba8(width, height, &pixels).expect("encode PNG");
    assert_eq!(
        &png[..8],
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
        "PNG signature"
    );
    let decoded = decode_bytes(&png, Some(FormatKind::Png)).expect("decode encoded PNG");
    assert_eq!((decoded.width, decoded.height), (width, height));
    assert_eq!(decoded.format, FormatKind::Png);
    assert_eq!(decoded.as_rgba8(), Some(pixels.as_slice()));
}

#[test]
fn cf_dib_payload_is_bottom_up_bgra_with_valid_bitmapinfoheader() {
    let (width, height, pixels) = sample_rgba();
    let dib = encode_cf_dib_rgba8(width, height, &pixels).expect("encode CF_DIB");
    assert_eq!(dib.len(), 40 + (width * height * 4) as usize);
    assert_eq!(le_u32(&dib, 0), 40, "biSize must be the 40-byte header");
    assert_eq!(le_i32(&dib, 4), 2, "biWidth");
    assert_eq!(le_i32(&dib, 8), 2, "biHeight must be positive (bottom-up)");
    assert_eq!(le_u16(&dib, 12), 1, "biPlanes");
    assert_eq!(le_u16(&dib, 14), 32, "biBitCount");
    assert_eq!(le_u32(&dib, 16), 0, "biCompression BI_RGB");
    assert_eq!(le_u32(&dib, 20), 16, "biSizeImage");
    assert_eq!(
        &dib[24..40],
        &[0u8; 16],
        "resolution/colors fields are zero"
    );

    let pixel_bytes = &dib[40..];
    // Bottom-up DIB stores the bottom source row first, with BGRA channel order.
    assert_eq!(
        &pixel_bytes[0..8],
        &[255, 0, 0, 0, 255, 255, 255, 255],
        "bottom row: transparent blue then opaque white in BGRA"
    );
    assert_eq!(
        &pixel_bytes[8..16],
        &[0, 0, 255, 255, 0, 255, 0, 128],
        "top row: opaque red then translucent green in BGRA"
    );

    let odd_width = vec![
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, // one row of 3 pixels
    ];
    let odd = encode_cf_dib_rgba8(3, 1, &odd_width).expect("encode 3x1 CF_DIB");
    assert_eq!(odd.len(), 40 + 12);
    assert_eq!(&odd[40..], &[3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12]);

    assert!(matches!(
        encode_cf_dib_rgba8(0, 1, &[]),
        Err(ImageError::Decode(_))
    ));
    assert!(matches!(
        encode_cf_dib_rgba8(2, 2, &pixels[..15]),
        Err(ImageError::Decode(_))
    ));
}

#[test]
fn encode_rgba8_supports_png_jpeg_bmp_webp_and_tiff() {
    let (width, height, pixels) = sample_rgba();
    for (format, lossless) in [
        (FormatKind::Png, true),
        (FormatKind::Jpeg, false),
        (FormatKind::Bmp, true),
        (FormatKind::Webp, true),
        (FormatKind::Tiff, true),
    ] {
        let bytes = encode_rgba8(width, height, &pixels, format)
            .unwrap_or_else(|err| panic!("encode {format:?}: {err}"));
        assert!(!bytes.is_empty(), "{format:?} bytes must not be empty");
        let decoded = decode_bytes(&bytes, Some(format))
            .unwrap_or_else(|err| panic!("decode {format:?}: {err}"));
        assert_eq!(decoded.format, format);
        assert_eq!((decoded.width, decoded.height), (width, height));
        if lossless {
            assert_eq!(
                decoded.as_rgba8(),
                Some(pixels.as_slice()),
                "{format:?} must round-trip pixels losslessly"
            );
        }
    }

    let unsupported = encode_rgba8(width, height, &pixels, FormatKind::Gif)
        .expect_err("GIF is not a save target");
    assert!(matches!(unsupported, ImageError::Unsupported(_)));
    assert!(matches!(
        encode_rgba8(2, 2, &pixels[..12], FormatKind::Png),
        Err(ImageError::Decode(_))
    ));
}

#[test]
fn save_rgba8_atomic_writes_supported_formats_without_temp_leftovers() {
    let dir = TempDir::new("save-formats");
    let (width, height, pixels) = sample_rgba();
    let formats = [
        ("png", FormatKind::Png),
        ("jpg", FormatKind::Jpeg),
        ("jpeg", FormatKind::Jpeg),
        ("bmp", FormatKind::Bmp),
        ("webp", FormatKind::Webp),
        ("tif", FormatKind::Tiff),
        ("tiff", FormatKind::Tiff),
    ];
    for (extension, format) in formats {
        let target = dir.path().join(format!("visible.{extension}"));
        save_rgba8_atomic(&target, width, height, &pixels)
            .unwrap_or_else(|err| panic!("save .{extension}: {err}"));
        let bytes = fs::read(&target).unwrap_or_else(|err| panic!("read .{extension}: {err}"));
        let decoded = decode_bytes(&bytes, Some(format))
            .unwrap_or_else(|err| panic!("decode .{extension}: {err}"));
        assert_eq!(decoded.format, format);
        assert_eq!((decoded.width, decoded.height), (width, height));
        if format != FormatKind::Jpeg {
            assert_eq!(
                decoded.as_rgba8(),
                Some(pixels.as_slice()),
                ".{extension} must be lossless"
            );
        }
    }
    let expected_names: Vec<String> = formats
        .iter()
        .map(|(extension, _)| format!("visible.{extension}"))
        .collect();
    let mut expected_sorted = expected_names;
    expected_sorted.sort();
    assert_eq!(
        dir.file_names(),
        expected_sorted,
        "no sibling temp files remain"
    );

    // Overwriting an existing save target with new pixels is atomic and succeeds.
    let overwrite = dir.path().join("visible.png");
    let replacement = vec![9, 8, 7, 6];
    save_rgba8_atomic(&overwrite, 1, 1, &replacement).expect("overwrite PNG atomically");
    let decoded = decode_bytes(
        &fs::read(&overwrite).expect("read overwritten PNG"),
        Some(FormatKind::Png),
    )
    .expect("decode overwritten PNG");
    assert_eq!((decoded.width, decoded.height), (1, 1));
    assert_eq!(decoded.as_rgba8(), Some(replacement.as_slice()));
    assert_eq!(dir.file_names(), expected_sorted);
}

#[test]
fn save_rgba8_atomic_rejects_bad_extensions_encoding_and_missing_parents() {
    let dir = TempDir::new("save-errors");
    let (width, height, pixels) = sample_rgba();

    let gif = dir.path().join("animated.gif");
    assert!(matches!(
        save_rgba8_atomic(&gif, width, height, &pixels),
        Err(ImageError::Unsupported(_))
    ));
    assert!(!gif.exists());

    let no_extension = dir.path().join("image_without_extension");
    assert!(matches!(
        save_rgba8_atomic(&no_extension, width, height, &pixels),
        Err(ImageError::Unsupported(_))
    ));
    assert!(!no_extension.exists());

    let bad_buffer = dir.path().join("bad-buffer.png");
    assert!(matches!(
        save_rgba8_atomic(&bad_buffer, 2, 2, &pixels[..12]),
        Err(ImageError::Decode(_))
    ));
    assert!(!bad_buffer.exists());

    let missing_parent = dir.path().join("missing").join("photo.png");
    assert!(matches!(
        save_rgba8_atomic(&missing_parent, width, height, &pixels),
        Err(ImageError::Io(_))
    ));
    assert!(!missing_parent.exists());
    assert!(!dir.path().join("missing").exists());
    assert!(
        dir.file_names().is_empty(),
        "failed saves must not leave partial files: {:?}",
        dir.file_names()
    );
}
