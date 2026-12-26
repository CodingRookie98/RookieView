// SPDX-License-Identifier: GPL-3.0-only
//! Table-driven contract suite for the v0.2.0 E-2A formats (HDR, EXR, DDS, JXL, PSD,
//! SVG, JPEG 2000, PCX, AVIF) plus HEIF's explicit Unsupported boundary.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use common::*;
use rv_image::{DecodedImage, FormatKind, ImageError, decode_bytes, decode_path};

struct PositiveSample {
    relative: &'static str,
    width: u32,
    height: u32,
}

struct NewFormatContract {
    kind: FormatKind,
    positives: &'static [PositiveSample],
    oversize: &'static str,
}

const HDR_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/hdr/rgb6_3x2.hdr",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/hdr/quad16_16x16.hdr",
        width: 16,
        height: 16,
    },
    PositiveSample {
        relative: "good/hdr/pat32_32x24.hdr",
        width: 32,
        height: 24,
    },
];

const EXR_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/exr/rgb6_3x2.exr",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/exr/quad16_16x16.exr",
        width: 16,
        height: 16,
    },
    PositiveSample {
        relative: "good/exr/pat32_32x24.exr",
        width: 32,
        height: 24,
    },
];

const DDS_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/dds/dxt1_4x4.dds",
        width: 4,
        height: 4,
    },
    PositiveSample {
        relative: "good/dds/dxt3_8x8.dds",
        width: 8,
        height: 8,
    },
    PositiveSample {
        relative: "good/dds/dxt5_8x8.dds",
        width: 8,
        height: 8,
    },
    PositiveSample {
        relative: "good/dds/dx10_bc1_4x4.dds",
        width: 4,
        height: 4,
    },
    PositiveSample {
        relative: "good/dds/dx10_bc2_4x4.dds",
        width: 4,
        height: 4,
    },
    PositiveSample {
        relative: "good/dds/dx10_bc3_4x4.dds",
        width: 4,
        height: 4,
    },
    PositiveSample {
        relative: "good/dds/dx10_bc1_cube_4x4.dds",
        width: 4,
        height: 4,
    },
];

const JXL_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/jxl/rgb6_3x2.jxl",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/jxl/quad16_16x16.jxl",
        width: 16,
        height: 16,
    },
    PositiveSample {
        relative: "good/jxl/pat32_32x24.jxl",
        width: 32,
        height: 24,
    },
];

const PSD_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/psd/rgb6_3x2.psd",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/psd/rle_16x16.psd",
        width: 16,
        height: 16,
    },
    PositiveSample {
        relative: "good/psd/rgba_8x8.psd",
        width: 8,
        height: 8,
    },
];

const SVG_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/svg/rect_16x12.svg",
        width: 16,
        height: 12,
    },
    PositiveSample {
        relative: "good/svg/viewbox_24x16.svg",
        width: 24,
        height: 16,
    },
    PositiveSample {
        relative: "good/svg/circle_20x20.svg",
        width: 20,
        height: 20,
    },
];

const JP2_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/jp2/rgb6_3x2.jp2",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/jp2/pat32_32x24.jp2",
        width: 32,
        height: 24,
    },
    PositiveSample {
        relative: "good/jp2/gray8_8x8.jp2",
        width: 8,
        height: 8,
    },
    PositiveSample {
        relative: "good/jp2/codestream_32x24.j2k",
        width: 32,
        height: 24,
    },
];

const PCX_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/pcx/rgb6_3x2.pcx",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/pcx/quad16_16x16.pcx",
        width: 16,
        height: 16,
    },
    PositiveSample {
        relative: "good/pcx/pat32_32x24.pcx",
        width: 32,
        height: 24,
    },
];

const AVIF_SAMPLES: &[PositiveSample] = &[
    PositiveSample {
        relative: "good/avif/rgb6_3x2.avif",
        width: 3,
        height: 2,
    },
    PositiveSample {
        relative: "good/avif/quad16_16x16.avif",
        width: 16,
        height: 16,
    },
    PositiveSample {
        relative: "good/avif/pat32_32x24.avif",
        width: 32,
        height: 24,
    },
];

