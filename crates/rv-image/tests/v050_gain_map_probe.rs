// SPDX-License-Identifier: GPL-3.0-only
//! v0.5.0 Wave 2B tests: pure-Rust Ultra HDR JPEG / ISO 21496-1 Gain Map prober.

use std::io::Cursor;

use rv_core::{FormatKind, GainMapStandard, MetadataExtractor};
use rv_image::gain_map::{MAX_XMP_BYTES, probe_jpeg_gain_map};
use rv_image::{ExifMetadataExtractor, decode_bytes, decode_path};

fn make_base_jpeg(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(width, height, image::Rgb(rgb));
    let mut buf = Cursor::new(Vec::new());
    if let Err(err) =
        image::DynamicImage::ImageRgb8(img).write_to(&mut buf, image::ImageFormat::Jpeg)
    {
        panic!("encode base JPEG: {err}");
    }
    buf.into_inner()
}

fn app_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let Ok(seg_len) = u16::try_from(payload.len() + 2) else {
        panic!("segment fits u16");
    };
    let mut seg = Vec::with_capacity(payload.len() + 4);
    seg.extend_from_slice(&[0xff, marker]);
    seg.extend_from_slice(&seg_len.to_be_bytes());
    seg.extend_from_slice(payload);
    seg
}

fn xmp_segment(xml: &str) -> Vec<u8> {
    let mut payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    payload.extend_from_slice(xml.as_bytes());
    app_segment(0xe1, &payload)
}

fn iso_version_only_segment() -> Vec<u8> {
    let mut payload = b"urn:iso:std:iso:ts:21496:-1\0".to_vec();
    payload.extend_from_slice(&0u16.to_be_bytes()); // min_version
    payload.extend_from_slice(&0u16.to_be_bytes()); // writer_version
    app_segment(0xe2, &payload)
}

struct IsoFixture<'a> {
    is_multichannel: bool,
    base_headroom: (u32, u32),
    alt_headroom: (u32, u32),
    gain_map_max: &'a [(i32, u32)],
    gamma: (u32, u32),
}

fn iso_full_segment(spec: IsoFixture<'_>) -> Vec<u8> {
    let mut payload = b"urn:iso:std:iso:ts:21496:-1\0".to_vec();
    payload.extend_from_slice(&0u16.to_be_bytes()); // min_version
    payload.extend_from_slice(&0u16.to_be_bytes()); // writer_version
    payload.push(if spec.is_multichannel { 0x80 } else { 0x00 });
    payload.extend_from_slice(&spec.base_headroom.0.to_be_bytes());
    payload.extend_from_slice(&spec.base_headroom.1.to_be_bytes());
    payload.extend_from_slice(&spec.alt_headroom.0.to_be_bytes());
    payload.extend_from_slice(&spec.alt_headroom.1.to_be_bytes());
    let channels = if spec.is_multichannel { 3 } else { 1 };
    for ch in 0..channels {
        let gm_max = spec.gain_map_max[ch.min(spec.gain_map_max.len() - 1)];
        payload.extend_from_slice(&0i32.to_be_bytes()); // gain_map_min_n
        payload.extend_from_slice(&1u32.to_be_bytes()); // gain_map_min_d
        payload.extend_from_slice(&gm_max.0.to_be_bytes());
        payload.extend_from_slice(&gm_max.1.to_be_bytes());
        payload.extend_from_slice(&spec.gamma.0.to_be_bytes());
        payload.extend_from_slice(&spec.gamma.1.to_be_bytes());
        payload.extend_from_slice(&0i32.to_be_bytes()); // base_offset_n
        payload.extend_from_slice(&1u32.to_be_bytes()); // base_offset_d
        payload.extend_from_slice(&0i32.to_be_bytes()); // alt_offset_n
        payload.extend_from_slice(&1u32.to_be_bytes()); // alt_offset_d
    }
    app_segment(0xe2, &payload)
}

