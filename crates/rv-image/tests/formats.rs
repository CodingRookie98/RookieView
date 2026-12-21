// SPDX-License-Identifier: GPL-3.0-only
//! Table-driven Decoder Contract Suite covering all 10 FormatKind variants:
//! positive roundtrips, sniffing, declared-format cross-checking, and bad inputs.

mod common;

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use common::*;
use image::{DynamicImage, ImageFormat, RgbaImage};
use rv_image::{DecodedImage, DefaultDecoder, FormatKind, ImageDecoder, decode_bytes, decode_path};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("rv_image_{prefix}_{}_{}", std::process::id(), id));
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("create temp dir: {e}"));
        Self { path }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let file = self.path.join(name);
        fs::write(&file, bytes).unwrap_or_else(|e| panic!("write temp fixture: {e}"));
        file
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct FormatContract {
    kind: FormatKind,
    ext: &'static str,
    lossless: bool,
    supports_alpha: bool,
    sniffable_without_declared: bool,
    encode: fn(&DynamicImage) -> Vec<u8>,
}

fn encode_with(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, format)
        .unwrap_or_else(|e| panic!("encode {format:?}: {e}"));
    out.into_inner()
}

fn encode_png(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::Png)
}

fn encode_jpeg(image: &DynamicImage) -> Vec<u8> {
    let rgb = DynamicImage::ImageRgb8(image.to_rgb8());
    encode_with(&rgb, ImageFormat::Jpeg)
}

fn encode_bmp(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::Bmp)
}

fn encode_webp(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::WebP)
}

fn encode_gif(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::Gif)
}

fn encode_tiff(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::Tiff)
}

fn encode_ico(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::Ico)
}

fn encode_tga_with_footer(image: &DynamicImage) -> Vec<u8> {
    let mut bytes = encode_with(image, ImageFormat::Tga);
    // Append standard 26-byte TGA 2.0 footer so format sniffing can identify it without extension.
    bytes.extend_from_slice(&[0u8; 8]);
    bytes.extend_from_slice(b"TRUEVISION-XFILE.\0");
    bytes
}

fn encode_qoi(image: &DynamicImage) -> Vec<u8> {
    encode_with(image, ImageFormat::Qoi)
}

fn encode_pnm(image: &DynamicImage) -> Vec<u8> {
    let rgb = DynamicImage::ImageRgb8(image.to_rgb8());
    encode_with(&rgb, ImageFormat::Pnm)
}

const TEN_FORMATS: [FormatContract; 10] = [
    FormatContract {
        kind: FormatKind::Png,
        ext: "png",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_png,
    },
    FormatContract {
        kind: FormatKind::Jpeg,
        ext: "jpg",
        lossless: false,
        supports_alpha: false,
        sniffable_without_declared: true,
        encode: encode_jpeg,
    },
    FormatContract {
        kind: FormatKind::Bmp,
        ext: "bmp",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_bmp,
    },
    FormatContract {
        kind: FormatKind::Webp,
        ext: "webp",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_webp,
    },
    FormatContract {
        kind: FormatKind::Gif,
        ext: "gif",
        lossless: false,
        supports_alpha: false,
        sniffable_without_declared: true,
        encode: encode_gif,
    },
    FormatContract {
        kind: FormatKind::Tiff,
        ext: "tiff",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_tiff,
    },
    FormatContract {
        kind: FormatKind::Ico,
        ext: "ico",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_ico,
    },
    FormatContract {
        kind: FormatKind::Tga,
        ext: "tga",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_tga_with_footer,
    },
    FormatContract {
        kind: FormatKind::Qoi,
        ext: "qoi",
        lossless: true,
        supports_alpha: true,
        sniffable_without_declared: true,
        encode: encode_qoi,
    },
    FormatContract {
        kind: FormatKind::Pnm,
        ext: "ppm",
        lossless: true,
        supports_alpha: false,
        sniffable_without_declared: true,
        encode: encode_pnm,
    },
];

fn sample_image_16x16() -> DynamicImage {
    let mut img = RgbaImage::new(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            let pixel = match (x < 8, y < 8) {
                (true, true) => image::Rgba([220, 40, 40, 255]),
                (false, true) => image::Rgba([40, 200, 60, 255]),
                (true, false) => image::Rgba([40, 80, 220, 255]),
                (false, false) => image::Rgba([240, 210, 30, 180]),
            };
            img.put_pixel(x, y, pixel);
        }
    }
    DynamicImage::ImageRgba8(img)
}