const NEW_FORMATS: [NewFormatContract; 9] = [
    NewFormatContract {
        kind: FormatKind::Hdr,
        positives: HDR_SAMPLES,
        oversize: "bad/hdr_oversize_2x20000.hdr",
    },
    NewFormatContract {
        kind: FormatKind::Exr,
        positives: EXR_SAMPLES,
        oversize: "bad/exr_oversize_20000x2.exr",
    },
    NewFormatContract {
        kind: FormatKind::Dds,
        positives: DDS_SAMPLES,
        oversize: "bad/dds_oversize_20000x2.dds",
    },
    NewFormatContract {
        kind: FormatKind::Jxl,
        positives: JXL_SAMPLES,
        oversize: "bad/jxl_oversize_17000x2.jxl",
    },
    NewFormatContract {
        kind: FormatKind::Psd,
        positives: PSD_SAMPLES,
        oversize: "bad/psd_oversize_20000x2.psd",
    },
    NewFormatContract {
        kind: FormatKind::Svg,
        positives: SVG_SAMPLES,
        oversize: "bad/svg_huge_viewbox.svg",
    },
    NewFormatContract {
        kind: FormatKind::Jp2,
        positives: JP2_SAMPLES,
        oversize: "bad/jp2_oversize_20000x2.j2k",
    },
    NewFormatContract {
        kind: FormatKind::Pcx,
        positives: PCX_SAMPLES,
        oversize: "bad/pcx_oversize_20000x2.pcx",
    },
    NewFormatContract {
        kind: FormatKind::Avif,
        positives: AVIF_SAMPLES,
        oversize: "bad/avif_oversize_20000x2.avif",
    },
];

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rv_image_newfmt_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&path).unwrap_or_else(|e| panic!("create temp dir: {e}"));
        Self { path }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("write temp fixture: {e}"));
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn expect_unsupported(result: Result<DecodedImage, ImageError>, context: &str) {
    match result {
        Err(ImageError::Unsupported(_)) => {}
        other => panic!("{context}: expected Unsupported error, got {other:?}"),
    }
}

#[test]
fn table_driven_new_formats_decode_all_positive_samples_consistently() {
    for contract in &NEW_FORMATS {
        assert!(
            contract.positives.len() >= 3,
            "{:?}: at least 3 positive samples required",
            contract.kind
        );
        for sample in contract.positives {
            let label = format!("{:?} {}", contract.kind, sample.relative);
            let bytes = fixture_bytes(sample.relative);

            let declared = decode_bytes(&bytes, Some(contract.kind))
                .unwrap_or_else(|e| panic!("{label}: declared decode failed: {e}"));
            assert_eq!(declared.format, contract.kind, "{label}: format");
            assert_eq!(
                (declared.width, declared.height),
                (sample.width, sample.height),
                "{label}: dimensions"
            );
            let bytes_per_pixel = if declared.as_rgba8().is_some() { 4 } else { 8 };
            assert_eq!(
                declared.byte_len(),
                (sample.width as usize) * (sample.height as usize) * bytes_per_pixel,
                "{label}: pixel buffer byte length must match RGBA8 (4 B/px) or RGBA16F (8 B/px)"
            );

            let sniffed = decode_bytes(&bytes, None)
                .unwrap_or_else(|e| panic!("{label}: sniffed decode failed: {e}"));
            assert_eq!(sniffed, declared, "{label}: sniffed vs declared");

            let by_path = decode_path(&fixture(sample.relative))
                .unwrap_or_else(|e| panic!("{label}: decode_path failed: {e}"));
            assert_eq!(by_path, declared, "{label}: path vs bytes");
        }
    }
}

#[test]
fn table_driven_new_formats_reject_empty_truncated_mismatch_and_oversize() {
    let png_bytes = fixture_bytes("good/png/rgb_3x2.png");
    for contract in &NEW_FORMATS {
        let label = format!("{:?}", contract.kind);
        let first = fixture_bytes(contract.positives[0].relative);

        // 1. Empty bytes, both declared and sniffed.
        expect_decode_err(
            decode_bytes(&[], Some(contract.kind)),
            &format!("{label}: empty declared"),
        );
        expect_decode_err(decode_bytes(&[], None), &format!("{label}: empty sniffed"));

        // 2. Truncated mid-file.
        let half = first.len() / 2;
        expect_decode_err(
            decode_bytes(&first[..half.max(1)], Some(contract.kind)),
            &format!("{label}: truncated half"),
        );

        // 3. Wrong magic / fake content.
        let fake = b"this is definitely not an image payload\n";
        expect_decode_err(
            decode_bytes(fake, Some(contract.kind)),
            &format!("{label}: fake content"),
        );
        expect_decode_err(
            decode_bytes(&png_bytes, Some(contract.kind)),
            &format!("{label}: mismatch PNG content"),
        );

        // 4. Header dimensions above limits must fail with TooLarge before allocation.
        let oversize = fixture_bytes(contract.oversize);
        expect_too_large(
            decode_bytes(&oversize, Some(contract.kind)),
            &format!("{label}: oversize bytes"),
        );
        expect_too_large(
            decode_path(&fixture(contract.oversize)),
            &format!("{label}: oversize path"),
        );
    }
}

