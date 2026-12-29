// SPDX-License-Identifier: GPL-3.0-only
//! Wave 2A v0.5.0 pure-std domain contract tests: HDR output preferences, transparency backdrop,
//! session-only color-channel view, Gain Map metadata, and display HDR capabilities.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{
    ActiveHdrPipeline, AppConfig, ColorChannelView, ColorInfo, Command, DecodedImage, DocumentList,
    Effect, FormatKind, GainMapInfo, GainMapStandard, HDR_PEAK_NITS_MAX, HDR_PEAK_NITS_MIN,
    HDR_SDR_WHITE_NITS_MAX, HDR_SDR_WHITE_NITS_MIN, HdrDisplayCapabilities, HdrOutputMode,
    ImageAdjustments, ImageMetadata, TransparencyBgMode, ViewerSession,
    normalize_hdr_peak_nits_override, normalize_hdr_sdr_white_nits_override,
};

fn make_list(names: &[&str]) -> DocumentList {
    let paths = names.iter().map(PathBuf::from).collect();
    DocumentList::from_paths(paths, Some(0))
}

fn make_image(width: u32, height: u32) -> Arc<DecodedImage> {
    let rgba8 = vec![0; (width as usize) * (height as usize) * 4];
    Arc::new(DecodedImage::from_rgba8(
        width,
        height,
        rgba8,
        FormatKind::Png,
    ))
}

#[test]
fn v050_enums_and_config_defaults_match_contract() {
    assert_eq!(HdrOutputMode::default(), HdrOutputMode::Auto);
    assert_eq!(
        TransparencyBgMode::default(),
        TransparencyBgMode::Checkerboard
    );
    assert_eq!(ColorChannelView::default(), ColorChannelView::Rgb);
    assert!(ColorChannelView::Rgb.is_rgb());
    for view in [
        ColorChannelView::Red,
        ColorChannelView::Green,
        ColorChannelView::Blue,
        ColorChannelView::Alpha,
    ] {
        assert!(!view.is_rgb());
    }
    assert_eq!(ActiveHdrPipeline::default(), ActiveHdrPipeline::SdrSrgb);
    assert_eq!(GainMapStandard::default(), GainMapStandard::Iso21496_1);

    let cfg = AppConfig::default();
    assert_eq!(cfg.hdr_output_mode, HdrOutputMode::Auto);
    assert_eq!(cfg.hdr_peak_nits_override, None);
    assert_eq!(cfg.hdr_sdr_white_nits_override, None);
    assert_eq!(cfg.transparency_bg_mode, TransparencyBgMode::Checkerboard);

    assert_eq!(ColorInfo::default().gain_map, None);
    assert_eq!(ImageMetadata::default().gain_map, None);
    assert_eq!(
        HdrDisplayCapabilities::default(),
        HdrDisplayCapabilities {
            display_name: None,
            hdr_supported: false,
            hdr_enabled: false,
            detected_peak_nits: None,
            detected_sdr_white_nits: None,
            active_pipeline: ActiveHdrPipeline::SdrSrgb,
        }
    );
}

