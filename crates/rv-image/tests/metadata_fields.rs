// SPDX-License-Identifier: GPL-3.0-only
//! Extended metadata extraction coverage: the 11 new EXIF/header fields and
//! header-only dimension probing for the E-2A formats.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use common::*;
use rv_core::MetadataExtractor;
use rv_image::{ExifMetadataExtractor, FormatKind};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rv_image_meta_ext_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&path).unwrap_or_else(|e| panic!("create temp dir: {e}"));
        Self { path }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("write temp file: {e}"));
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[derive(Clone)]
enum ExifValue {
    Ascii(String),
    Short(u16),
    Long(u32),
    Rational(u32, u32),
}

struct ExifEntry {
    tag: u16,
    value: ExifValue,
}

fn build_ifd_bytes(entries: &[ExifEntry], data_start: usize, data: &mut Vec<u8>) -> Vec<u8> {
    let mut sorted: Vec<&ExifEntry> = entries.iter().collect();
    sorted.sort_by_key(|entry| entry.tag);
    let mut out = Vec::with_capacity(2 + sorted.len() * 12 + 4);
    out.extend_from_slice(&(sorted.len() as u16).to_le_bytes());
    for entry in sorted {
        let (typ, count, raw): (u16, u32, Vec<u8>) = match &entry.value {
            ExifValue::Ascii(text) => {
                let mut bytes = text.as_bytes().to_vec();
                bytes.push(0);
                (2, bytes.len() as u32, bytes)
            }
            ExifValue::Short(value) => (3, 1, value.to_le_bytes().to_vec()),
            ExifValue::Long(value) => (4, 1, value.to_le_bytes().to_vec()),
            ExifValue::Rational(num, den) => {
                let mut bytes = num.to_le_bytes().to_vec();
                bytes.extend_from_slice(&den.to_le_bytes());
                (5, 1, bytes)
            }
        };
        out.extend_from_slice(&entry.tag.to_le_bytes());
        out.extend_from_slice(&typ.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        if raw.len() <= 4 {
            let mut inline = [0u8; 4];
            inline[..raw.len()].copy_from_slice(&raw);
            out.extend_from_slice(&inline);
        } else {
            let offset = (data_start + data.len()) as u32;
            data.extend_from_slice(&raw);
            out.extend_from_slice(&offset.to_le_bytes());
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

fn build_extended_exif_tiff() -> Vec<u8> {
    let exif_entries = vec![
        ExifEntry {
            tag: 0x829A,
            value: ExifValue::Rational(1, 125),
        },
        ExifEntry {
            tag: 0x829D,
            value: ExifValue::Rational(28, 10),
        },
        ExifEntry {
            tag: 0x8822,
            value: ExifValue::Short(3),
        },
        ExifEntry {
            tag: 0x8827,
            value: ExifValue::Short(400),
        },
        ExifEntry {
            tag: 0x9003,
            value: ExifValue::Ascii("2026:12:17 15:00:00".to_owned()),
        },
        ExifEntry {
            tag: 0x9207,
            value: ExifValue::Short(5),
        },
        ExifEntry {
            tag: 0x9209,
            value: ExifValue::Short(0x10),
        },
        ExifEntry {
            tag: 0x920A,
            value: ExifValue::Rational(50, 1),
        },
        ExifEntry {
            tag: 0xA001,
            value: ExifValue::Short(1),
        },
        ExifEntry {
            tag: 0xA403,
            value: ExifValue::Short(0),
        },
        ExifEntry {
            tag: 0xA434,
            value: ExifValue::Ascii("RF 24-70mm F2.8 L IS USM".to_owned()),
        },
    ];

    let mut ifd0_entries = vec![
        ExifEntry {
            tag: 0x010F,
            value: ExifValue::Ascii("TestCam".to_owned()),
        },
        ExifEntry {
            tag: 0x0110,
            value: ExifValue::Ascii("RV-X1".to_owned()),
        },
        ExifEntry {
            tag: 0x0112,
            value: ExifValue::Short(6),
        },
        ExifEntry {
            tag: 0x0131,
            value: ExifValue::Ascii("RookieViewTest".to_owned()),
        },
        ExifEntry {
            tag: 0x013B,
            value: ExifValue::Ascii("Jane Doe".to_owned()),
        },
        ExifEntry {
            tag: 0x8298,
            value: ExifValue::Ascii("Copyright 2026 Jane Doe".to_owned()),
        },
    ];

    let ifd0_count = ifd0_entries.len() + 1;
    let ifd0_len = 2 + ifd0_count * 12 + 4;
    let exif_ifd_offset = 8 + ifd0_len;
    ifd0_entries.push(ExifEntry {
        tag: 0x8769,
        value: ExifValue::Long(exif_ifd_offset as u32),
    });
    let exif_ifd_len = 2 + exif_entries.len() * 12 + 4;
    let data_start = exif_ifd_offset + exif_ifd_len;

    let mut data = Vec::new();
    let ifd0 = build_ifd_bytes(&ifd0_entries, data_start, &mut data);
    let exif_ifd = build_ifd_bytes(&exif_entries, data_start, &mut data);

    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&ifd0);
    assert_eq!(tiff.len(), exif_ifd_offset);
    tiff.extend_from_slice(&exif_ifd);
    tiff.extend_from_slice(&data);
    tiff
}

fn build_jpeg_with_extended_exif() -> Vec<u8> {
    let img =
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(3, 2, image::Rgb([12, 34, 56])));
    let mut jpeg = std::io::Cursor::new(Vec::new());
    img.write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap_or_else(|error| panic!("encode jpeg: {error}"));
    let raw = jpeg.into_inner();
    let tiff = build_extended_exif_tiff();
    let app1_len = (2 + 6 + tiff.len()) as u16;
    let mut out = Vec::with_capacity(raw.len() + app1_len as usize + 2);
    out.extend_from_slice(&[0xFF, 0xD8]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&app1_len.to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out.extend_from_slice(&raw[2..]);
    out
}

#[test]
fn metadata_extracts_extended_exif_fields_and_pixel_hints() {
    let dir = TempDir::new("extended_exif");
    let bytes = build_jpeg_with_extended_exif();
    let path = dir.write("extended.jpg", &bytes);

    let meta = ExifMetadataExtractor
        .extract(&path)
        .expect("extract metadata");
    assert_eq!(meta.format, Some(FormatKind::Jpeg));
    assert_eq!((meta.width, meta.height), (Some(3), Some(2)));
    assert_eq!(meta.camera_make.as_deref(), Some("TestCam"));
    assert_eq!(meta.camera_model.as_deref(), Some("RV-X1"));
    assert_eq!(meta.software.as_deref(), Some("RookieViewTest"));
    assert_eq!(meta.taken_at.as_deref(), Some("2026-12-17 15:00:00"));
    assert_eq!(meta.exposure_time.as_deref(), Some("1/125 s"));
    assert_eq!(meta.f_number.as_deref(), Some("f/2.8"));
    assert_eq!(meta.iso, Some(400));
    assert_eq!(meta.focal_length.as_deref(), Some("50 mm"));

    assert_eq!(meta.artist.as_deref(), Some("Jane Doe"));
    assert_eq!(meta.copyright.as_deref(), Some("Copyright 2026 Jane Doe"));
    assert_eq!(meta.lens_model.as_deref(), Some("RF 24-70mm F2.8 L IS USM"));
    assert_eq!(meta.exposure_program.as_deref(), Some("Aperture priority"));
    assert_eq!(meta.metering_mode.as_deref(), Some("Multi-segment"));
    assert_eq!(meta.flash.as_deref(), Some("Off, compulsory"));
    assert_eq!(meta.white_balance.as_deref(), Some("Auto"));
    assert_eq!(meta.color_space.as_deref(), Some("sRGB"));
    assert_eq!(meta.orientation, Some(6));
    assert_eq!(meta.bit_depth, Some(8));
    assert_eq!(meta.pixel_format.as_deref(), Some("RGB"));
}

struct HeaderCase {
    relative: &'static str,
    format: FormatKind,
    dims: Option<(u32, u32)>,
    bit_depth: Option<u32>,
    pixel_format: Option<&'static str>,
}

const HEADER_CASES: &[HeaderCase] = &[
    HeaderCase {
        relative: "good/hdr/rgb6_3x2.hdr",
        format: FormatKind::Hdr,
        dims: Some((3, 2)),
        bit_depth: Some(32),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/exr/rgb6_3x2.exr",
        format: FormatKind::Exr,
        dims: Some((3, 2)),
        bit_depth: Some(32),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/dds/dxt1_4x4.dds",
        format: FormatKind::Dds,
        dims: Some((4, 4)),
        bit_depth: None,
        pixel_format: Some("DXT1"),
    },
    HeaderCase {
        relative: "good/dds/dx10_bc1_4x4.dds",
        format: FormatKind::Dds,
        dims: Some((4, 4)),
        bit_depth: None,
        pixel_format: Some("BC1"),
    },
    HeaderCase {
        relative: "good/jxl/rgb6_3x2.jxl",
        format: FormatKind::Jxl,
        dims: Some((3, 2)),
        bit_depth: Some(8),
        pixel_format: Some("RGBA"),
    },
    HeaderCase {
        relative: "good/jxl/quad16_16x16.jxl",
        format: FormatKind::Jxl,
        dims: Some((16, 16)),
        bit_depth: Some(8),
        pixel_format: Some("RGBA"),
    },
    HeaderCase {
        relative: "good/psd/rgb6_3x2.psd",
        format: FormatKind::Psd,
        dims: Some((3, 2)),
        bit_depth: Some(8),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/psd/rgba_8x8.psd",
        format: FormatKind::Psd,
        dims: Some((8, 8)),
        bit_depth: Some(8),
        pixel_format: Some("RGBA"),
    },
    HeaderCase {
        relative: "good/psd/rle_16x16.psd",
        format: FormatKind::Psd,
        dims: Some((16, 16)),
        bit_depth: Some(8),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/svg/rect_16x12.svg",
        format: FormatKind::Svg,
        dims: Some((16, 12)),
        bit_depth: None,
        pixel_format: None,
    },
    HeaderCase {
        relative: "good/svg/viewbox_24x16.svg",
        format: FormatKind::Svg,
        dims: Some((24, 16)),
        bit_depth: None,
        pixel_format: None,
    },
    HeaderCase {
        relative: "good/jp2/rgb6_3x2.jp2",
        format: FormatKind::Jp2,
        dims: Some((3, 2)),
        bit_depth: Some(8),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/jp2/gray8_8x8.jp2",
        format: FormatKind::Jp2,
        dims: Some((8, 8)),
        bit_depth: Some(8),
        pixel_format: Some("Gray"),
    },
    HeaderCase {
        relative: "good/jp2/codestream_32x24.j2k",
        format: FormatKind::Jp2,
        dims: Some((32, 24)),
        bit_depth: Some(8),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/pcx/rgb6_3x2.pcx",
        format: FormatKind::Pcx,
        dims: Some((3, 2)),
        bit_depth: Some(8),
        pixel_format: Some("RGB"),
    },
    HeaderCase {
        relative: "good/avif/pat32_32x24.avif",
        format: FormatKind::Avif,
        dims: Some((32, 24)),
        bit_depth: None,
        pixel_format: None,
    },
];

#[test]
fn metadata_probes_header_dimensions_and_pixel_hints_for_new_formats() {
    for case in HEADER_CASES {
        let meta = ExifMetadataExtractor
            .extract(&fixture(case.relative))
            .unwrap_or_else(|e| panic!("{}: extract failed: {e}", case.relative));
        assert_eq!(meta.format, Some(case.format), "{}: format", case.relative);
        assert_eq!(
            (meta.width, meta.height),
            match case.dims {
                Some((w, h)) => (Some(w), Some(h)),
                None => (None, None),
            },
            "{}: dimensions",
            case.relative
        );
        assert_eq!(
            meta.bit_depth, case.bit_depth,
            "{}: bit_depth",
            case.relative
        );
        assert_eq!(
            meta.pixel_format.as_deref(),
            case.pixel_format,
            "{}: pixel_format",
            case.relative
        );
    }
}

#[test]
fn metadata_handles_heif_and_malformed_new_formats_without_panicking() {
    let heic = ExifMetadataExtractor
        .extract(&fixture("bad/heic_sample.heic"))
        .expect("heic metadata");
    assert_eq!(heic.format, Some(FormatKind::Heif));
    assert_eq!((heic.width, heic.height), (None, None));

    for relative in [
        "bad/exr_non_rgb.exr",
        "bad/psd_16bit.psd",
        "bad/psd_truncated.psd",
        "bad/svg_deep_nested.svg",
        "bad/svg_huge_viewbox.svg",
        "bad/jp2_oversize_20000x2.j2k",
        "bad/pcx_1bit_unsupported.pcx",
    ] {
        let meta = ExifMetadataExtractor
            .extract(&fixture(relative))
            .unwrap_or_else(|e| panic!("{relative}: extract should tolerate bad data, got {e}"));
        assert_eq!(
            meta.file_name,
            fixture(relative)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        );
    }
}

#[test]
fn metadata_sniff_prefers_tga_footer_over_pcx_weak_magic() {
    let dir = TempDir::new("sniff_tga_over_pcx");
    let mut tga = vec![0x0A, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00];
    tga.extend_from_slice(b"TRUEVISION-XFILE.\0");
    let path = dir.write("weak_magic.bin", &tga);
    let meta = ExifMetadataExtractor
        .extract(&path)
        .expect("extract weak-magic TGA");
    assert_eq!(meta.format, Some(FormatKind::Tga));
}

#[test]
fn metadata_sniff_reads_long_svg_prefix_and_probes_root_dimensions() {
    let dir = TempDir::new("sniff_long_svg");
    let mut svg = " ".repeat(200).into_bytes();
    svg.extend_from_slice(br#"<svg width="37" height="19"></svg>"#);
    let path = dir.write("sniffed_svg.bin", &svg);
    let meta = ExifMetadataExtractor
        .extract(&path)
        .expect("extract long-prefix SVG");
    assert_eq!(meta.format, Some(FormatKind::Svg));
    assert_eq!((meta.width, meta.height), (Some(37), Some(19)));
}