#[test]
fn decoder_contract_suite_roundtrips_all_ten_formats() {
    let decoder = DefaultDecoder;
    let src = sample_image_16x16();
    let dir = TempDir::new("formats_roundtrip");

    for contract in &TEN_FORMATS {
        let encoded = (contract.encode)(&src);
        let path = dir.write(&format!("sample.{}", contract.ext), &encoded);

        let by_path = decoder
            .decode_path(&path)
            .unwrap_or_else(|e| panic!("{:?} decode_path: {e}", contract.kind));
        assert_eq!(by_path.format, contract.kind);
        assert_eq!((by_path.width, by_path.height), (16, 16));
        assert_eq!(by_path.rgba8.len(), 16 * 16 * 4);

        let by_declared = decoder
            .decode_bytes(&encoded, Some(contract.kind))
            .unwrap_or_else(|e| panic!("{:?} decode_bytes declared: {e}", contract.kind));
        assert_eq!(by_declared, by_path);

        if contract.sniffable_without_declared {
            let by_sniff = decoder
                .decode_bytes(&encoded, None)
                .unwrap_or_else(|e| panic!("{:?} decode_bytes sniffed: {e}", contract.kind));
            assert_eq!(by_sniff, by_path);
        }

        if contract.lossless {
            let tolerance = 0;
            let top_left = rgba_at(&by_path, 2, 2);
            assert_pixel_close(
                top_left,
                [220, 40, 40, 255],
                tolerance,
                &format!("{:?} top-left", contract.kind),
            );
            if contract.supports_alpha {
                let bottom_right = rgba_at(&by_path, 12, 12);
                assert_pixel_close(
                    bottom_right,
                    [240, 210, 30, 180],
                    tolerance,
                    &format!("{:?} alpha", contract.kind),
                );
            }
        }
    }
}

#[test]
fn decoder_contract_suite_handles_tga_without_footer_when_declared() {
    let src = sample_image_16x16();
    let tga_no_footer = encode_with(&src, ImageFormat::Tga);
    let dir = TempDir::new("tga_no_footer");
    let path = dir.write("no_footer.tga", &tga_no_footer);

    let by_path = decode_path(&path).expect("tga without footer via extension");
    assert_eq!(by_path.format, FormatKind::Tga);
    assert_eq!((by_path.width, by_path.height), (16, 16));

    let by_declared =
        decode_bytes(&tga_no_footer, Some(FormatKind::Tga)).expect("tga without footer declared");
    assert_eq!(by_declared, by_path);
}

#[test]
fn decoder_contract_suite_rejects_bad_inputs_for_all_ten_formats() {
    let src = sample_image_16x16();
    let png_bytes = encode_png(&src);
    let jpeg_bytes = encode_jpeg(&src);
    let dir = TempDir::new("formats_bad");

    for contract in &TEN_FORMATS {
        let label = format!("{:?}", contract.kind);
        let encoded = (contract.encode)(&src);

        // 1. Empty bytes
        expect_decode_err(
            decode_bytes(&[], Some(contract.kind)),
            &format!("{label}: empty"),
        );

        // 2. Truncated mid-file
        let cut = (encoded.len() / 2).max(1);
        expect_decode_err(
            decode_bytes(&encoded[..cut], Some(contract.kind)),
            &format!("{label}: truncated"),
        );

        // 3. Fake plain text content
        let fake = b"this is plain text, not an image\n";
        expect_decode_err(
            decode_bytes(fake, Some(contract.kind)),
            &format!("{label}: fake text"),
        );
        let fake_path = dir.write(&format!("fake.{}", contract.ext), fake);
        expect_decode_err(decode_path(&fake_path), &format!("{label}: fake path"));

        // 4. Mismatched format (PNG content declared as target, or JPEG when target is PNG)
        let mismatch = if contract.kind == FormatKind::Png {
            &jpeg_bytes
        } else {
            &png_bytes
        };
        expect_decode_err(
            decode_bytes(mismatch, Some(contract.kind)),
            &format!("{label}: mismatched"),
        );
    }

    // Also verify every format rejects another format's header when declared as Tga
    for contract in &TEN_FORMATS {
        if contract.kind != FormatKind::Tga {
            let other = (contract.encode)(&src);
            expect_decode_err(
                decode_bytes(&other, Some(FormatKind::Tga)),
                &format!("{:?} declared as Tga", contract.kind),
            );
        }
    }

    // Verify PNM variants (P1..P7) or corrupt PNM header are rejected properly
    expect_decode_err(
        decode_bytes(b"P6\n0 0\n255\n", Some(FormatKind::Pnm)),
        "zero-dim pnm",
    );
    expect_decode_err(
        decode_bytes(
            b"qoif\x00\x00\x00\x02\x00\x00\x00\x02\x04\x00",
            Some(FormatKind::Qoi),
        ),
        "truncated qoi",
    );
    expect_decode_err(
        decode_bytes(b"II*\x00\x08\x00\x00\x00", Some(FormatKind::Tiff)),
        "truncated tiff",
    );
    expect_decode_err(
        decode_bytes(&[0, 0, 1, 0, 1, 0], Some(FormatKind::Ico)),
        "truncated ico",
    );

    // SVG is now wired: an extension-only .svg decodes through the SVG codec.
    let svg_path = dir.write(
        "vector.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
    );
    let svg = decode_path(&svg_path).expect("SVG decode_path");
    assert_eq!(svg.format, FormatKind::Svg);
    assert_eq!((svg.width, svg.height), (100, 100));
}