#[test]
fn hdr_override_validators_and_float_eq_are_sound() {
    assert_eq!(HDR_PEAK_NITS_MIN, 100);
    assert_eq!(HDR_PEAK_NITS_MAX, 10_000);
    assert_eq!(HDR_SDR_WHITE_NITS_MIN, 80.0);
    assert_eq!(HDR_SDR_WHITE_NITS_MAX, 1_000.0);

    assert_eq!(normalize_hdr_peak_nits_override(None), None);
    assert_eq!(normalize_hdr_peak_nits_override(Some(0)), None);
    assert_eq!(normalize_hdr_peak_nits_override(Some(99)), None);
    assert_eq!(normalize_hdr_peak_nits_override(Some(100)), Some(100));
    assert_eq!(normalize_hdr_peak_nits_override(Some(400)), Some(400));
    assert_eq!(normalize_hdr_peak_nits_override(Some(10_000)), Some(10_000));
    assert_eq!(normalize_hdr_peak_nits_override(Some(10_001)), None);

    assert_eq!(normalize_hdr_sdr_white_nits_override(None), None);
    assert_eq!(normalize_hdr_sdr_white_nits_override(Some(79.9)), None);
    assert_eq!(
        normalize_hdr_sdr_white_nits_override(Some(80.0)),
        Some(80.0)
    );
    assert_eq!(
        normalize_hdr_sdr_white_nits_override(Some(203.0)),
        Some(203.0)
    );
    assert_eq!(
        normalize_hdr_sdr_white_nits_override(Some(1_000.0)),
        Some(1_000.0)
    );
    assert_eq!(normalize_hdr_sdr_white_nits_override(Some(1_000.1)), None);
    assert_eq!(normalize_hdr_sdr_white_nits_override(Some(f32::NAN)), None);
    assert_eq!(
        normalize_hdr_sdr_white_nits_override(Some(f32::INFINITY)),
        None
    );
    assert_eq!(
        normalize_hdr_sdr_white_nits_override(Some(f32::NEG_INFINITY)),
        None
    );

    let gm_a = GainMapInfo {
        standard: GainMapStandard::Both,
        is_multichannel: true,
        gain_map_max_stops: Some(0.0),
        hdr_capacity_min: Some(f32::NAN),
        hdr_capacity_max: Some(2.3),
        base_rendition_is_hdr: false,
        has_mpf_secondary: true,
    };
    let gm_b = GainMapInfo {
        gain_map_max_stops: Some(-0.0),
        hdr_capacity_min: Some(f32::NAN),
        ..gm_a
    };
    assert_eq!(gm_a, gm_b);

    let caps_a = HdrDisplayCapabilities {
        display_name: Some("XMI300C".to_owned()),
        hdr_supported: true,
        hdr_enabled: true,
        detected_peak_nits: Some(400),
        detected_sdr_white_nits: Some(f32::NAN),
        active_pipeline: ActiveHdrPipeline::ScRgbLinear,
    };
    assert_eq!(caps_a, caps_a.clone());

    let cfg_nan = AppConfig {
        hdr_sdr_white_nits_override: Some(f32::NAN),
        ..AppConfig::default()
    };
    assert_eq!(cfg_nan, cfg_nan.clone());
}

#[test]
fn gain_map_info_attaches_to_color_info_and_image_metadata() {
    let gm = GainMapInfo {
        standard: GainMapStandard::UltraHdrXmp,
        is_multichannel: false,
        gain_map_max_stops: Some(2.0),
        hdr_capacity_min: Some(0.0),
        hdr_capacity_max: Some(2.0),
        base_rendition_is_hdr: false,
        has_mpf_secondary: true,
    };
    let color = ColorInfo {
        gain_map: Some(gm),
        ..ColorInfo::srgb()
    };
    let img = DecodedImage::from_rgba8(1, 1, vec![0; 4], FormatKind::Jpeg).with_color(color);
    assert_eq!(img.color.gain_map, Some(gm));

    let meta = ImageMetadata {
        file_name: "ultrahdr.jpg".to_owned(),
        gain_map: Some(gm),
        ..ImageMetadata::default()
    };
    assert_eq!(meta.gain_map, Some(gm));
}