#[test]
fn truncated_prefixes_across_new_formats_never_escape_as_panics() {
    for contract in &NEW_FORMATS {
        let bytes = fixture_bytes(contract.positives[0].relative);
        let cuts = [
            1,
            bytes.len() / 4,
            bytes.len() / 2,
            (bytes.len() * 3) / 4,
            bytes.len().saturating_sub(1),
        ];
        for cut in cuts {
            if cut == 0 || cut >= bytes.len() {
                continue;
            }
            let outcome =
                std::panic::catch_unwind(|| decode_bytes(&bytes[..cut], Some(contract.kind)));
            let result = outcome
                .unwrap_or_else(|_| panic!("panic escaped for {:?} at cut {cut}", contract.kind));
            match result {
                Ok(image) => {
                    assert_eq!(image.format, contract.kind);
                    assert_eq!(
                        image.byte_len(),
                        (image.width as usize) * (image.height as usize) * 4
                    );
                }
                Err(ImageError::Decode(_))
                | Err(ImageError::TooLarge(_))
                | Err(ImageError::Unsupported(_)) => {}
                Err(other) => panic!(
                    "unexpected error variant for {:?} at cut {cut}: {other:?}",
                    contract.kind
                ),
            }
        }
    }
}

#[test]
fn heif_remains_unsupported_while_avif_is_sniffed_separately() {
    let heic = fixture_bytes("bad/heic_sample.heic");
    let heif_err = decode_path(&fixture("bad/heic_sample.heic")).expect_err("heic unsupported");
    match heif_err {
        ImageError::Unsupported(message) => {
            assert!(
                message.to_ascii_lowercase().contains("heif"),
                "HEIF error should be readable: {message}"
            );
        }
        other => panic!("expected Unsupported for .heic, got {other:?}"),
    }
    expect_unsupported(
        decode_bytes(&heic, Some(FormatKind::Heif)),
        "declared Heif from heic bytes",
    );
    expect_unsupported(decode_bytes(&heic, None), "sniffed heic bytes");
    expect_unsupported(
        decode_bytes(&[], Some(FormatKind::Heif)),
        "empty declared Heif",
    );
    expect_unsupported(
        decode_path(&fixture("bad/heic_sample.heic")),
        "decode_path heic",
    );
    expect_unsupported(
        decode_path(&fixture("bad/heif_sample.heif")),
        "decode_path heif",
    );

    // HEIC-tagged content declared as AVIF must be a format mismatch, not a decode attempt.
    let err = decode_bytes(&heic, Some(FormatKind::Avif)).unwrap_err();
    assert!(
        matches!(err, ImageError::Decode(_)),
        "heic declared as Avif should be Decode mismatch, got {err:?}"
    );

    // A genuine AVIF sample with .avifs extension resolves through FormatKind::Avif.
    let avif = fixture_bytes("good/avif/pat32_32x24.avif");
    let dir = TempDir::new("avifs");
    let avifs_path = dir.write("sample.avifs", &avif);
    let decoded = decode_path(&avifs_path).expect("decode .avifs");
    assert_eq!(decoded.format, FormatKind::Avif);
    assert_eq!((decoded.width, decoded.height), (32, 24));
}