fn assert_block_centers(
    image: &DecodedImage,
    cols: u32,
    rows: u32,
    colors: &[[u8; 4]],
    tolerance: u8,
) {
    let block_w = image.width / cols;
    let block_h = image.height / rows;
    assert_eq!(
        block_w * cols,
        image.width,
        "width must divide into equal blocks"
    );
    assert_eq!(
        block_h * rows,
        image.height,
        "height must divide into equal blocks"
    );
    for row in 0..rows {
        for col in 0..cols {
            let x = col * block_w + block_w / 2;
            let y = row * block_h + block_h / 2;
            let expected = colors[(row * cols + col) as usize];
            let context = format!("block row {row} col {col} at ({x},{y})");
            assert_pixel_close(rgba_at(image, x, y), expected, tolerance, &context);
        }
    }
}

#[test]
fn png_samples_decode_to_exact_rgba() {
    let rgb = decode_path(&fixture("good/png/rgb_3x2.png")).unwrap();
    assert_eq!((rgb.width, rgb.height), (3, 2));
    assert_format(&rgb, FormatKind::Png, "rgb png");
    assert_pixels_exact(&rgb, &RGB6);

    let rgba = decode_path(&fixture("good/png/rgba_3x2.png")).unwrap();
    assert_eq!((rgba.width, rgba.height), (3, 2));
    assert_format(&rgba, FormatKind::Png, "rgba png");
    assert_pixels_exact(&rgba, &RGBA6);

    let palette = decode_path(&fixture("good/png/palette_trns_2x2.png")).unwrap();
    assert_eq!((palette.width, palette.height), (2, 2));
    assert_format(&palette, FormatKind::Png, "palette png");
    assert_pixels_exact(
        &palette,
        &[
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 0],
            [255, 255, 0, 255],
        ],
    );
}

#[test]
fn jpeg_samples_decode_rgb_gray_and_progressive() {
    let rgb_colors = [
        [220, 30, 30, 255],
        [30, 180, 60, 255],
        [30, 60, 220, 255],
        [230, 200, 30, 255],
        [200, 40, 200, 255],
        [30, 200, 210, 255],
        [240, 240, 240, 255],
        [40, 40, 40, 255],
        [120, 80, 40, 255],
        [250, 120, 20, 255],
        [80, 220, 140, 255],
        [160, 90, 220, 255],
    ];
    let rgb = decode_path(&fixture("good/jpeg/rgb_blocks_32x24.jpg")).unwrap();
    assert_eq!((rgb.width, rgb.height), (32, 24));
    assert_format(&rgb, FormatKind::Jpeg, "rgb jpeg");
    assert_block_centers(&rgb, 4, 3, &rgb_colors, 12);

    let gray_colors = [
        [0, 0, 0, 255],
        [64, 64, 64, 255],
        [128, 128, 128, 255],
        [192, 192, 192, 255],
        [255, 255, 255, 255],
        [32, 32, 32, 255],
    ];
    let gray = decode_path(&fixture("good/jpeg/gray_blocks_16x24.jpeg")).unwrap();
    assert_eq!((gray.width, gray.height), (16, 24));
    assert_format(&gray, FormatKind::Jpeg, "gray jpeg");
    assert_block_centers(&gray, 2, 3, &gray_colors, 8);

    let progressive = decode_path(&fixture("good/jpeg/progressive_rgb_24x16.jpg")).unwrap();
    assert_eq!((progressive.width, progressive.height), (24, 16));
    assert_format(&progressive, FormatKind::Jpeg, "progressive jpeg");
    assert_block_centers(&progressive, 3, 2, &rgb_colors[..6], 20);
}

