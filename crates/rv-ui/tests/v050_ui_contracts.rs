// SPDX-License-Identifier: GPL-3.0-only
//! Contract and unit tests for v0.5.0 Wave 3B UI closure: `HDR Settings` panel (`Alt+H`),
//! transparency backdrop 4-mode CPU capture parity, RGBA 5-mode channel views (capture parity),
//! `MetaInfo` Ultra HDR / ISO 21496-1 Gain Map row, and line-budget / FTL checks.

use rv_core::{
    ActiveHdrPipeline, ColorChannelView, DecodedImage, FormatKind, GainMapInfo, GainMapStandard,
    HdrOutputMode, ImageMetadata, ReadingMode, TransparencyBgMode, ViewerSession,
};
use rv_ui::capture::{CapturedRgba8, compose_visible_cpu_with_bg, process_decoded_to_rgba8};
use rv_ui::dialogs::format_meta_gain_map;
use rv_ui::i18n::Translator;
use rv_ui::input::InputRouter;
use rv_ui::presenter::SurfaceRenderEffects;
use rv_ui::ui_actions::{TopPanelKind, UiAction};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn alt_h_toggles_hdr_settings_panel_and_wires_all_entry_points() {
    let router = InputRouter::default();
    assert_eq!(
        router.map_ui_action("h", false, true, false),
        Some(UiAction::ToggleTopPanel(TopPanelKind::Hdr))
    );
    let menubar = include_str!("../src/chrome/menubar.rs");
    let overflow = include_str!("../src/chrome/menubar_overflow.rs");
    let context_menu = include_str!("../src/chrome/context_menu.rs");
    assert!(menubar.contains("TopPanelKind::Hdr"));
    assert!(menubar.contains("panel_hdr::render_hdr_panel"));
    assert!(overflow.contains("UiAction::ToggleTopPanel(P::Hdr)"));
    assert!(context_menu.contains("UiAction::ToggleTopPanel(TopPanelKind::Hdr)"));

    let shell_input = include_str!("../src/shell_input.rs");
    let shell_render = include_str!("../src/shell_render.rs");
    assert!(
        shell_input.contains("active_hdr_pipeline() == rv_core::ActiveHdrPipeline::SdrSrgb")
            && shell_input.contains("root = root.bg(rgb(canvas_bg));")
    );
    assert!(shell_render.contains("WindowBackgroundAppearance::Transparent"));
    assert!(shell_render.contains("WindowBackgroundAppearance::Opaque"));
    assert!(shell_render.contains("hdr_display_caps"));
}

#[test]
fn compose_visible_cpu_with_bg_matches_all_four_transparency_modes() {
    let transparent =
        CapturedRgba8::from_parts(16, 16, [0, 0, 0, 0].repeat(16 * 16)).expect("16x16 frame");
    let theme_bg = 0x20_30_40_u32;

    let checker = compose_visible_cpu_with_bg(
        &transparent,
        None,
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        16,
        16,
        theme_bg,
        TransparencyBgMode::Checkerboard,
        true,
    )
    .expect("checkerboard compose");
    // (0,0) is light cell (0.76 * 255 ≈ 194); (8,0) is dark cell (0.56 * 255 ≈ 143).
    assert_eq!(&checker.rgba8[0..4], &[194, 194, 194, 255]);
    assert_eq!(&checker.rgba8[8 * 4..8 * 4 + 4], &[143, 143, 143, 255]);

    let black = compose_visible_cpu_with_bg(
        &transparent,
        None,
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        16,
        16,
        theme_bg,
        TransparencyBgMode::Black,
        true,
    )
    .expect("black compose");
    assert_eq!(&black.rgba8[0..4], &[0, 0, 0, 255]);

    let white = compose_visible_cpu_with_bg(
        &transparent,
        None,
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        16,
        16,
        theme_bg,
        TransparencyBgMode::White,
        true,
    )
    .expect("white compose");
    assert_eq!(&white.rgba8[0..4], &[255, 255, 255, 255]);

    let theme = compose_visible_cpu_with_bg(
        &transparent,
        None,
        ReadingMode::Single,
        1.0,
        0.0,
        0.0,
        16,
        16,
        theme_bg,
        TransparencyBgMode::ThemeBg,
        true,
    )
    .expect("theme compose");
    assert_eq!(&theme.rgba8[0..4], &[0x20, 0x30, 0x40, 255]);
}

