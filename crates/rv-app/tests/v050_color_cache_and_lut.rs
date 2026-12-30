// SPDX-License-Identifier: GPL-3.0-only
//! Integration tests for v0.5.0 Wave 2D: 3D monitor LUT baking, gamut matrix export,
//! and DisplayConfig HDR capability probing / TTL caching.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rv_app::platform::display_hdr::{
    DisplayHdrCache, decode_advanced_color_bits, merge_surface_hdr_info, probe_active_display_hdr,
    sdr_white_level_to_nits,
};
use rv_core::{ActiveHdrPipeline, ColorPrimaries, HdrDisplayCapabilities, half_to_f32};
use rv_image::color::{bake_srgb_to_monitor_lut_3d_rgba16f, primaries_to_rec709_matrix};

#[test]
fn bake_srgb_to_monitor_lut_3d_handles_identity_adobe_rgb_and_invalid_inputs() {
    let srgb_icc = moxcms::ColorProfile::new_srgb()
        .encode()
        .expect("encode sRGB ICC");
    let adobe_icc = moxcms::ColorProfile::new_adobe_rgb()
        .encode()
        .expect("encode Adobe RGB ICC");

    let size = 33_u32;
    let id_lut = bake_srgb_to_monitor_lut_3d_rgba16f(&srgb_icc, size).expect("sRGB 33^3 LUT");
    assert_eq!(id_lut.len(), (size as usize).pow(3) * 4);
    for (r, g, b) in [(0, 0, 0), (16, 16, 16), (32, 0, 16), (32, 32, 32)] {
        let idx = ((b * size as usize + g) * size as usize + r) * 4;
        let er = r as f32 / (size - 1) as f32;
        let eg = g as f32 / (size - 1) as f32;
        let eb = b as f32 / (size - 1) as f32;
        assert!((half_to_f32(id_lut[idx]) - er).abs() < 0.01);
        assert!((half_to_f32(id_lut[idx + 1]) - eg).abs() < 0.01);
        assert!((half_to_f32(id_lut[idx + 2]) - eb).abs() < 0.01);
        assert!((half_to_f32(id_lut[idx + 3]) - 1.0).abs() < 1e-3);
    }

    let adobe_lut =
        bake_srgb_to_monitor_lut_3d_rgba16f(&adobe_icc, size).expect("Adobe RGB 33^3 LUT");
    // Pure saturated green (r=0, g=32, b=0) must differ noticeably in Adobe RGB vs sRGB.
    let green_idx = (32 * size as usize) * 4;
    let adobe_r = half_to_f32(adobe_lut[green_idx]);
    assert!(
        adobe_r > 0.25,
        "sRGB green mapped into wider Adobe RGB must raise R channel, got {adobe_r}"
    );
    assert_ne!(id_lut, adobe_lut);

    assert!(bake_srgb_to_monitor_lut_3d_rgba16f(&srgb_icc, 1).is_err());
    assert!(bake_srgb_to_monitor_lut_3d_rgba16f(&srgb_icc, 129).is_err());
    assert!(bake_srgb_to_monitor_lut_3d_rgba16f(b"bad icc", 17).is_err());
}

#[test]
fn primaries_to_rec709_matrix_exports_expected_wide_gamut_transforms() {
    assert!(primaries_to_rec709_matrix(ColorPrimaries::Bt709).is_none());
    assert!(primaries_to_rec709_matrix(ColorPrimaries::Unknown).is_none());
    for primaries in [
        ColorPrimaries::DisplayP3,
        ColorPrimaries::DciP3,
        ColorPrimaries::AdobeRgb,
        ColorPrimaries::Bt2020,
    ] {
        let matrix = primaries_to_rec709_matrix(primaries).expect("wide gamut matrix");
        for row in matrix {
            let sum: f32 = row.iter().sum();
            assert!(
                (sum - 1.0).abs() < 0.01,
                "D65 white-preserving matrix row for {primaries:?} should sum to ~1.0, got {sum}"
            );
        }
    }
}

#[test]
fn display_hdr_helpers_and_ttl_cache_behave_deterministically() {
    assert_eq!(decode_advanced_color_bits(0b0000), (false, false));
    assert_eq!(decode_advanced_color_bits(0b0001), (true, false));
    assert_eq!(decode_advanced_color_bits(0b0011), (true, true));
    assert_eq!(decode_advanced_color_bits(0b1011), (false, false));

    assert_eq!(sdr_white_level_to_nits(0), None);
    assert_eq!(sdr_white_level_to_nits(1000), Some(80.0));
    assert_eq!(sdr_white_level_to_nits(2500), Some(200.0));

    let merged = merge_surface_hdr_info(
        HdrDisplayCapabilities {
            display_name: Some("Test Monitor".to_owned()),
            hdr_supported: true,
            hdr_enabled: true,
            detected_peak_nits: None,
            detected_sdr_white_nits: Some(200.0),
            active_pipeline: ActiveHdrPipeline::SdrSrgb,
        },
        Some(400.4),
        ActiveHdrPipeline::Hdr10Pq,
    );
    assert_eq!(merged.detected_peak_nits, Some(400));
    assert_eq!(merged.active_pipeline, ActiveHdrPipeline::Hdr10Pq);

    let calls = Arc::new(AtomicUsize::new(0));
    let calls_ref = Arc::clone(&calls);
    let cache = DisplayHdrCache::with_probe(Duration::from_millis(40), move |raw| {
        calls_ref.fetch_add(1, Ordering::SeqCst);
        HdrDisplayCapabilities {
            display_name: Some(format!("Monitor-{raw}")),
            hdr_supported: raw == 1,
            hdr_enabled: raw == 1,
            ..HdrDisplayCapabilities::default()
        }
    });

    let hwnd_a = std::ptr::without_provenance_mut(1);
    let hwnd_b = std::ptr::without_provenance_mut(2);
    let first = cache.for_hwnd(hwnd_a);
    let second = cache.for_hwnd(hwnd_a);
    assert_eq!(first, second);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "TTL hit skips probe");

    let other = cache.for_hwnd(hwnd_b);
    assert_eq!(other.display_name.as_deref(), Some("Monitor-2"));
    assert_eq!(calls.load(Ordering::SeqCst), 2, "handle switch re-probes");

    cache.invalidate();
    let _ = cache.for_hwnd(hwnd_b);
    assert_eq!(calls.load(Ordering::SeqCst), 3, "invalidate forces refresh");

    std::thread::sleep(Duration::from_millis(60));
    let _ = cache.for_hwnd(hwnd_b);
    assert_eq!(calls.load(Ordering::SeqCst), 4, "expired TTL refreshes");

    let live = probe_active_display_hdr();
    eprintln!("[display_hdr] live probe: {live:?}");
}