#[test]
fn bmp_samples_decode_to_exact_rgba() {
    let rgb = decode_path(&fixture("good/bmp/rgb_3x2.bmp")).unwrap();
    assert_eq!((rgb.width, rgb.height), (3, 2));
    assert_format(&rgb, FormatKind::Bmp, "rgb bmp");
    assert_pixels_exact(&rgb, &RGB6);

    let gray = decode_path(&fixture("good/bmp/gray_3x2.bmp")).unwrap();
    assert_eq!((gray.width, gray.height), (3, 2));
    assert_format(&gray, FormatKind::Bmp, "gray bmp");
    assert_pixels_exact(
        &gray,
        &[
            [0, 0, 0, 255],
            [64, 64, 64, 255],
            [128, 128, 128, 255],
            [192, 192, 192, 255],
            [255, 255, 255, 255],
            [32, 32, 32, 255],
        ],
    );

    let palette = decode_path(&fixture("good/bmp/palette_3x2.bmp")).unwrap();
    assert_eq!((palette.width, palette.height), (3, 2));
    assert_format(&palette, FormatKind::Bmp, "palette bmp");
    assert_pixels_exact(&palette, &RGB6);
}

#[test]
fn webp_samples_decode_lossy_lossless_and_alpha() {
    let lossy_colors = [
        [230, 30, 30, 255],
        [30, 180, 60, 255],
        [30, 60, 230, 255],
        [240, 210, 30, 255],
    ];
    let lossy = decode_path(&fixture("good/webp/lossy_blocks_16x16.webp")).unwrap();
    assert_eq!((lossy.width, lossy.height), (16, 16));
    assert_format(&lossy, FormatKind::Webp, "lossy webp");
    assert_block_centers(&lossy, 2, 2, &lossy_colors, 30);

    let rgba = decode_path(&fixture("good/webp/lossless_rgba_3x2.webp")).unwrap();
    assert_eq!((rgba.width, rgba.height), (3, 2));
    assert_format(&rgba, FormatKind::Webp, "lossless rgba webp");
    assert_pixels_exact(&rgba, &RGBA6);

    let rgb = decode_path(&fixture("good/webp/lossless_rgb_3x2.webp")).unwrap();
    assert_eq!((rgb.width, rgb.height), (3, 2));
    assert_format(&rgb, FormatKind::Webp, "lossless rgb webp");
    assert_pixels_exact(&rgb, &RGB6);
}

#[test]
fn gif_samples_decode_palette_transparency_and_first_frame() {
    let palette = decode_path(&fixture("good/gif/palette_3x2.gif")).unwrap();
    assert_eq!((palette.width, palette.height), (3, 2));
    assert_format(&palette, FormatKind::Gif, "palette gif");
    assert_pixels_exact(&palette, &RGB6);

    let transparent = decode_path(&fixture("good/gif/transparent_2x2.gif")).unwrap();
    assert_eq!((transparent.width, transparent.height), (2, 2));
    assert_format(&transparent, FormatKind::Gif, "transparent gif");
    assert_pixels_exact(
        &transparent,
        &[
            [255, 0, 0, 255],
            [0, 255, 0, 0],
            [0, 0, 255, 255],
            [255, 0, 0, 255],
        ],
    );

    let animated = decode_path(&fixture("good/gif/animated_2frames.gif")).unwrap();
    assert_eq!((animated.width, animated.height), (3, 2));
    assert_format(&animated, FormatKind::Gif, "animated gif");
    assert_pixels_exact(&animated, &RGB6);
}
