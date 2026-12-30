// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 T-5 headless UI contracts for the Image/Zoom panels and session-only adjustments.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{
    AppConfig, ColorEffect, ColorManagementMode, Command, DecodedImage, DocumentList, Effect,
    FormatKind, ImageAdjustments, ImageFilterKind, MAX_ZOOM, MIN_ZOOM, OsdHint, ToneMapOperator,
    ViewerSession,
};
use rv_ui::chrome::{
    ADJUST_TRACK_SEGMENTS, AdjustmentField, IMAGE_COLOR_EFFECT_OPTIONS, IMAGE_FILTER_OPTIONS,
    IMAGE_ICC_MODE_OPTIONS, IMAGE_TONE_MAP_OPTIONS, ZOOM_PRESETS,
    icc_monitor_fallback_note_visible, image_adjustments_indicator_visible, with_color_effect,
    with_invert_toggled, zoom_fine_command, zoom_lock_indicator_visible, zoom_percent_label,
    zoom_preset_command, zoom_preset_is_active,
};
use rv_ui::i18n::Translator;

const PANEL_IMAGE_SRC: &str = include_str!("../src/chrome/panel_image.rs");
const PANEL_ZOOM_SRC: &str = include_str!("../src/chrome/panel_zoom.rs");
const MENUBAR_SRC: &str = include_str!("../src/chrome/menubar.rs");

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "expected {expected}, got {actual}"
    );
}