#[test]
fn dds_supports_only_dxt1_3_5_and_dx10_bc1_3_with_cubemap_first_face() {
    // Unsupported subformats surface as Unsupported, not generic Decode.
    expect_unsupported(
        decode_bytes(
            &fixture_bytes("bad/dds_bc4_unsupported.dds"),
            Some(FormatKind::Dds),
        ),
        "dds BC4 unsupported",
    );
    expect_unsupported(
        decode_bytes(
            &fixture_bytes("bad/dds_uncompressed_unsupported.dds"),
            Some(FormatKind::Dds),
        ),
        "dds uncompressed unsupported",
    );

    // DXT1 solid red.
    let dxt1 = decode_path(&fixture("good/dds/dxt1_4x4.dds")).expect("dxt1");
    assert_eq!((dxt1.width, dxt1.height), (4, 4));
    for (x, y) in [(0, 0), (1, 1), (3, 3)] {
        assert_pixel_close(rgba_at(&dxt1, x, y), [255, 0, 0, 255], 0, "dxt1 red");
    }

    // DXT3 8x8 has the four quadrant colours in block order.
    let dxt3 = decode_path(&fixture("good/dds/dxt3_8x8.dds")).expect("dxt3");
    assert_eq!((dxt3.width, dxt3.height), (8, 8));
    assert_pixel_close(rgba_at(&dxt3, 1, 1), [220, 40, 40, 255], 8, "dxt3 red");
    assert_pixel_close(rgba_at(&dxt3, 5, 1), [40, 200, 60, 255], 8, "dxt3 green");
    assert_pixel_close(rgba_at(&dxt3, 1, 5), [40, 80, 220, 255], 8, "dxt3 blue");
    assert_pixel_close(rgba_at(&dxt3, 5, 5), [240, 210, 30, 255], 8, "dxt3 yellow");

    // DXT5 keeps explicit alpha opaque and decodes the same quadrant colours.
    let dxt5 = decode_path(&fixture("good/dds/dxt5_8x8.dds")).expect("dxt5");
    assert_eq!((dxt5.width, dxt5.height), (8, 8));
    assert_pixel_close(rgba_at(&dxt5, 1, 1), [220, 40, 40, 255], 8, "dxt5 red");
    assert_eq!(rgba_at(&dxt5, 5, 5)[3], 255, "dxt5 alpha");

    // DX10 BC1/BC2/BC3 and cubemap first face.
    let bc1 = decode_path(&fixture("good/dds/dx10_bc1_4x4.dds")).expect("dx10 bc1");
    assert_pixel_close(rgba_at(&bc1, 0, 0), [0, 255, 0, 255], 0, "bc1 green");
    let bc2 = decode_path(&fixture("good/dds/dx10_bc2_4x4.dds")).expect("dx10 bc2");
    assert_pixel_close(rgba_at(&bc2, 0, 0), [0, 0, 255, 255], 0, "bc2 blue");
    let bc3 = decode_path(&fixture("good/dds/dx10_bc3_4x4.dds")).expect("dx10 bc3");
    assert_pixel_close(rgba_at(&bc3, 0, 0), [255, 255, 0, 255], 8, "bc3 yellow");
    let cube = decode_path(&fixture("good/dds/dx10_bc1_cube_4x4.dds")).expect("cubemap face 0");
    assert_eq!((cube.width, cube.height), (4, 4));
    assert_pixel_close(
        rgba_at(&cube, 1, 1),
        [255, 0, 0, 255],
        0,
        "cube first face red",
    );
}

#[test]
fn psd_prechecks_reject_16bit_psb_truncated_missing_and_zip() {
    expect_unsupported(
        decode_bytes(&fixture_bytes("bad/psd_16bit.psd"), Some(FormatKind::Psd)),
        "psd 16-bit unsupported",
    );
    expect_unsupported(
        decode_bytes(
            &fixture_bytes("bad/psb_version2.psd"),
            Some(FormatKind::Psd),
        ),
        "psb version 2 unsupported",
    );
    expect_decode_err(
        decode_bytes(
            &fixture_bytes("bad/psd_truncated.psd"),
            Some(FormatKind::Psd),
        ),
        "psd truncated image data",
    );
    expect_decode_err(
        decode_bytes(
            &fixture_bytes("bad/psd_missing_image_data.psd"),
            Some(FormatKind::Psd),
        ),
        "psd missing image data",
    );
    expect_unsupported(
        decode_bytes(
            &fixture_bytes("bad/psd_zip_unsupported.psd"),
            Some(FormatKind::Psd),
        ),
        "psd zip unsupported",
    );

    // Positive PSD decoding is lossless for raw RGB, raw RGBA, and RLE.
    let rgb = decode_path(&fixture("good/psd/rgb6_3x2.psd")).expect("psd rgb");
    assert_pixels_exact(&rgb, &RGB6);

    let rle = decode_path(&fixture("good/psd/rle_16x16.psd")).expect("psd rle");
    assert_pixel_close(rgba_at(&rle, 2, 2), [220, 40, 40, 255], 0, "psd rle red");
    assert_pixel_close(rgba_at(&rle, 12, 2), [40, 200, 60, 255], 0, "psd rle green");
    assert_pixel_close(rgba_at(&rle, 2, 12), [40, 80, 220, 255], 0, "psd rle blue");
    assert_pixel_close(
        rgba_at(&rle, 12, 12),
        [240, 210, 30, 255],
        0,
        "psd rle yellow",
    );

    let rgba = decode_path(&fixture("good/psd/rgba_8x8.psd")).expect("psd rgba");
    for (x, y) in [(0_u32, 0_u32), (3, 2), (7, 7)] {
        let expected = [
            (x * 32) as u8,
            (y * 32) as u8,
            ((x + y) * 16) as u8,
            (128 + (x % 4) * 32) as u8,
        ];
        assert_pixel_close(rgba_at(&rgba, x, y), expected, 0, "psd rgba pixel");
    }
}

