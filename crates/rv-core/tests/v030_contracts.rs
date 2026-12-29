// SPDX-License-Identifier: GPL-3.0-only
//! T-0b v0.3.0 pure-std domain contract tests: PixelBuffer/ColorInfo, persisted color/filter
//! preferences, session-only image adjustments, and zoom/scroll page-change locks.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{
    AppConfig, ColorEffect, ColorInfo, ColorManagementMode, ColorPrimaries, Command, DecodedImage,
    DocumentList, Effect, FormatKind, HdrMetadata, ImageAdjustments, ImageFilterKind, OsdHint,
    PixelBuffer, ToneMapOperator, TransferFunction, ViewMode, ViewerSession, ZoomLockState,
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

fn decode_effects(effects: &[Effect]) -> Vec<(rv_core::LoadId, PathBuf)> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Decode { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect()
}

fn approx(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-3, "{a} != {b}");
}

#[test]
fn decoded_image_uses_single_pixel_buffer_with_exact_byte_len_and_color_info() {
    let rgba8 = DecodedImage::from_rgba8(3, 2, vec![7; 24], FormatKind::Png);
    assert_eq!(rgba8.width, 3);
    assert_eq!(rgba8.height, 2);
    assert_eq!(rgba8.byte_len(), 3 * 2 * 4);
    assert_eq!(rgba8.as_rgba8().map(<[u8]>::len), Some(24));
    assert!(rgba8.as_rgba16f().is_none());
    assert!(matches!(rgba8.pixels, PixelBuffer::Rgba8(_)));
    assert_eq!(rgba8.color, ColorInfo::srgb());
    assert_eq!(rgba8.color.primaries, ColorPrimaries::Bt709);
    assert_eq!(rgba8.color.transfer, TransferFunction::Srgb);
    assert!(!rgba8.color.is_hdr);
    assert!(!rgba8.color.has_icc_profile());
    assert_eq!(rgba8.to_rgba8_sdr().as_ref(), &[7u8; 24]);

    let rgba16f = DecodedImage::from_rgba16f(2, 2, vec![0x3c00; 16], FormatKind::Hdr);
    assert_eq!(rgba16f.byte_len(), 2 * 2 * 8);
    assert!(rgba16f.as_rgba8().is_none());
    assert_eq!(rgba16f.as_rgba16f().map(<[u16]>::len), Some(16));
    assert!(matches!(rgba16f.pixels, PixelBuffer::Rgba16F(_)));
    assert_eq!(rgba16f.color.transfer, TransferFunction::Linear);
    assert!(rgba16f.color.is_hdr);
    // Linear 1.0 half words encode to white sRGB RGBA8 in the CPU fallback.
    assert_eq!(rgba16f.to_rgba8_sdr().as_ref(), &[255u8; 16]);

    let color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Srgb,
        is_hdr: true,
        hdr_metadata: Some(HdrMetadata {
            max_cll: Some(1000),
            max_fall: Some(400),
            mastering_max_luminance: Some(1000),
            mastering_min_luminance: Some(50),
        }),
        icc_profile: Some(Arc::from(&[1u8, 2, 3, 4][..])),
        icc_description: Some("Display P3".to_owned()),
        gain_map: None,
    };
    let tagged =
        DecodedImage::from_rgba8(1, 1, vec![0; 4], FormatKind::Png).with_color(color.clone());
    assert_eq!(tagged.color, color);
    assert!(tagged.color.has_icc_profile());
    assert_eq!(
        tagged.color.icc_profile.as_deref(),
        Some(&[1u8, 2, 3, 4][..])
    );
    assert_eq!(tagged.color.icc_description.as_deref(), Some("Display P3"));
    let metadata = color.hdr_metadata.unwrap_or_default();
    assert!(!metadata.is_empty());
    assert_eq!(metadata.max_cll, Some(1000));
    assert_eq!(metadata.max_fall, Some(400));

    assert_eq!(PixelBuffer::Rgba8(vec![0; 8]).byte_len(), 8);
    assert_eq!(PixelBuffer::Rgba16F(vec![0; 8]).byte_len(), 16);
    assert!(HdrMetadata::default().is_empty());
}

