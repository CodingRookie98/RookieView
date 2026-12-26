// SPDX-License-Identifier: GPL-3.0-only
//! Fuzz target for untrusted color metadata: ICC parser guard, PNG cICP/cLLI/mDCV chunks,
//! AVIF colr/clli/mdcv boxes, and the BL-065 JPEG bitstream integrity scanner.

#![no_main]

use libfuzzer_sys::fuzz_target;
use rv_image::color::{
    color_info_from_icc_bytes, parse_avif_color_metadata, parse_icc_profile,
    parse_png_color_metadata, tiff_icc_profile,
};
use rv_image::jpeg_guard::{JpegIntegrity, inspect_jpeg_integrity};
use rv_image::DecodeLimits;

fuzz_target!(|data: &[u8]| {
    // 1. ICC parser + 4 MiB guard + fail-closed sRGB fallback must never panic.
    if let Ok(profile) = parse_icc_profile(data) {
        let _ = profile.description();
        let _ = profile.bytes();
        let _ = profile.color_info();
    }
    let _fallback = color_info_from_icc_bytes(data);
    let _tiff_icc = tiff_icc_profile(data);

    // 2. PNG cICP/cLLI/mDCV chunk scanner and CICP-to-ColorInfo mapping.
    let png = parse_png_color_metadata(data);
    let _ = png.hdr;
    if let Some(cicp) = png.cicp {
        let _ = cicp.color_info();
    }

    // 3. AVIF ISOBMFF colr (rICC/prof/nclx)/clli/mdcv scanner and color info builder.
    let avif = parse_avif_color_metadata(data);
    let _ = avif.icc_profile.as_deref().map(color_info_from_icc_bytes);
    let _ = avif.nclx.map(|nclx| nclx.color_info());
    let _ = avif.hdr;
    let _ = rv_image::color::avif_color_info(&avif);

    // 4. BL-065 pure-std EOI marker scan + zune-jpeg strict raw iMCU row validation.
    let integrity = inspect_jpeg_integrity(data, DecodeLimits::DEFAULT);
    assert_eq!(
        integrity.is_fatal(),
        matches!(integrity, JpegIntegrity::NoScan | JpegIntegrity::NoDecodedRows),
        "fatal integrity states must be exactly the two no-data states"
    );
    if integrity == JpegIntegrity::EoiPresent {
        assert_eq!(integrity.decoded_mcu_rows(), 0);
        assert!(integrity.warning().is_none());
    }
});