#[test]
fn svg_renders_expected_pixels_and_blocks_external_and_data_images() {
    let rect = decode_path(&fixture("good/svg/rect_16x12.svg")).expect("svg rect");
    assert_eq!((rect.width, rect.height), (16, 12));
    assert_pixel_close(rgba_at(&rect, 0, 0), [255, 0, 0, 255], 0, "svg rect corner");
    assert_pixel_close(rgba_at(&rect, 15, 11), [255, 0, 0, 255], 0, "svg rect far");

    let viewbox = decode_path(&fixture("good/svg/viewbox_24x16.svg")).expect("svg viewbox");
    assert_eq!((viewbox.width, viewbox.height), (24, 16));
    assert_pixel_close(
        rgba_at(&viewbox, 10, 8),
        [0, 255, 0, 255],
        0,
        "svg viewbox green",
    );

    let circle = decode_path(&fixture("good/svg/circle_20x20.svg")).expect("svg circle");
    assert_eq!((circle.width, circle.height), (20, 20));
    assert_pixel_close(
        rgba_at(&circle, 0, 0),
        [0, 0, 255, 255],
        0,
        "svg circle corner blue",
    );
    assert_pixel_close(
        rgba_at(&circle, 10, 10),
        [255, 255, 0, 255],
        0,
        "svg circle center yellow",
    );

    // External references must never be resolved (custom resolvers return None).
    let dir = TempDir::new("svg_external");
    let secret = dir.path.join("secret_blue.png");
    let mut png_out = std::io::Cursor::new(Vec::new());
    let blue = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        8,
        8,
        image::Rgba([0, 0, 255, 255]),
    ));
    blue.write_to(&mut png_out, image::ImageFormat::Png)
        .expect("encode blue PNG");
    let png_bytes = png_out.into_inner();
    std::fs::write(&secret, &png_bytes).expect("write blue PNG");
    let href = secret.to_string_lossy().replace('\\', "/");
    let svg_external = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8" viewBox="0 0 8 8"><rect width="8" height="8" fill="#ff0000"/><image xlink:href="{href}" width="8" height="8"/></svg>"##
    );
    let external = decode_bytes(svg_external.as_bytes(), Some(FormatKind::Svg))
        .expect("external image ref ignored");
    assert_pixel_close(
        rgba_at(&external, 4, 4),
        [255, 0, 0, 255],
        0,
        "external SVG ignored",
    );

    let data_uri = encode_base64(&png_bytes);
    let svg_data = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" viewBox="0 0 8 8"><rect width="8" height="8" fill="#ff0000"/><image href="data:image/png;base64,{data_uri}" width="8" height="8"/></svg>"##
    );
    let embedded =
        decode_bytes(svg_data.as_bytes(), Some(FormatKind::Svg)).expect("data URI image ignored");
    assert_pixel_close(
        rgba_at(&embedded, 4, 4),
        [255, 0, 0, 255],
        0,
        "data URI SVG ignored",
    );

    // Excessive nesting is rejected through the reduced max_depth.
    expect_decode_err(
        decode_bytes(
            &fixture_bytes("bad/svg_deep_nested.svg"),
            Some(FormatKind::Svg),
        ),
        "deeply nested SVG rejected",
    );
    expect_too_large(
        decode_bytes(
            &fixture_bytes("bad/svg_huge_viewbox.svg"),
            Some(FormatKind::Svg),
        ),
        "huge SVG viewBox rejected before pixmap allocation",
    );
}