#[test]
fn channel_view_capture_isolates_rgb_and_linear_alpha_without_background() {
    let img = DecodedImage::from_rgba8(1, 1, vec![200, 100, 50, 128], FormatKind::Png);
    let noop_cm = |_: &mut [u8],
                   _: &rv_core::ColorInfo,
                   _: rv_core::ColorManagementMode,
                   _: Option<&[u8]>| {};

    let r = process_decoded_to_rgba8(
        &img,
        &SurfaceRenderEffects {
            channel_view: ColorChannelView::Red,
            ..SurfaceRenderEffects::default()
        },
        &noop_cm,
    )
    .expect("red channel");
    assert_eq!(r.rgba8[0], r.rgba8[1]);
    assert_eq!(r.rgba8[1], r.rgba8[2]);
    assert_eq!(r.rgba8[3], 255);
    assert!(r.rgba8[0].abs_diff(200) <= 1);

    let g = process_decoded_to_rgba8(
        &img,
        &SurfaceRenderEffects {
            channel_view: ColorChannelView::Green,
            ..SurfaceRenderEffects::default()
        },
        &noop_cm,
    )
    .expect("green channel");
    assert!(g.rgba8[0].abs_diff(100) <= 1);
    assert_eq!(g.rgba8[3], 255);

    let b = process_decoded_to_rgba8(
        &img,
        &SurfaceRenderEffects {
            channel_view: ColorChannelView::Blue,
            ..SurfaceRenderEffects::default()
        },
        &noop_cm,
    )
    .expect("blue channel");
    assert!(b.rgba8[0].abs_diff(50) <= 1);
    assert_eq!(b.rgba8[3], 255);

    let cm_called = AtomicBool::new(false);
    let a = process_decoded_to_rgba8(
        &img,
        &SurfaceRenderEffects {
            channel_view: ColorChannelView::Alpha,
            ..SurfaceRenderEffects::default()
        },
        &|_, _, _, _| cm_called.store(true, Ordering::SeqCst),
    )
    .expect("alpha channel");
    assert!(
        !cm_called.load(Ordering::SeqCst),
        "Alpha view must bypass color management"
    );
    assert_eq!(a.rgba8, vec![128, 128, 128, 255]);
}

#[test]
fn single_channel_capture_converts_source_to_srgb_before_extraction_and_monitor_on_gray() {
    use rv_core::{ColorInfo, ColorManagementMode, ColorPrimaries, TransferFunction};
    use std::sync::Mutex;

    let mut img = DecodedImage::from_rgba8(1, 1, vec![200, 50, 10, 128], FormatKind::Png);
    img.color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Srgb,
        is_hdr: false,
        hdr_metadata: None,
        icc_profile: Some(std::sync::Arc::from(vec![1u8; 4])),
        icc_description: Some("Display P3".to_owned()),
        gain_map: None,
    };

    let calls = Mutex::new(Vec::<(ColorPrimaries, ColorManagementMode, bool)>::new());
    let out = process_decoded_to_rgba8(
        &img,
        &SurfaceRenderEffects {
            channel_view: ColorChannelView::Red,
            color_management_mode: ColorManagementMode::Monitor,
            monitor_icc: Some(std::sync::Arc::from(vec![2u8; 4])),
            ..SurfaceRenderEffects::default()
        },
        &|pixels, color, mode, mon_icc| {
            calls
                .lock()
                .expect("calls lock")
                .push((color.primaries, mode, mon_icc.is_some()));
            if mode == ColorManagementMode::Srgb {
                // Simulate P3->sRGB shift before channel extraction.
                pixels[0] = 220;
                pixels[1] = 40;
                pixels[2] = 5;
            } else if mode == ColorManagementMode::Monitor {
                // Simulate monitor curve applied strictly to the extracted grayscale pixels.
                assert_eq!(pixels[0], pixels[1]);
                assert_eq!(pixels[1], pixels[2]);
                for ch in &mut pixels[..3] {
                    *ch = ch.saturating_sub(10);
                }
            }
        },
    )
    .expect("monitor single channel");

    let recorded = calls.into_inner().expect("recorded calls");
    assert_eq!(
        recorded,
        vec![
            (ColorPrimaries::DisplayP3, ColorManagementMode::Srgb, false),
            (ColorPrimaries::Bt709, ColorManagementMode::Monitor, true),
        ]
    );
    assert_eq!(out.rgba8, vec![210, 210, 210, 255]);
}

#[test]
fn meta_info_formats_gain_map_in_both_locales_and_omits_when_absent() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let info = GainMapInfo {
        standard: GainMapStandard::Both,
        is_multichannel: true,
        gain_map_max_stops: Some(2.5),
        hdr_capacity_min: Some(0.0),
        hdr_capacity_max: Some(3.0),
        base_rendition_is_hdr: false,
        has_mpf_secondary: true,
    };
    let text_en = format_meta_gain_map(&info, &en);
    assert!(text_en.contains("ISO 21496-1"));
    assert!(text_en.contains("3-ch"));
    assert!(text_en.contains("2.50"));
    assert!(text_en.contains("Metadata probe only"));

    let text_zh = format_meta_gain_map(&info, &zh);
    assert!(text_zh.contains("ISO 21496-1"));
    assert!(text_zh.contains("3 通道"));
    assert!(text_zh.contains("仅探测元数据"));

    let mut session = ViewerSession::empty();
    let empty_sections = rv_ui::dialogs::build_meta_information(&session.snapshot(), &en);
    assert!(
        !empty_sections
            .iter()
            .flat_map(|s| &s.rows)
            .any(|row| row.label == en.t("meta-label-gain-map"))
    );
    let _ = session.dispatch(rv_core::Command::SetHdrOutputMode(HdrOutputMode::On));
    assert_eq!(session.snapshot().config.hdr_output_mode, HdrOutputMode::On);
    let _ = ActiveHdrPipeline::SdrSrgb;
    let _ = ImageMetadata::default();
}