fn session_with_decoded(image: DecodedImage, config: AppConfig) -> ViewerSession {
    let list = DocumentList::from_paths(vec![PathBuf::from("album/color-test.png")], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list_with_config(list, config);
    let id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Decode { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected initial Decode effect: {effects:?}"));
    assert!(session.on_decoded(id, Ok(Arc::new(image))));
    session
}

fn sg_image(width: u32, height: u32) -> DecodedImage {
    DecodedImage::from_rgba8(
        width,
        height,
        vec![128; (width * height * 4) as usize],
        FormatKind::Png,
    )
}

#[test]
fn t5_image_panel_exposes_filter_effects_adjustments_reset_icc_and_tone_map() {
    assert_eq!(
        IMAGE_FILTER_OPTIONS.map(|(kind, _, _)| kind),
        [
            ImageFilterKind::None,
            ImageFilterKind::Soften,
            ImageFilterKind::SoftenAndSharpen
        ]
    );
    assert_eq!(
        IMAGE_COLOR_EFFECT_OPTIONS.map(|(effect, _, _)| effect),
        [
            ColorEffect::Normal,
            ColorEffect::Grayscale,
            ColorEffect::Sepia
        ]
    );
    assert_eq!(
        IMAGE_ICC_MODE_OPTIONS.map(|(mode, _, _)| mode),
        [
            ColorManagementMode::Off,
            ColorManagementMode::Srgb,
            ColorManagementMode::Monitor
        ]
    );
    assert_eq!(
        IMAGE_TONE_MAP_OPTIONS.map(|(operator, _, _)| operator),
        [
            ToneMapOperator::Bt2408,
            ToneMapOperator::Reinhard,
            ToneMapOperator::Clip
        ]
    );
    for (_, id, key) in IMAGE_FILTER_OPTIONS
        .into_iter()
        .chain(
            IMAGE_COLOR_EFFECT_OPTIONS
                .into_iter()
                .map(|(_, id, key)| (ImageFilterKind::None, id, key)),
        )
        .chain(
            IMAGE_TONE_MAP_OPTIONS
                .into_iter()
                .map(|(_, id, key)| (ImageFilterKind::None, id, key)),
        )
        .chain(
            IMAGE_ICC_MODE_OPTIONS
                .into_iter()
                .map(|(_, id, key)| (ImageFilterKind::None, id, key)),
        )
    {
        assert!(
            PANEL_IMAGE_SRC.contains(&format!("\"{id}\"")),
            "missing id {id}"
        );
        for code in ["en", "zh-CN"] {
            let tr = Translator::new(code);
            let label = tr.t(key);
            assert_ne!(label, key, "unresolved FTL key {key} in {code}");
            assert!(!label.trim().is_empty(), "empty FTL key {key} in {code}");
        }
    }

    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    for key in [
        "panel-section-filter",
        "panel-section-color-adjust",
        "panel-adjust-brightness",
        "panel-adjust-contrast",
        "panel-adjust-saturation",
        "panel-adjust-gamma",
        "panel-adjust-exposure",
        "panel-adjust-reset",
        "panel-section-color-management",
        "panel-icc-mode",
        "panel-icc-off",
        "panel-icc-monitor",
        "panel-icc-monitor-fallback",
        "panel-tone-map",
        "panel-tone-map-clip",
    ] {
        assert_ne!(en.t(key), zh.t(key), "{key} should be localized in zh-CN");
    }
    assert_eq!(en.t("panel-filter-none"), "None");
    assert_eq!(en.t("panel-filter-soften-sharpen"), "Soften + Sharpen");
    assert_eq!(en.t("panel-icc-srgb"), "sRGB");
    assert!(en.t("panel-tone-map-bt2408").contains("BT.2408"));
    assert!(icc_monitor_fallback_note_visible(
        ColorManagementMode::Monitor
    ));
    assert!(!icc_monitor_fallback_note_visible(
        ColorManagementMode::Srgb
    ));

    for needle in [
        "rv-img-filter-none",
        "rv-img-filter-soften",
        "rv-img-filter-soften-sharpen",
        "rv-img-color-normal",
        "rv-img-color-grayscale",
        "rv-img-color-sepia",
        "rv-img-invert",
        "rv-img-adjust-reset",
        "rv-img-brightness-dec",
        "rv-img-icc-off",
        "rv-img-icc-srgb",
        "rv-img-icc-monitor",
        "rv-img-icc-monitor-fallback",
        "rv-img-tone-bt2408",
        "rv-img-tone-reinhard",
        "rv-img-tone-clip",
        "rv-img-exposure",
        "Command::SetImageFilter",
        "Command::SetImageAdjustments",
        "Command::ResetImageAdjustments",
        "Command::SetColorManagementMode",
        "Command::SetToneMapOperator",
    ] {
        assert!(
            PANEL_IMAGE_SRC.contains(needle),
            "panel_image.rs must render/wire {needle}"
        );
    }
    // Scrolling and viewport-aware max height are owned by the shared top-panel container.
    assert!(MENUBAR_SRC.contains("rv-top-panel-scroll"));
    assert!(MENUBAR_SRC.contains("max_h"));
    assert!(MENUBAR_SRC.contains("overflow_y_scroll"));
    // Existing controls stay intact after the split from menubar.rs.
    for preserved in [
        "rv-fit-win",
        "rv-fit-w",
        "rv-fit-h",
        "rv-fit-100",
        "rv-fit-stretch",
        "rv-res-bil",
        "rv-res-bic",
        "rv-res-lan",
        "rv-img-ccw",
        "rv-img-cw",
        "rv-img-180",
        "rv-img-fliph",
        "rv-img-flipv",
        "rv-img-reset",
        "rv-img-theme-sys",
        "rv-img-theme-dark",
        "rv-img-theme-light",
        "render_mode_controls",
    ] {
        assert!(
            PANEL_IMAGE_SRC.contains(preserved),
            "existing Image panel control {preserved} must be preserved"
        );
    }
    assert!(MENUBAR_SRC.contains("panel_image::render_image_panel"));
    assert!(MENUBAR_SRC.contains("rv-menu-image-active-dot"));
    assert!(MENUBAR_SRC.contains("image_adjustments_indicator_visible"));
    assert!(
        PANEL_IMAGE_SRC.contains("image_adjustments_indicator_visible")
            || MENUBAR_SRC.contains("image_adjustments_indicator_visible")
    );
}

#[test]
fn t5_adjustment_steps_clamp_reset_indicator_and_never_persist() {
    let base = ImageAdjustments::default();
    assert!(base.is_identity());
    assert!(!image_adjustments_indicator_visible(base));

    let mut adjusted = base;
    for field in AdjustmentField::STANDARD {
        adjusted = field.stepped(adjusted, 1);
    }
    adjusted = AdjustmentField::ExposureEv.stepped(adjusted, 1);
    approx(adjusted.brightness, 5.0);
    approx(adjusted.contrast, 5.0);
    approx(adjusted.saturation, 5.0);
    approx(adjusted.gamma, 1.05);
    approx(adjusted.exposure_ev, 0.25);
    assert!(image_adjustments_indicator_visible(adjusted));
    assert_eq!(AdjustmentField::Brightness.formatted_value(&adjusted), "+5");
    assert_eq!(AdjustmentField::Gamma.formatted_value(&adjusted), "1.05");
    assert_eq!(
        AdjustmentField::ExposureEv.formatted_value(&adjusted),
        "+0.25"
    );
    assert_eq!(AdjustmentField::Brightness.formatted_value(&base), "0");

    // Each individual non-default axis turns on the Image button indicator dot.
    for non_default in [
        ImageAdjustments {
            invert: true,
            ..base
        },
        ImageAdjustments {
            color_effect: ColorEffect::Grayscale,
            ..base
        },
        ImageAdjustments {
            color_effect: ColorEffect::Sepia,
            ..base
        },
        ImageAdjustments {
            brightness: 5.0,
            ..base
        },
        ImageAdjustments {
            contrast: -5.0,
            ..base
        },
        ImageAdjustments {
            saturation: 5.0,
            ..base
        },
        ImageAdjustments {
            gamma: 1.05,
            ..base
        },
        ImageAdjustments {
            exposure_ev: -0.25,
            ..base
        },
    ] {
        assert!(!non_default.is_identity());
        assert!(image_adjustments_indicator_visible(non_default));
    }
    let inverted = with_invert_toggled(base);
    assert!(inverted.invert);
    assert_eq!(with_invert_toggled(inverted), base);
    let styled = with_color_effect(inverted, ColorEffect::Sepia);
    assert!(styled.invert);
    assert_eq!(styled.color_effect, ColorEffect::Sepia);
    assert_eq!(with_invert_toggled(base).color_effect, ColorEffect::Normal);

    // Bounds and step sizes match ui-spec §6.1.
    assert_eq!(AdjustmentField::Brightness.step(), 5.0);
    assert_eq!(AdjustmentField::Contrast.step(), 5.0);
    assert_eq!(AdjustmentField::Saturation.step(), 5.0);
    assert_eq!(AdjustmentField::Gamma.step(), 0.05);
    assert_eq!(AdjustmentField::ExposureEv.step(), 0.25);
    let high = ImageAdjustments {
        brightness: 100.0,
        contrast: 100.0,
        saturation: 100.0,
        gamma: 3.0,
        exposure_ev: 3.0,
        ..base
    };
    for field in [
        AdjustmentField::Brightness,
        AdjustmentField::Contrast,
        AdjustmentField::Saturation,
        AdjustmentField::Gamma,
        AdjustmentField::ExposureEv,
    ] {
        let stepped_high = field.stepped(high, 1);
        approx(field.value(&stepped_high), field.max());
        let low = field.with_track_target(base, 0);
        let stepped_low = field.stepped(low, -1);
        approx(field.value(&stepped_low), field.min());
        let target_first = field.track_target_value(0);
        let target_mid = field.track_target_value(ADJUST_TRACK_SEGMENTS / 2);
        let target_last = field.track_target_value(ADJUST_TRACK_SEGMENTS - 1);
        approx(target_first, field.min());
        approx(target_last, field.max());
        assert!(target_first < target_mid && target_mid < target_last);
        let clicked = field.with_track_target(base, ADJUST_TRACK_SEGMENTS - 1);
        approx(field.value(&clicked), field.max());
        assert_eq!(field.track_filled(&low), 0);
        assert!(field.track_filled(&clicked) > field.track_filled(&base));
    }

    // Session-only adjustments update the snapshot, keep identity on reset, and emit no PersistConfig.
    let mut session = ViewerSession::with_config(AppConfig::default());
    assert!(
        session
            .dispatch(Command::SetImageAdjustments(adjusted))
            .is_empty()
    );
    assert_eq!(session.snapshot().effects.adjustments, adjusted);
    assert!(image_adjustments_indicator_visible(
        session.snapshot().effects.adjustments
    ));
    assert_eq!(
        session.config().color_management_mode,
        ColorManagementMode::Srgb
    );
    assert!(session.dispatch(Command::ResetImageAdjustments).is_empty());
    assert!(session.snapshot().effects.adjustments.is_identity());
    assert!(!image_adjustments_indicator_visible(
        session.snapshot().effects.adjustments
    ));

    // Persisted preferences use the session command path without touching adjustments.
    let mut persisted = ViewerSession::with_config(AppConfig::default());
    for (cmd, should_persist) in [
        (
            Command::SetImageFilter(ImageFilterKind::SoftenAndSharpen),
            true,
        ),
        (
            Command::SetColorManagementMode(ColorManagementMode::Monitor),
            true,
        ),
        (Command::SetToneMapOperator(ToneMapOperator::Reinhard), true),
    ] {
        let effects = persisted.dispatch(cmd);
        assert_eq!(effects.contains(&Effect::PersistConfig), should_persist);
    }
    let snap = persisted.snapshot();
    assert_eq!(snap.config.image_filter, ImageFilterKind::SoftenAndSharpen);
    assert_eq!(
        snap.config.color_management_mode,
        ColorManagementMode::Monitor
    );
    assert_eq!(snap.config.tone_map_operator, ToneMapOperator::Reinhard);
    assert!(snap.effects.adjustments.is_identity());
}

#[test]
fn t5_zoom_panel_exposes_fine_steps_presets_fit_and_locks() {
    assert_eq!(
        ZOOM_PRESETS.map(|preset| preset.zoom),
        [0.25, 0.5, 1.0, 1.5, 2.0, 4.0]
    );
    for preset in ZOOM_PRESETS {
        assert!(
            PANEL_ZOOM_SRC.contains(preset.id),
            "missing preset id {}",
            preset.id
        );
        assert!(
            PANEL_ZOOM_SRC.contains(preset.label_key),
            "missing preset key {}",
            preset.label_key
        );
        for code in ["en", "zh-CN"] {
            let tr = Translator::new(code);
            let label = tr.t(preset.label_key);
            assert_ne!(label, preset.label_key);
            assert!(
                label.ends_with('%'),
                "preset label should carry percent: {label}"
            );
        }
        assert!(zoom_preset_is_active(&preset, preset.zoom));
        assert!(!zoom_preset_is_active(&preset, preset.zoom + 0.1));
        let command = zoom_preset_command(&preset);
        if (preset.zoom - 1.0).abs() < f32::EPSILON {
            assert_eq!(command, Command::ViewActualSize);
        } else {
            assert_eq!(command, Command::ViewZoomTo(preset.zoom));
        }
    }
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    assert_eq!(en.t("panel-zoom-minus"), "-1%");
    assert_eq!(en.t("panel-zoom-plus"), "+1%");
    for key in [
        "panel-zoom-section-fine",
        "panel-zoom-section-presets",
        "panel-zoom-fit-width",
        "panel-zoom-fit-height",
        "panel-zoom-section-locks",
        "panel-zoom-fix-level",
        "panel-zoom-fix-scroll",
    ] {
        assert_ne!(en.t(key), key, "missing {key}");
        assert_ne!(zh.t(key), key, "missing zh {key}");
        assert_ne!(en.t(key), zh.t(key), "{key} should be localized");
    }
    assert!(en.t("panel-zoom-fix-level").contains("Ctrl+K"));
    assert!(zh.t("panel-zoom-fix-level").contains("Ctrl+K"));
    assert!(
        en.t("panel-zoom-fix-level")
            .to_ascii_lowercase()
            .contains("fix zoom level")
    );
    assert!(zh.t("panel-zoom-fix-scroll").contains("滚动"));

    for needle in [
        "rv-zoom-panel-body",
        "rv-zoom-minus",
        "rv-zoom-plus",
        "rv-zoom-25",
        "rv-zoom-50",
        "rv-zoom-100",
        "rv-zoom-150",
        "rv-zoom-200",
        "rv-zoom-400",
        "rv-zoom-fit",
        "rv-zoom-fit-width",
        "rv-zoom-fit-height",
        "rv-zoom-fix-level",
        "rv-zoom-fix-scroll",
        "Command::ToggleFixZoomLevel",
        "Command::ToggleFixScrollPosition",
    ] {
        assert!(
            PANEL_ZOOM_SRC.contains(needle),
            "panel_zoom.rs missing {needle}"
        );
    }
    assert!(MENUBAR_SRC.contains("rv-top-panel-scroll"));
    assert!(MENUBAR_SRC.contains("overflow_y_scroll"));
    assert!(MENUBAR_SRC.contains("panel_zoom::render_zoom_panel"));
    assert!(MENUBAR_SRC.contains("rv-menu-zoom-active-dot"));
    assert!(zoom_percent_label(1.25) == 125);
    assert!(zoom_percent_label(f32::NAN) == 0);

    // ±1% steps use zoom_fine_pct around viewport center and clamp to the shared 5%..=12000% range.
    let mut session = session_with_decoded(sg_image(1000, 800), AppConfig::default());
    session.dispatch(Command::ViewResize {
        width: 1000.0,
        height: 800.0,
    });
    session.dispatch(Command::ViewZoomTo(1.0));
    approx(session.snapshot().viewport.zoom(), 1.0);
    let minus = zoom_fine_command(&session.snapshot(), -1);
    assert_eq!(
        minus,
        Command::ViewZoomFine {
            delta_pct: -1,
            cursor_x: 500.0,
            cursor_y: 400.0
        }
    );
    session.dispatch(minus);
    approx(session.snapshot().viewport.zoom(), 0.99);
    assert_eq!(session.snapshot().osd_hint, Some(&OsdHint::ZoomPercent(99)));
    let plus = zoom_fine_command(&session.snapshot(), 1);
    assert_eq!(
        plus,
        Command::ViewZoomFine {
            delta_pct: 1,
            cursor_x: 500.0,
            cursor_y: 400.0
        }
    );
    session.dispatch(plus);
    approx(session.snapshot().viewport.zoom(), 1.0);
    for _ in 0..130 {
        session.dispatch(zoom_fine_command(&session.snapshot(), -1));
    }
    approx(session.snapshot().viewport.zoom(), MIN_ZOOM);
    session.dispatch(Command::ViewZoomTo(MAX_ZOOM - 0.01));
    session.dispatch(zoom_fine_command(&session.snapshot(), 1));
    approx(session.snapshot().viewport.zoom(), MAX_ZOOM);

    // Locks are session-only toggles with active indicator and no PersistConfig effect.
    let mut locks = ViewerSession::with_config(AppConfig::default());
    assert!(!zoom_lock_indicator_visible(
        locks.snapshot().effects.zoom_lock
    ));
    let effects = locks.dispatch(Command::ToggleFixZoomLevel);
    assert_eq!(
        effects,
        vec![Effect::ShowOsd(OsdHint::FixZoomLevelChanged(true))]
    );
    assert!(locks.snapshot().effects.zoom_lock.fix_zoom_level);
    assert!(zoom_lock_indicator_visible(
        locks.snapshot().effects.zoom_lock
    ));
    assert!(!locks.snapshot().effects.zoom_lock.fix_scroll_position);
    let effects = locks.dispatch(Command::ToggleFixScrollPosition);
    assert!(effects.is_empty());
    assert!(locks.snapshot().effects.zoom_lock.fix_scroll_position);
    let effects = locks.dispatch(Command::ToggleFixZoomLevel);
    assert_eq!(
        effects,
        vec![Effect::ShowOsd(OsdHint::FixZoomLevelChanged(false))]
    );
    assert!(!locks.snapshot().effects.zoom_lock.fix_zoom_level);
    assert!(locks.snapshot().effects.zoom_lock.fix_scroll_position);
    locks.dispatch(Command::ToggleFixScrollPosition);
    assert!(!zoom_lock_indicator_visible(
        locks.snapshot().effects.zoom_lock
    ));
}