#[test]
fn hdr_exr_jxl_jp2_pcx_avif_pixel_smoke() {
    // HDR: SDR tone-mapped preview keeps the six source hues dominant.
    let hdr = decode_path(&fixture("good/hdr/rgb6_3x2.hdr")).expect("hdr");
    let red = rgba_at(&hdr, 0, 0);
    assert!(
        red[0] > 180 && red[1] < 40 && red[2] < 40 && red[3] == 255,
        "hdr red: {red:?}"
    );
    let green = rgba_at(&hdr, 1, 0);
    assert!(
        green[1] > 180 && green[0] < 40 && green[2] < 40,
        "hdr green: {green:?}"
    );
    let blue = rgba_at(&hdr, 2, 0);
    assert!(
        blue[2] > 180 && blue[0] < 40 && blue[1] < 40,
        "hdr blue: {blue:?}"
    );

    // EXR: non-RGB (Y-only) must fail cleanly rather than decode wrong channels.
    expect_decode_err(
        decode_bytes(&fixture_bytes("bad/exr_non_rgb.exr"), Some(FormatKind::Exr)),
        "exr non-RGB header",
    );
    let deep_exr = decode_bytes(
        &fixture_bytes("bad/exr_deep_flag.exr"),
        Some(FormatKind::Exr),
    );
    match deep_exr {
        Err(ImageError::Decode(_)) | Err(ImageError::Unsupported(_)) => {}
        other => panic!("deep-flagged EXR must be rejected: {other:?}"),
    }
    let exr = decode_path(&fixture("good/exr/rgb6_3x2.exr")).expect("exr rgb");
    let exr_red = rgba_at(&exr, 0, 0);
    assert!(
        exr_red[0] > 180 && exr_red[1] < 40 && exr_red[2] < 40 && exr_red[3] == 255,
        "exr red: {exr_red:?}"
    );

    // JXL lossless: colours preserved within rounding.
    let jxl = decode_path(&fixture("good/jxl/rgb6_3x2.jxl")).expect("jxl");
    for (index, expected) in RGB6.iter().enumerate() {
        let x = (index % 3) as u32;
        let y = (index / 3) as u32;
        assert_pixel_close(rgba_at(&jxl, x, y), *expected, 4, "jxl lossless pixel");
    }
    let jxl_alpha = decode_path(&fixture("good/jxl/quad16_16x16.jxl")).expect("jxl alpha");
    assert_eq!(rgba_at(&jxl_alpha, 12, 12)[3], 180, "jxl alpha preserved");

    // JPEG 2000: gray sample stays grayscale; RGB dims/alpha valid.
    let gray_jp2 = decode_path(&fixture("good/jp2/gray8_8x8.jp2")).expect("jp2 gray");
    let px = rgba_at(&gray_jp2, 3, 4);
    assert!(
        px[0] == px[1] && px[1] == px[2] && px[3] == 255,
        "jp2 gray pixel: {px:?}"
    );
    let pat_jp2 = decode_path(&fixture("good/jp2/pat32_32x24.jp2")).expect("jp2 pat");
    assert_eq!((pat_jp2.width, pat_jp2.height), (32, 24));
    assert!(
        pat_jp2
            .as_rgba8()
            .expect("jp2 RGBA8")
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] == 255)
    );

    // PCX: 8-bit 3-plane RGB decodes losslessly to RGB6.
    let pcx = decode_path(&fixture("good/pcx/rgb6_3x2.pcx")).expect("pcx");
    assert_pixels_exact(&pcx, &RGB6);
    expect_unsupported(
        decode_bytes(
            &fixture_bytes("bad/pcx_paletted_unsupported.pcx"),
            Some(FormatKind::Pcx),
        ),
        "pcx paletted unsupported",
    );
    expect_unsupported(
        decode_bytes(
            &fixture_bytes("bad/pcx_1bit_unsupported.pcx"),
            Some(FormatKind::Pcx),
        ),
        "pcx 1-bit unsupported",
    );

    // AVIF: lossy decode yields opaque varied pixels.
    let avif = decode_path(&fixture("good/avif/pat32_32x24.avif")).expect("avif");
    assert_eq!((avif.width, avif.height), (32, 24));
    assert!(
        avif.as_rgba8()
            .expect("avif RGBA8")
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 255),
        "avif alpha opaque"
    );
    let mut first = [0u8; 4];
    first.copy_from_slice(&avif.as_rgba8().expect("avif RGBA8")[0..4]);
    assert!(
        avif.as_rgba8()
            .expect("avif RGBA8")
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| *p != first),
        "avif lossy output should contain varied pixels"
    );
}