#[test]
fn app_config_persists_color_management_tone_mapping_and_image_filter() {
    let default_cfg = AppConfig::default();
    assert_eq!(default_cfg.color_management_mode, ColorManagementMode::Srgb);
    assert_eq!(default_cfg.tone_map_operator, ToneMapOperator::Bt2408);
    assert_eq!(default_cfg.image_filter, ImageFilterKind::None);

    let mut session = ViewerSession::with_config(AppConfig::default());
    assert_eq!(
        session.dispatch(Command::SetImageFilter(ImageFilterKind::SoftenAndSharpen)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.dispatch(Command::SetColorManagementMode(
            ColorManagementMode::Monitor
        )),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.dispatch(Command::SetToneMapOperator(ToneMapOperator::Reinhard)),
        vec![Effect::PersistConfig]
    );
    let snap = session.snapshot();
    assert_eq!(snap.config.image_filter, ImageFilterKind::SoftenAndSharpen);
    assert_eq!(
        snap.config.color_management_mode,
        ColorManagementMode::Monitor
    );
    assert_eq!(snap.config.tone_map_operator, ToneMapOperator::Reinhard);
    assert_eq!(
        session.config().image_filter,
        ImageFilterKind::SoftenAndSharpen
    );

    // Cycle Off -> Srgb -> Monitor -> Off, persisting on every step.
    let mut cycling = ViewerSession::with_config(AppConfig::default());
    assert_eq!(
        cycling.config().color_management_mode,
        ColorManagementMode::Srgb
    );
    assert_eq!(
        cycling.dispatch(Command::CycleColorManagementMode),
        vec![
            Effect::ShowOsd(OsdHint::ColorManagementModeChanged(
                ColorManagementMode::Monitor
            )),
            Effect::PersistConfig,
        ]
    );
    assert_eq!(
        cycling.config().color_management_mode,
        ColorManagementMode::Monitor
    );
    assert_eq!(
        cycling.snapshot().osd_hint,
        Some(&OsdHint::ColorManagementModeChanged(
            ColorManagementMode::Monitor
        ))
    );
    assert_eq!(
        cycling.dispatch(Command::CycleColorManagementMode),
        vec![
            Effect::ShowOsd(OsdHint::ColorManagementModeChanged(
                ColorManagementMode::Off
            )),
            Effect::PersistConfig,
        ]
    );
    assert_eq!(
        cycling.config().color_management_mode,
        ColorManagementMode::Off
    );
    assert_eq!(
        cycling.dispatch(Command::CycleColorManagementMode),
        vec![
            Effect::ShowOsd(OsdHint::ColorManagementModeChanged(
                ColorManagementMode::Srgb
            )),
            Effect::PersistConfig,
        ]
    );
    assert_eq!(
        cycling.config().color_management_mode,
        ColorManagementMode::Srgb
    );
    assert_eq!(
        cycling.snapshot().config.color_management_mode,
        ColorManagementMode::Srgb
    );

    // Persisted preferences flow through apply_config into the snapshot.
    cycling.apply_config(AppConfig {
        color_management_mode: ColorManagementMode::Off,
        tone_map_operator: ToneMapOperator::Clip,
        image_filter: ImageFilterKind::Soften,
        ..AppConfig::default()
    });
    let snap = cycling.snapshot();
    assert_eq!(snap.config.color_management_mode, ColorManagementMode::Off);
    assert_eq!(snap.config.tone_map_operator, ToneMapOperator::Clip);
    assert_eq!(snap.config.image_filter, ImageFilterKind::Soften);
}

#[test]
fn session_only_image_adjustments_survive_page_flips_and_reset_by_command() {
    let list = make_list(&["a.png", "b.png", "c.png"]);
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let initial = decode_effects(&effects);
    assert_eq!(initial.len(), 1);
    assert!(session.on_decoded(initial[0].0, Ok(make_image(1000, 800))));
    assert!(session.snapshot().effects.adjustments.is_identity());
    assert!(session.image_adjustments().is_identity());

    let requested = ImageAdjustments {
        invert: true,
        color_effect: ColorEffect::Grayscale,
        brightness: 250.0,
        contrast: -250.0,
        saturation: 50.0,
        gamma: 9.0,
        exposure_ev: -9.0,
    };
    // Session-only adjustments never emit Effect::PersistConfig.
    assert!(
        session
            .dispatch(Command::SetImageAdjustments(requested))
            .is_empty()
    );
    let expected = ImageAdjustments {
        invert: true,
        color_effect: ColorEffect::Grayscale,
        brightness: 100.0,
        contrast: -100.0,
        saturation: 50.0,
        gamma: 3.0,
        exposure_ev: -3.0,
    };
    assert_eq!(session.snapshot().effects.adjustments, expected);
    assert_eq!(session.image_adjustments(), expected);
    assert!(!session.snapshot().effects.adjustments.is_identity());

    // Page flip: adjustments stay attached to the session, not to the decoded page.
    let nav_effects = session.dispatch(Command::NavNext);
    let next = decode_effects(&nav_effects);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].1, PathBuf::from("b.png"));
    assert!(session.on_decoded(next[0].0, Ok(make_image(640, 480))));
    assert_eq!(session.snapshot().effects.adjustments, expected);

    // Applying a fresh persisted AppConfig must not clear session-only adjustments.
    session.apply_config(AppConfig::default());
    assert_eq!(session.snapshot().effects.adjustments, expected);

    // Reset via Command restores identity and never touches persisted config.
    assert!(session.dispatch(Command::ResetImageAdjustments).is_empty());
    assert!(session.snapshot().effects.adjustments.is_identity());
    assert_eq!(
        session.snapshot().effects.adjustments,
        ImageAdjustments::default()
    );
    assert_eq!(
        session.config().color_management_mode,
        ColorManagementMode::Srgb
    );
    assert_eq!(session.config().image_filter, ImageFilterKind::None);
    assert_eq!(session.config().tone_map_operator, ToneMapOperator::Bt2408);

    // A brand-new session (fresh process) starts from identity again.
    let fresh = ViewerSession::empty();
    assert!(fresh.snapshot().effects.adjustments.is_identity());
}