#[test]
fn persisted_hdr_and_transparency_commands_emit_persist_only_on_change() {
    let mut session = ViewerSession::with_config(AppConfig::default());

    assert!(
        session
            .dispatch(Command::SetHdrOutputMode(HdrOutputMode::Auto))
            .is_empty()
    );
    assert_eq!(
        session.dispatch(Command::SetHdrOutputMode(HdrOutputMode::On)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().hdr_output_mode, HdrOutputMode::On);
    assert!(
        session
            .dispatch(Command::SetHdrOutputMode(HdrOutputMode::On))
            .is_empty()
    );

    assert!(session.dispatch(Command::ResetHdrOverrides).is_empty());
    assert!(
        session
            .dispatch(Command::SetHdrPeakNitsOverride(Some(50)))
            .is_empty()
    );
    assert_eq!(
        session.dispatch(Command::SetHdrPeakNitsOverride(Some(400))),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().hdr_peak_nits_override, Some(400));
    assert!(
        session
            .dispatch(Command::SetHdrPeakNitsOverride(Some(400)))
            .is_empty()
    );

    assert!(
        session
            .dispatch(Command::SetHdrSdrWhiteNitsOverride(Some(f32::NAN)))
            .is_empty()
    );
    assert_eq!(
        session.dispatch(Command::SetHdrSdrWhiteNitsOverride(Some(200.0))),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().hdr_sdr_white_nits_override, Some(200.0));
    assert!(
        session
            .dispatch(Command::SetHdrSdrWhiteNitsOverride(Some(200.0)))
            .is_empty()
    );

    assert_eq!(
        session.dispatch(Command::SetHdrSdrWhiteNitsOverride(Some(10.0))),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().hdr_sdr_white_nits_override, None);

    assert_eq!(
        session.dispatch(Command::ResetHdrOverrides),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().hdr_peak_nits_override, None);
    assert_eq!(session.config().hdr_sdr_white_nits_override, None);
    assert!(session.dispatch(Command::ResetHdrOverrides).is_empty());

    assert!(
        session
            .dispatch(Command::SetTransparencyBgMode(
                TransparencyBgMode::Checkerboard
            ))
            .is_empty()
    );
    assert_eq!(
        session.dispatch(Command::SetTransparencyBgMode(TransparencyBgMode::ThemeBg)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.config().transparency_bg_mode,
        TransparencyBgMode::ThemeBg
    );
    assert!(
        session
            .dispatch(Command::SetTransparencyBgMode(TransparencyBgMode::ThemeBg))
            .is_empty()
    );
}

#[test]
fn session_only_channel_view_never_persists_and_links_with_identity_and_reset() {
    let list = make_list(&["a.png", "b.png"]);
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected initial Decode effect");
    };
    assert!(session.on_decoded(id, Ok(make_image(32, 32))));
    assert!(session.snapshot().effects.is_identity());
    assert_eq!(session.channel_view(), ColorChannelView::Rgb);

    for view in [
        ColorChannelView::Red,
        ColorChannelView::Green,
        ColorChannelView::Blue,
        ColorChannelView::Alpha,
    ] {
        assert!(
            session
                .dispatch(Command::SetColorChannelView(view))
                .is_empty(),
            "channel view must never emit PersistConfig"
        );
        assert_eq!(session.channel_view(), view);
        assert_eq!(session.snapshot().effects.channel_view, view);
        assert!(!session.snapshot().effects.is_identity());
    }

    let nav = session.dispatch(Command::NavNext);
    let Effect::Decode { id: next_id, .. } = nav[0] else {
        panic!("expected next Decode effect");
    };
    assert!(session.on_decoded(next_id, Ok(make_image(16, 16))));
    assert_eq!(session.channel_view(), ColorChannelView::Alpha);

    session.apply_config(AppConfig::default());
    assert_eq!(session.channel_view(), ColorChannelView::Alpha);

    assert!(session.dispatch(Command::ResetColorChannelView).is_empty());
    assert_eq!(session.channel_view(), ColorChannelView::Rgb);
    assert!(session.snapshot().effects.is_identity());

    let _ = session.dispatch(Command::SetColorChannelView(ColorChannelView::Red));
    let _ = session.dispatch(Command::SetImageAdjustments(ImageAdjustments {
        brightness: 20.0,
        ..ImageAdjustments::default()
    }));
    assert!(!session.snapshot().effects.is_identity());
    assert!(session.dispatch(Command::ResetImageAdjustments).is_empty());
    assert_eq!(session.channel_view(), ColorChannelView::Rgb);
    assert!(session.snapshot().effects.adjustments.is_identity());
    assert!(session.snapshot().effects.is_identity());

    let fresh = ViewerSession::empty();
    assert_eq!(fresh.channel_view(), ColorChannelView::Rgb);
    assert!(fresh.snapshot().effects.is_identity());
}