fn push_bits(bits: &mut Vec<u8>, value: u32, count: usize) {
    for shift in (0..count).rev() {
        bits.push(((value >> shift) & 1) as u8);
    }
}

fn build_psd_with_sections(
    color_mode: &[u8],
    image_resources: &[u8],
    layer_and_mask: &[u8],
    image_data: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"8BPS");
    out.extend_from_slice(&1u16.to_be_bytes()); // version 1
    out.extend_from_slice(&[0u8; 6]); // reserved
    out.extend_from_slice(&3u16.to_be_bytes()); // channels: RGB
    out.extend_from_slice(&1u32.to_be_bytes()); // height: 1
    out.extend_from_slice(&1u32.to_be_bytes()); // width: 1
    out.extend_from_slice(&8u16.to_be_bytes()); // depth: 8-bit
    out.extend_from_slice(&3u16.to_be_bytes()); // color mode: RGB
    out.extend_from_slice(&(color_mode.len() as u32).to_be_bytes());
    out.extend_from_slice(color_mode);
    out.extend_from_slice(&(image_resources.len() as u32).to_be_bytes());
    out.extend_from_slice(image_resources);
    out.extend_from_slice(&(layer_and_mask.len() as u32).to_be_bytes());
    out.extend_from_slice(layer_and_mask);
    out.extend_from_slice(image_data);
    out
}

fn wrap_psd_slice_resource(payload: &[u8]) -> Vec<u8> {
    let mut res = Vec::new();
    res.extend_from_slice(b"8BIM");
    res.extend_from_slice(&1050u16.to_be_bytes()); // slices resource block
    res.extend_from_slice(&[0u8; 2]); // empty pascal name + even padding
    res.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    res.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        res.push(0);
    }
    res
}