#[test]
fn wave_3b_ui_keys_exist_in_en_and_zh_cn_and_respect_line_budgets() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    for key in [
        "panel-title-hdr",
        "panel-hdr-section-status",
        "panel-hdr-section-mode",
        "panel-hdr-mode-off",
        "panel-hdr-mode-auto",
        "panel-hdr-mode-on",
        "panel-hdr-pipeline-scrgb",
        "panel-hdr-pipeline-pq",
        "panel-hdr-pipeline-sdr",
        "panel-hdr-reset-overrides",
        "panel-section-transparency-bg",
        "panel-bg-checkerboard",
        "panel-bg-black",
        "panel-bg-white",
        "panel-bg-theme",
        "panel-section-channel-view",
        "panel-channel-rgb",
        "panel-channel-r",
        "panel-channel-g",
        "panel-channel-b",
        "panel-channel-a",
        "meta-label-gain-map",
    ] {
        assert_ne!(en.t(key), key, "missing en key {key}");
        assert_ne!(zh.t(key), key, "missing zh-CN key {key}");
    }
    for (name, lines, max) in [
        (
            "shell.rs",
            include_str!("../src/shell.rs").lines().count(),
            700,
        ),
        (
            "shell_render.rs",
            include_str!("../src/shell_render.rs").lines().count(),
            700,
        ),
        (
            "chrome/mod.rs",
            include_str!("../src/chrome/mod.rs").lines().count(),
            700,
        ),
        (
            "chrome/panel_image.rs",
            include_str!("../src/chrome/panel_image.rs").lines().count(),
            700,
        ),
        (
            "chrome/panel_hdr.rs",
            include_str!("../src/chrome/panel_hdr.rs").lines().count(),
            700,
        ),
        (
            "dialogs/meta_info.rs",
            include_str!("../src/dialogs/meta_info.rs").lines().count(),
            700,
        ),
    ] {
        assert!(lines <= max, "{name} has {lines} lines (> {max})");
    }
}

#[test]
fn hdr_button_is_active_only_when_native_hdr_pipeline_is_active() {
    use rv_core::HdrDisplayCapabilities;
    use rv_ui::chrome::hdr_button_is_active;

    for mode in [HdrOutputMode::Off, HdrOutputMode::Auto, HdrOutputMode::On] {
        let sdr = HdrDisplayCapabilities {
            active_pipeline: ActiveHdrPipeline::SdrSrgb,
            ..HdrDisplayCapabilities::default()
        };
        assert!(
            !hdr_button_is_active(&sdr, mode),
            "mode {mode:?} must not show active HDR when pipeline is SdrSrgb"
        );
        for active in [ActiveHdrPipeline::ScRgbLinear, ActiveHdrPipeline::Hdr10Pq] {
            let caps = HdrDisplayCapabilities {
                active_pipeline: active,
                ..HdrDisplayCapabilities::default()
            };
            assert!(
                hdr_button_is_active(&caps, mode),
                "mode {mode:?} must show active HDR when pipeline is {active:?}"
            );
        }
    }
}

#[test]
fn top_panel_metrics_prevent_horizontal_overflow_and_bound_height() {
    use rv_ui::chrome::top_panel_metrics;

    for (vw, vh) in [
        (240.0, 200.0),
        (320.0, 240.0),
        (360.0, 300.0),
        (1200.0, 800.0),
    ] {
        let top_offset = 64.0;
        let (margin, panel_w, panel_max_h) = top_panel_metrics(vw, vh, top_offset);
        assert!(
            panel_w + margin * 2.0 <= vw + 1e-4,
            "vw={vw}: panel_w={panel_w} + 2*margin={} overflows viewport",
            margin * 2.0
        );
        assert!(
            (180.0..=300.0).contains(&panel_w),
            "vw={vw}: panel_w={panel_w} out of [180, 300]"
        );
        assert!(
            panel_max_h >= 120.0,
            "vh={vh}: panel_max_h={panel_max_h} < 120"
        );
        if vh >= top_offset + 132.0 {
            assert!(
                top_offset + panel_max_h <= vh - 12.0 + 1e-4,
                "vh={vh}: panel overflows bottom"
            );
        }
    }
    let (m240, w240, _) = top_panel_metrics(240.0, 200.0, 64.0);
    assert_eq!(m240, 6.0);
    assert_eq!(w240, 228.0);
    let (m1200, w1200, _) = top_panel_metrics(1200.0, 800.0, 64.0);
    assert_eq!(m1200, 12.0);
    assert_eq!(w1200, 300.0);
}