#[test]
fn session_fix_zoom_and_fix_scroll_locks_preserve_and_clamp_across_page_changes() {
    let list = make_list(&["one.png", "two.png", "three.png"]);
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    session.dispatch(Command::ViewResize {
        width: 1000.0,
        height: 800.0,
    });
    let initial = decode_effects(&effects);
    assert!(session.on_decoded(initial[0].0, Ok(make_image(4000, 3000))));
    session.dispatch(Command::ViewZoomTo(2.0));
    session.dispatch(Command::ViewPanBy {
        dx: 2400.0,
        dy: 1800.0,
    });
    approx(session.snapshot().viewport.zoom(), 2.0);
    approx(session.snapshot().viewport.offset().0, -1100.0);
    approx(session.snapshot().viewport.offset().1, -800.0);
    assert_eq!(
        session.snapshot().effects.zoom_lock,
        ZoomLockState::default()
    );

    assert_eq!(
        session.dispatch(Command::ToggleFixZoomLevel),
        vec![Effect::ShowOsd(OsdHint::FixZoomLevelChanged(true))]
    );
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::FixZoomLevelChanged(true))
    );
    assert!(
        session
            .dispatch(Command::ToggleFixScrollPosition)
            .is_empty()
    );
    let lock = session.snapshot().effects.zoom_lock;
    assert!(lock.fix_zoom_level && lock.fix_scroll_position);
    assert_eq!(session.snapshot().viewport.zoom_lock(), lock);

    // Page flip keeps zoom 2.0 and the saved pan offset (-1100, -800) inside the new bounds.
    let nav = session.dispatch(Command::NavNext);
    let second = decode_effects(&nav);
    assert_eq!(second.len(), 1);
    assert!(session.on_decoded(second[0].0, Ok(make_image(2000, 1600))));
    let snap = session.snapshot();
    approx(snap.viewport.zoom(), 2.0);
    assert_eq!(snap.viewport.mode(), ViewMode::Free);
    approx(snap.viewport.offset().0, -1100.0);
    approx(snap.viewport.offset().1, -800.0);

    // Push to the far corner, then flip to a smaller image: both axes clamp to legal bounds.
    session.dispatch(Command::ViewPanBy {
        dx: -10_000.0,
        dy: -10_000.0,
    });
    approx(session.snapshot().viewport.offset().0, -3000.0);
    approx(session.snapshot().viewport.offset().1, -2400.0);
    let nav = session.dispatch(Command::NavNext);
    let third = decode_effects(&nav);
    assert_eq!(third.len(), 1);
    assert!(session.on_decoded(third[0].0, Ok(make_image(1000, 800))));
    let snap = session.snapshot();
    approx(snap.viewport.zoom(), 2.0);
    approx(snap.viewport.offset().0, -1000.0);
    approx(snap.viewport.offset().1, -800.0);

    // Turning both locks off restores fit-on-page-change behavior.
    assert_eq!(
        session.dispatch(Command::ToggleFixZoomLevel),
        vec![Effect::ShowOsd(OsdHint::FixZoomLevelChanged(false))]
    );
    assert!(
        session
            .dispatch(Command::ToggleFixScrollPosition)
            .is_empty()
    );
    assert!(!session.snapshot().effects.zoom_lock.any_enabled());
    let nav = session.dispatch(Command::NavPrev);
    let back = decode_effects(&nav);
    assert_eq!(back.len(), 1);
    assert!(session.on_decoded(back[0].0, Ok(make_image(2000, 1600))));
    let snap = session.snapshot();
    assert_eq!(snap.viewport.mode(), ViewMode::Fit);
    approx(snap.viewport.zoom(), 0.5);
    approx(snap.viewport.offset().0, 0.0);
    approx(snap.viewport.offset().1, 0.0);
}