#[test]
fn psd_sanitizes_malicious_image_resources_and_layer_sections() {
    let raw_1x1 = [0u8, 0, 12, 34, 56]; // compression=0 (raw), RGB=(12,34,56)

    // Vector 1 (R1 P0-1, byte-aligned for psd 0.3.5 `read_key_length`):
    // rid=1050 slices descriptor claiming 0x2000_0000 fields (24-byte payload).
    // Without sanitization, `psd 0.3.5` calls `HashMap::with_capacity(536_870_912)` and aborts.
    let mut huge_fields = Vec::new();
    huge_fields.extend_from_slice(&7u32.to_be_bytes()); // slice version 7
    huge_fields.extend_from_slice(&16u32.to_be_bytes()); // descriptor version 16
    huge_fields.extend_from_slice(&0u32.to_be_bytes()); // empty unicode name
    huge_fields.extend_from_slice(&0u32.to_be_bytes()); // class id key len = 0 (inline 4B)
    huge_fields.extend_from_slice(b"TEST"); // inline class id
    huge_fields.extend_from_slice(&0x2000_0000u32.to_be_bytes()); // malicious field count
    let psd_huge_alloc =
        build_psd_with_sections(&[], &wrap_psd_slice_resource(&huge_fields), &[], &raw_1x1);
    let decoded = decode_bytes(&psd_huge_alloc, Some(FormatKind::Psd))
        .expect("sanitized PSD must decode without rid=1050 alloc abort");
    assert_eq!((decoded.width, decoded.height), (1, 1));
    assert_eq!(rgba_at(&decoded, 0, 0), [12, 34, 56, 255]);

    // Vector 2 (R1 P0-1, byte-aligned): deeply nested Objc descriptors inside rid=1050.
    let mut nested = Vec::new();
    nested.extend_from_slice(&7u32.to_be_bytes());
    nested.extend_from_slice(&16u32.to_be_bytes());
    for _ in 0..512 {
        nested.extend_from_slice(&0u32.to_be_bytes()); // unicode name len
        nested.extend_from_slice(&0u32.to_be_bytes()); // class id key len = 0 (inline 4B)
        nested.extend_from_slice(b"CLID"); // inline class id
        nested.extend_from_slice(&1u32.to_be_bytes()); // 1 field
        nested.extend_from_slice(&0u32.to_be_bytes()); // field key len = 0 (inline 4B)
        nested.extend_from_slice(b"K000"); // inline field key
        nested.extend_from_slice(b"Objc"); // recursive descriptor
    }
    nested.extend_from_slice(&0u32.to_be_bytes()); // terminator unicode name len
    nested.extend_from_slice(&0u32.to_be_bytes()); // terminator class id key len = 0
    nested.extend_from_slice(b"CLID"); // terminator inline class id
    nested.extend_from_slice(&0u32.to_be_bytes()); // 0 fields
    let psd_deep = build_psd_with_sections(&[], &wrap_psd_slice_resource(&nested), &[], &raw_1x1);
    let decoded = decode_bytes(&psd_deep, Some(FormatKind::Psd))
        .expect("sanitized PSD must decode without rid=1050 recursion abort");
    assert_eq!(rgba_at(&decoded, 0, 0), [12, 34, 56, 255]);

    // Vector 3: malformed layer-and-mask section (triggers underflow panic in psd 0.3.5 if parsed).
    let bad_layers = [0u8, 0, 0, 10, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    let psd_layers = build_psd_with_sections(&[], &[], &bad_layers, &raw_1x1);
    let decoded = decode_bytes(&psd_layers, Some(FormatKind::Psd))
        .expect("sanitized PSD must ignore malformed layer section");
    assert_eq!(rgba_at(&decoded, 0, 0), [12, 34, 56, 255]);
}

#[test]
fn avif_rejects_forged_small_ispe_with_oversized_av1_sequence_header() {
    // Start from a valid 3x2 AVIF container, forge `ispe` down to 2x2, and overwrite the `mdat`
    // payload with a minimal reduced-still AV1 Sequence Header OBU declaring 20000x2.
    let mut bytes = fixture_bytes("good/avif/rgb6_3x2.avif");
    let ispe_pos = bytes
        .windows(4)
        .position(|w| w == b"ispe")
        .expect("ispe box present");
    bytes[ispe_pos + 8..ispe_pos + 12].copy_from_slice(&2u32.to_be_bytes());
    bytes[ispe_pos + 12..ispe_pos + 16].copy_from_slice(&2u32.to_be_bytes());

    let mdat_pos = bytes
        .windows(4)
        .position(|w| w == b"mdat")
        .expect("mdat box present");
    let mdat_size =
        u32::from_be_bytes(bytes[mdat_pos - 4..mdat_pos].try_into().expect("mdat size")) as usize;
    let payload_start = mdat_pos + 4;
    let payload_end = mdat_pos - 4 + mdat_size;

    let mut bits = Vec::new();
    push_bits(&mut bits, 0, 3); // seq_profile = 0
    push_bits(&mut bits, 1, 1); // still_picture = 1
    push_bits(&mut bits, 1, 1); // reduced_still_picture_header = 1
    push_bits(&mut bits, 0, 5); // seq_level_idx = 0
    push_bits(&mut bits, 14, 4); // frame_width_bits_minus_1 = 14 (15 bits)
    push_bits(&mut bits, 1, 4); // frame_height_bits_minus_1 = 1 (2 bits)
    push_bits(&mut bits, 19_999, 15); // max_frame_width = 20000
    push_bits(&mut bits, 1, 2); // max_frame_height = 2
    while !bits.len().is_multiple_of(8) {
        bits.push(0);
    }
    let mut obu_payload = Vec::new();
    for chunk in bits.chunks(8) {
        let mut byte = 0u8;
        for &bit in chunk {
            byte = (byte << 1) | bit;
        }
        obu_payload.push(byte);
    }
    // Pad the sequence header OBU payload so it fills the existing mdat extent cleanly
    // without leaving trailing zero bytes that parse as invalid unframed OBUs.
    let target_payload_len = (payload_end - payload_start) - 2;
    obu_payload.resize(target_payload_len, 0);

    let mut mdat_payload = vec![0x0A, obu_payload.len() as u8]; // OBU_SEQUENCE_HEADER + size
    mdat_payload.extend_from_slice(&obu_payload);
    assert_eq!(
        mdat_payload.len(),
        payload_end - payload_start,
        "OBU fills existing mdat extent"
    );
    bytes[payload_start..payload_end].copy_from_slice(&mdat_payload);

    match decode_bytes(&bytes, Some(FormatKind::Avif)) {
        Err(ImageError::TooLarge(message)) => {
            assert!(
                message.contains("primary AV1 stream"),
                "expected primary AV1 stream limit error, got: {message}"
            );
        }
        other => panic!("expected TooLarge for forged ispe AVIF, got {other:?}"),
    }
}