fn insert_after_soi(jpeg: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
    let mut out = Vec::with_capacity(jpeg.len() + 1024);
    out.extend_from_slice(&jpeg[..2]);
    for seg in segments {
        out.extend_from_slice(seg);
    }
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn build_mpf_segment(secondary_offset_from_tiff: u32, secondary_size: u32) -> Vec<u8> {
    // Little-endian TIFF MPF header (8 bytes) + IFD (2 + 3*12 + 4 = 42 bytes) + MPEntry (32 bytes)
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD offset
    tiff.extend_from_slice(&3u16.to_le_bytes()); // 3 entries

    // Tag 0xB000: MPFVersion ("0100")
    tiff.extend_from_slice(&0xb000u16.to_le_bytes());
    tiff.extend_from_slice(&7u16.to_le_bytes());
    tiff.extend_from_slice(&4u32.to_le_bytes());
    tiff.extend_from_slice(b"0100");

    // Tag 0xB001: NumberOfImages (2)
    tiff.extend_from_slice(&0xb001u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&2u32.to_le_bytes());

    // Tag 0xB002: MPEntry (32 bytes at offset 50)
    let entry_offset = 8u32 + 2 + 3 * 12 + 4;
    tiff.extend_from_slice(&0xb002u16.to_le_bytes());
    tiff.extend_from_slice(&7u16.to_le_bytes());
    tiff.extend_from_slice(&32u32.to_le_bytes());
    tiff.extend_from_slice(&entry_offset.to_le_bytes());

    tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0

    // Entry 0 (Primary image)
    tiff.extend_from_slice(&0x0003_0000u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    // Entry 1 (Secondary image)
    tiff.extend_from_slice(&0x0000_0000u32.to_le_bytes());
    tiff.extend_from_slice(&secondary_size.to_le_bytes());
    tiff.extend_from_slice(&secondary_offset_from_tiff.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    let mut payload = b"MPF\0".to_vec();
    payload.extend_from_slice(&tiff);
    app_segment(0xe2, &payload)
}

fn assemble_mpf_container(
    primary_segments: &[Vec<u8>],
    secondary: &[u8],
    override_offset: Option<u32>,
    override_size: Option<u32>,
) -> Vec<u8> {
    let base = make_base_jpeg(8, 8, [64, 128, 192]);
    let placeholder_mpf = build_mpf_segment(0, 0);
    let mut segs = primary_segments.to_vec();
    segs.push(placeholder_mpf);

    let mut primary = insert_after_soi(&base, &segs);
    let tiff_marker = b"MPF\0II";
    let Some(marker_pos) = primary
        .windows(tiff_marker.len())
        .position(|w| w == tiff_marker)
    else {
        panic!("MPF marker present");
    };
    let tiff_pos = marker_pos + 4;
    let primary_len = primary.len();
    let offset = override_offset.unwrap_or_else(|| {
        let Ok(v) = u32::try_from(primary_len - tiff_pos) else {
            panic!("offset fits u32");
        };
        v
    });
    let size = override_size.unwrap_or_else(|| {
        let Ok(v) = u32::try_from(secondary.len()) else {
            panic!("size fits u32");
        };
        v
    });

    let real_mpf = build_mpf_segment(offset, size);
    let mpf_start = tiff_pos - 8;
    primary[mpf_start..mpf_start + real_mpf.len()].copy_from_slice(&real_mpf);
    primary.extend_from_slice(secondary);
    primary
}

fn assert_close(actual: Option<f32>, expected: f32) {
    let Some(val) = actual else {
        panic!("expected Some(f32), got None (expected {expected})");
    };
    assert!(
        (val - expected).abs() < 1e-4,
        "expected {expected}, got {val}"
    );
}

#[test]
fn plain_sdr_jpeg_has_no_gain_map() {
    let base = make_base_jpeg(8, 8, [10, 20, 30]);
    assert_eq!(probe_jpeg_gain_map(&base), None);
    let decoded = decode_bytes(&base, Some(FormatKind::Jpeg)).expect("decode SDR JPEG");
    assert_eq!(decoded.color.gain_map, None);
}

#[test]
fn ultra_hdr_xmp_single_channel_and_multichannel_mpf_detected() {
    let primary_xmp = xmp_segment(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
          <rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"
            xmlns:Item="http://ns.google.com/photos/1.0/container/item/"
            hdrgm:Version="1.0" Item:Semantic="GainMap"/>
        </rdf:RDF></x:xmpmeta>"#,
    );
    let sec_xmp_mono = xmp_segment(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
          <rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"
            hdrgm:Version="1.0"
            hdrgm:GainMapMax="2.5"
            hdrgm:HDRCapacityMin="0.0"
            hdrgm:HDRCapacityMax="2.5"
            hdrgm:BaseRenditionIsHDR="False"/>
        </rdf:RDF></x:xmpmeta>"#,
    );
    let secondary_mono = insert_after_soi(&make_base_jpeg(4, 4, [128, 128, 128]), &[sec_xmp_mono]);
    let file_mono = assemble_mpf_container(
        std::slice::from_ref(&primary_xmp),
        &secondary_mono,
        None,
        None,
    );

    let info = probe_jpeg_gain_map(&file_mono).expect("mono Ultra HDR XMP detected");
    assert_eq!(info.standard, GainMapStandard::UltraHdrXmp);
    assert!(!info.is_multichannel);
    assert_close(info.gain_map_max_stops, 2.5);
    assert_close(info.hdr_capacity_min, 0.0);
    assert_close(info.hdr_capacity_max, 2.5);
    assert!(!info.base_rendition_is_hdr);
    assert!(info.has_mpf_secondary);

    let decoded = decode_bytes(&file_mono, Some(FormatKind::Jpeg)).expect("decode mono Ultra HDR");
    assert_eq!(decoded.color.gain_map, Some(info));
    assert_eq!((decoded.width, decoded.height), (8, 8));

    let sec_xmp_multi = xmp_segment(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
          <rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"
            hdrgm:Version="1.0"
            hdrgm:HDRCapacityMin="0"
            hdrgm:HDRCapacityMax="3.0"
            hdrgm:BaseRenditionIsHDR="True">
            <hdrgm:GainMapMax><rdf:Seq><rdf:li>1.2</rdf:li><rdf:li>3.4</rdf:li><rdf:li>2.1</rdf:li></rdf:Seq></hdrgm:GainMapMax>
          </rdf:Description>
        </rdf:RDF></x:xmpmeta>"#,
    );
    let secondary_multi =
        insert_after_soi(&make_base_jpeg(4, 4, [100, 120, 140]), &[sec_xmp_multi]);
    let file_multi = assemble_mpf_container(&[primary_xmp], &secondary_multi, None, None);
    let multi = probe_jpeg_gain_map(&file_multi).expect("multi-channel Ultra HDR detected");
    assert_eq!(multi.standard, GainMapStandard::UltraHdrXmp);
    assert!(multi.is_multichannel);
    assert_close(multi.gain_map_max_stops, 3.4);
    assert!(multi.base_rendition_is_hdr);
    assert!(multi.has_mpf_secondary);
}

#[test]
fn iso21496_and_dual_standard_precedence_verified() {
    let primary_iso = iso_version_only_segment();
    let sec_iso = iso_full_segment(IsoFixture {
        is_multichannel: true,
        base_headroom: (0, 1),
        alt_headroom: (25, 10),
        gain_map_max: &[(15, 10), (22, 10), (19, 10)],
        gamma: (1, 1),
    });
    let secondary = insert_after_soi(&make_base_jpeg(4, 4, [120, 120, 120]), &[sec_iso]);
    let file = assemble_mpf_container(std::slice::from_ref(&primary_iso), &secondary, None, None);

    let info = probe_jpeg_gain_map(&file).expect("ISO 21496-1 detected");
    assert_eq!(info.standard, GainMapStandard::Iso21496_1);
    assert!(info.is_multichannel);
    assert_close(info.gain_map_max_stops, 2.2);
    assert_close(info.hdr_capacity_min, 0.0);
    assert_close(info.hdr_capacity_max, 2.5);
    assert!(!info.base_rendition_is_hdr);
    assert!(info.has_mpf_secondary);

    // Dual-standard: ISO 21496-1 numeric values take precedence over XMP.
    let sec_xmp = xmp_segment(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
        <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
          <rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"
            hdrgm:Version="1.0" hdrgm:GainMapMax="4.0" hdrgm:HDRCapacityMax="4.0"/>
        </rdf:RDF></x:xmpmeta>"#,
    );
    let sec_both = insert_after_soi(
        &make_base_jpeg(4, 4, [120, 120, 120]),
        &[
            iso_full_segment(IsoFixture {
                is_multichannel: false,
                base_headroom: (3, 1),
                alt_headroom: (0, 1),
                gain_map_max: &[(21, 10)],
                gamma: (1, 1),
            }),
            sec_xmp,
        ],
    );
    let file_both = assemble_mpf_container(&[primary_iso], &sec_both, None, None);
    let both = probe_jpeg_gain_map(&file_both).expect("dual-standard detected");
    assert_eq!(both.standard, GainMapStandard::Both);
    assert!(!both.is_multichannel);
    assert_close(both.gain_map_max_stops, 2.1);
    assert_close(both.hdr_capacity_min, 0.0);
    assert_close(both.hdr_capacity_max, 3.0);
    assert!(both.base_rendition_is_hdr);
    assert!(both.has_mpf_secondary);
}

#[test]
fn malformed_and_adversarial_inputs_fail_closed_without_breaking_sdr_decode() {
    let valid_sec = make_base_jpeg(4, 4, [50, 50, 50]);

    // 1. Out-of-bounds MPF offset past EOF
    let oob_file = assemble_mpf_container(&[], &valid_sec, Some(999_999), Some(100));
    assert_eq!(probe_jpeg_gain_map(&oob_file), None);
    assert!(decode_bytes(&oob_file, Some(FormatKind::Jpeg)).is_ok());

    // 2. Integer-overflow MPF offset/size
    let ovf_file = assemble_mpf_container(&[], &valid_sec, Some(u32::MAX), Some(u32::MAX));
    assert_eq!(probe_jpeg_gain_map(&ovf_file), None);
    assert!(decode_bytes(&ovf_file, Some(FormatKind::Jpeg)).is_ok());

    // 3. ISO 21496-1 with zero denominator
    let zero_den = iso_full_segment(IsoFixture {
        is_multichannel: false,
        base_headroom: (0, 0),
        alt_headroom: (2, 1),
        gain_map_max: &[(2, 1)],
        gamma: (1, 1),
    });
    let zero_den_sec = insert_after_soi(&valid_sec, &[zero_den]);
    let zero_den_file = assemble_mpf_container(&[], &zero_den_sec, None, None);
    assert_eq!(probe_jpeg_gain_map(&zero_den_file), None);
    assert!(decode_bytes(&zero_den_file, Some(FormatKind::Jpeg)).is_ok());

    // 4. Nested MPF inside secondary JPEG is rejected
    let nested_sec = insert_after_soi(
        &valid_sec,
        &[
            build_mpf_segment(0, 0),
            iso_full_segment(IsoFixture {
                is_multichannel: false,
                base_headroom: (0, 1),
                alt_headroom: (2, 1),
                gain_map_max: &[(2, 1)],
                gamma: (1, 1),
            }),
        ],
    );
    let nested_file = assemble_mpf_container(&[], &nested_sec, None, None);
    assert_eq!(probe_jpeg_gain_map(&nested_file), None);
    assert!(decode_bytes(&nested_file, Some(FormatKind::Jpeg)).is_ok());

    // 5. Non-finite XMP values sanitized to None
    let nan_xmp = xmp_segment(
        r#"<rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/"
          hdrgm:Version="1.0" hdrgm:GainMapMax="NaN"
          hdrgm:HDRCapacityMin="-inf" hdrgm:HDRCapacityMax="inf"/>"#,
    );
    let nan_file = insert_after_soi(&make_base_jpeg(8, 8, [0, 0, 0]), &[nan_xmp]);
    let nan_info = probe_jpeg_gain_map(&nan_file).expect("version present");
    assert_eq!(nan_info.gain_map_max_stops, None);
    assert_eq!(nan_info.hdr_capacity_min, None);
    assert_eq!(nan_info.hdr_capacity_max, None);

    // 6. DTD/ENTITY XMP rejected cleanly
    let entity_xmp = xmp_segment(
        r#"<!DOCTYPE x [<!ENTITY lol "bomb">]>
        <rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/" hdrgm:Version="1.0"/>"#,
    );
    let entity_file = insert_after_soi(&make_base_jpeg(8, 8, [0, 0, 0]), &[entity_xmp]);
    assert_eq!(probe_jpeg_gain_map(&entity_file), None);

    // 7. Oversized XMP (> MAX_XMP_BYTES across APP1 segments) stays bounded and safe
    let mut big_segs = Vec::new();
    let pad = "a".repeat(50_000);
    for _ in 0..(MAX_XMP_BYTES / 50_000 + 2) {
        big_segs.push(xmp_segment(&pad));
    }
    big_segs.push(xmp_segment(
        r#"<rdf:Description xmlns:hdrgm="http://ns.adobe.com/hdr-gain-map/1.0/" hdrgm:Version="1.0"/>"#,
    ));
    let big_file = insert_after_soi(&make_base_jpeg(8, 8, [1, 2, 3]), &big_segs);
    assert_eq!(probe_jpeg_gain_map(&big_file), None);
    assert!(decode_bytes(&big_file, Some(FormatKind::Jpeg)).is_ok());

    // 8. Corrupted secondary JPEG bytes (no SOI)
    let corrupt_file = assemble_mpf_container(&[], b"NOT_A_JPEG_STREAM", None, None);
    assert_eq!(probe_jpeg_gain_map(&corrupt_file), None);
    assert!(decode_bytes(&corrupt_file, Some(FormatKind::Jpeg)).is_ok());
}

#[test]
fn exif_metadata_extractor_populates_gain_map_matching_decode_path() {
    let primary_iso = iso_version_only_segment();
    let sec_iso = iso_full_segment(IsoFixture {
        is_multichannel: false,
        base_headroom: (0, 1),
        alt_headroom: (20, 10),
        gain_map_max: &[(20, 10)],
        gamma: (1, 1),
    });
    let secondary = insert_after_soi(&make_base_jpeg(4, 4, [90, 90, 90]), &[sec_iso]);
    let file = assemble_mpf_container(&[primary_iso], &secondary, None, None);

    let dir = std::env::temp_dir().join(format!("rv-v050-gain-map-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("ultrahdr_probe.jpg");
    std::fs::write(&path, &file).expect("write temp JPEG");

    let meta = ExifMetadataExtractor
        .extract(&path)
        .expect("extract metadata");
    let decoded = decode_path(&path).expect("decode temp JPEG");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(meta.gain_map.is_some());
    assert_eq!(meta.gain_map, decoded.color.gain_map);
}