#[test]
fn fix_scroll_position_alone_preserves_clamped_offset_under_fit_width() {
    let list = make_list(&["tall-a.png", "tall-b.png", "short.png"]);
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    session.dispatch(Command::ViewResize {
        width: 1000.0,
        height: 800.0,
    });
    let initial = decode_effects(&effects);
    assert!(session.on_decoded(initial[0].0, Ok(make_image(1000, 2000))));
    session.dispatch(Command::SetFitPolicy(rv_core::FitPolicy::FitWidth));
    approx(session.snapshot().viewport.zoom(), 1.0);
    approx(session.snapshot().viewport.offset().1, -600.0);
    session.dispatch(Command::ViewPanBy {
        dx: 0.0,
        dy: -300.0,
    });
    approx(session.snapshot().viewport.offset().1, -900.0);

    assert!(
        session
            .dispatch(Command::ToggleFixScrollPosition)
            .is_empty()
    );
    let lock = session.snapshot().effects.zoom_lock;
    assert!(lock.fix_scroll_position);
    assert!(!lock.fix_zoom_level);
    let nav = session.dispatch(Command::NavNext);
    let next = decode_effects(&nav);
    assert_eq!(next.len(), 1);
    assert!(session.on_decoded(next[0].0, Ok(make_image(1000, 2000))));
    let snap = session.snapshot();
    assert_eq!(snap.viewport.mode(), ViewMode::Fit);
    approx(snap.viewport.zoom(), 1.0);
    approx(snap.viewport.offset().0, 0.0);
    approx(snap.viewport.offset().1, -900.0);

    // A shorter FitWidth page clamps the preserved offset into its smaller legal range.
    let nav = session.dispatch(Command::NavNext);
    let third = decode_effects(&nav);
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].1, PathBuf::from("short.png"));
    assert!(session.on_decoded(third[0].0, Ok(make_image(1000, 1000))));
    let snap = session.snapshot();
    assert_eq!(snap.viewport.mode(), ViewMode::Fit);
    approx(snap.viewport.zoom(), 1.0);
    approx(snap.viewport.offset().0, 0.0);
    approx(snap.viewport.offset().1, -200.0);
}
