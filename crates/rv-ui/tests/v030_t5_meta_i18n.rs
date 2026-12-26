// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 T-5 headless contracts for MetaInfo color fields and complete bilingual FTL coverage.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{
    AppConfig, ColorInfo, ColorManagementMode, ColorPrimaries, DecodedImage, DocumentList, Effect,
    FormatKind, HdrMetadata, PixelBuffer, TransferFunction, ViewerSession,
};
use rv_ui::dialogs::meta_info::{
    META_SECTION_IMAGE, build_meta_information, format_meta_color_summary, format_meta_icc_mode,
    format_meta_information_clipboard_text, format_meta_nits, format_meta_pixel_format,
};
use rv_ui::i18n::Translator;

const PANEL_CONTROLS_SRC: &str = include_str!("../src/chrome/panel_controls.rs");
const META_INFO_SRC: &str = include_str!("../src/dialogs/meta_info.rs");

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

fn rgba16f_image(color: ColorInfo) -> DecodedImage {
    DecodedImage::from_rgba16f(
        2,
        1,
        vec![0x3c00, 0x3800, 0x3400, 0x3c00, 0, 0, 0, 0x3c00],
        FormatKind::Hdr,
    )
    .with_color(color)
}

fn meta_row(
    sections: &[rv_ui::dialogs::meta_info::MetaSection],
    tr: &Translator,
    label_key: &str,
) -> Option<String> {
    sections
        .iter()
        .find(|section| section.key == META_SECTION_IMAGE)
        .and_then(|section| {
            section
                .rows
                .iter()
                .find(|row| row.label == tr.t(label_key))
                .map(|row| row.value.clone())
        })
}

#[test]
fn t5_meta_info_shows_actual_pixel_format_color_icc_and_hdr_light_levels() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");

    // RGBA8 SDR with ICC mode Off.
    let sdr = session_with_decoded(
        sg_image(4, 3),
        AppConfig {
            color_management_mode: ColorManagementMode::Off,
            ..AppConfig::default()
        },
    );
    let sections = build_meta_information(&sdr.snapshot(), &en);
    assert_eq!(
        meta_row(&sections, &en, "meta-label-pixel-format").as_deref(),
        Some("RGBA8")
    );
    assert_eq!(
        meta_row(&sections, &en, "meta-label-color-space").as_deref(),
        Some("sRGB")
    );
    assert_eq!(
        meta_row(&sections, &en, "meta-label-icc-mode").as_deref(),
        Some("Off")
    );
    assert!(meta_row(&sections, &en, "meta-label-max-cll").is_none());
    assert!(meta_row(&sections, &en, "meta-label-max-fall").is_none());
    let zh_sections = build_meta_information(&sdr.snapshot(), &zh);
    assert_eq!(
        meta_row(&zh_sections, &zh, "meta-label-icc-mode").as_deref(),
        Some("关闭")
    );

    // RGBA16F linear HDR with embedded Display P3 ICC and MaxCLL/MaxFALL.
    let p3_icc = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        is_hdr: true,
        hdr_metadata: Some(HdrMetadata {
            max_cll: Some(1000),
            max_fall: Some(400),
            ..HdrMetadata::default()
        }),
        icc_profile: Some(Arc::from(vec![1_u8, 2, 3, 4])),
        icc_description: Some("Display P3".to_owned()),
        ..ColorInfo::srgb()
    };
    let hdr_session = session_with_decoded(
        rgba16f_image(p3_icc),
        AppConfig {
            color_management_mode: ColorManagementMode::Monitor,
            ..AppConfig::default()
        },
    );
    let hdr_en = build_meta_information(&hdr_session.snapshot(), &en);
    assert_eq!(
        meta_row(&hdr_en, &en, "meta-label-pixel-format").as_deref(),
        Some("RGBA16F Linear")
    );
    assert_eq!(
        meta_row(&hdr_en, &en, "meta-label-color-space").as_deref(),
        Some("Display P3 (ICC)")
    );
    assert_eq!(
        meta_row(&hdr_en, &en, "meta-label-icc-mode").as_deref(),
        Some("Monitor")
    );
    assert_eq!(
        meta_row(&hdr_en, &en, "meta-label-max-cll").as_deref(),
        Some("1000 cd/m²")
    );
    assert_eq!(
        meta_row(&hdr_en, &en, "meta-label-max-fall").as_deref(),
        Some("400 cd/m²")
    );
    let hdr_zh = build_meta_information(&hdr_session.snapshot(), &zh);
    assert!(
        meta_row(&hdr_zh, &zh, "meta-label-pixel-format")
            .unwrap_or_default()
            .contains("RGBA16F")
    );
    assert_eq!(
        meta_row(&hdr_zh, &zh, "meta-label-color-space").as_deref(),
        Some("Display P3（ICC）")
    );
    assert_eq!(
        meta_row(&hdr_zh, &zh, "meta-label-icc-mode").as_deref(),
        Some("显示器色彩空间")
    );
    assert!(
        meta_row(&hdr_zh, &zh, "meta-label-max-cll")
            .unwrap_or_default()
            .contains("1000")
    );
    let clipboard = format_meta_information_clipboard_text(&hdr_session.snapshot(), &en);
    assert!(clipboard.contains("RGBA16F Linear"), "{clipboard}");
    assert!(clipboard.contains("Display P3 (ICC)"), "{clipboard}");
    assert!(clipboard.contains("1000 cd/m²"), "{clipboard}");
    assert!(
        clipboard.contains(&en.t("meta-label-icc-mode")),
        "{clipboard}"
    );

    // Non-ICC Rec.2020 PQ cICP HDR: cICP summary + MaxCLL only when MaxFALL is absent.
    let cicp = ColorInfo {
        primaries: ColorPrimaries::Bt2020,
        transfer: TransferFunction::Pq,
        is_hdr: true,
        hdr_metadata: Some(HdrMetadata {
            max_cll: Some(1000),
            max_fall: None,
            ..HdrMetadata::default()
        }),
        ..ColorInfo::srgb()
    };
    let cicp_session = session_with_decoded(rgba16f_image(cicp), AppConfig::default());
    let cicp_en = build_meta_information(&cicp_session.snapshot(), &en);
    assert_eq!(
        meta_row(&cicp_en, &en, "meta-label-color-space").as_deref(),
        Some("Rec.2020 PQ (cICP)")
    );
    assert_eq!(
        meta_row(&cicp_en, &en, "meta-label-max-cll").as_deref(),
        Some("1000 cd/m²")
    );
    assert!(meta_row(&cicp_en, &en, "meta-label-max-fall").is_none());

    // Scene-linear HDR (EXR style) and generic HDR primaries.
    let linear = ColorInfo {
        primaries: ColorPrimaries::Bt709,
        transfer: TransferFunction::Linear,
        is_hdr: true,
        ..ColorInfo::srgb()
    };
    assert_eq!(
        format_meta_color_summary(&linear, &en),
        "Linear Rec.709 (HDR)"
    );
    let linear_sdr = ColorInfo {
        is_hdr: false,
        ..linear
    };
    assert_eq!(
        format_meta_color_summary(&linear_sdr, &en),
        "Linear Rec.709",
        "non-HDR linear pixels must not be labeled (HDR)"
    );
    assert_eq!(format_meta_color_summary(&linear_sdr, &zh), "线性 Rec.709");
    assert!(!format_meta_color_summary(&linear_sdr, &en).contains("HDR"));
    assert_eq!(
        format_meta_color_summary(
            &ColorInfo {
                primaries: ColorPrimaries::Bt2020,
                is_hdr: true,
                ..ColorInfo::srgb()
            },
            &en
        ),
        "Rec.2020 (HDR)"
    );
    // Embedded ICC profile without a description falls back to a localized label.
    let embedded = ColorInfo {
        icc_profile: Some(Arc::from(vec![9_u8])),
        icc_description: None,
        ..ColorInfo::srgb()
    };
    assert_eq!(format_meta_color_summary(&embedded, &en), "Embedded ICC");
    assert_ne!(format_meta_color_summary(&embedded, &zh), "Embedded ICC");
    assert_eq!(
        format_meta_color_summary(
            &ColorInfo {
                icc_profile: Some(Arc::from(vec![9_u8])),
                icc_description: Some("Adobe RGB".to_owned()),
                ..ColorInfo::srgb()
            },
            &en
        ),
        "Adobe RGB (ICC)"
    );
    assert_eq!(
        format_meta_pixel_format(&PixelBuffer::Rgba8(vec![0; 4]), &en),
        "RGBA8"
    );
    assert_eq!(
        format_meta_pixel_format(&PixelBuffer::Rgba16F(vec![0; 4]), &en),
        "RGBA16F Linear"
    );
    assert_eq!(format_meta_icc_mode(ColorManagementMode::Off, &en), "Off");
    assert_eq!(format_meta_icc_mode(ColorManagementMode::Srgb, &en), "sRGB");
    assert_eq!(
        format_meta_icc_mode(ColorManagementMode::Monitor, &en),
        "Monitor"
    );
    assert_eq!(format_meta_nits(400, &en), "400 cd/m²");
    assert_eq!(format_meta_nits(400, &zh), "400 cd/m²");
    for needle in [
        "meta-label-icc-mode",
        "meta-label-max-cll",
        "meta-label-max-fall",
        "format_meta_pixel_format",
        "format_meta_color_summary",
        "format_meta_icc_mode",
        "format_meta_nits",
    ] {
        assert!(
            META_INFO_SRC.contains(needle),
            "meta_info.rs missing {needle}"
        );
    }
}

#[test]
fn t5_new_ftl_keys_resolve_bilingually_and_modified_files_stay_within_budget() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let keys = [
        "panel-section-filter",
        "panel-filter-none",
        "panel-filter-soften",
        "panel-filter-soften-sharpen",
        "panel-section-color-adjust",
        "panel-color-invert",
        "panel-color-normal",
        "panel-color-grayscale",
        "panel-color-sepia",
        "panel-adjust-brightness",
        "panel-adjust-contrast",
        "panel-adjust-saturation",
        "panel-adjust-gamma",
        "panel-adjust-exposure",
        "panel-adjust-decrease",
        "panel-adjust-increase",
        "panel-adjust-reset",
        "panel-section-color-management",
        "panel-icc-mode",
        "panel-icc-off",
        "panel-icc-srgb",
        "panel-icc-monitor",
        "panel-icc-monitor-fallback",
        "panel-tone-map",
        "panel-tone-map-bt2408",
        "panel-tone-map-reinhard",
        "panel-tone-map-clip",
        "panel-zoom-section-fine",
        "panel-zoom-minus",
        "panel-zoom-plus",
        "panel-zoom-section-presets",
        "panel-zoom-preset-25",
        "panel-zoom-preset-50",
        "panel-zoom-preset-100",
        "panel-zoom-preset-150",
        "panel-zoom-preset-200",
        "panel-zoom-preset-400",
        "panel-zoom-fit-width",
        "panel-zoom-fit-height",
        "panel-zoom-section-locks",
        "panel-zoom-fix-level",
        "panel-zoom-fix-scroll",
        "osd-color-mode-off",
        "osd-color-mode-srgb",
        "osd-color-mode-monitor",
        "osd-fix-zoom-on",
        "osd-fix-zoom-off",
        "meta-label-icc-mode",
        "meta-label-max-cll",
        "meta-label-max-fall",
        "meta-value-pixel-format-rgba8",
        "meta-value-pixel-format-rgba16f",
        "meta-value-color-srgb",
        "meta-value-color-embedded-icc",
        "meta-color-primaries-bt709",
        "meta-color-primaries-display-p3",
        "meta-color-primaries-adobe-rgb",
        "meta-color-primaries-dci-p3",
        "meta-color-primaries-bt2020",
        "meta-color-primaries-unknown",
        "meta-color-transfer-pq",
        "meta-color-transfer-hlg",
        "meta-value-color-hdr-cicp",
        "meta-value-color-hdr",
        "meta-value-icc-mode-off",
        "meta-value-icc-mode-srgb",
        "meta-value-icc-mode-monitor",
        "meta-value-nits",
    ];
    for key in keys {
        for (code, tr) in [("en", &en), ("zh-CN", &zh)] {
            let value = tr.t(key);
            assert_ne!(value, key, "unresolved FTL key {key} in {code}");
            assert!(!value.trim().is_empty(), "empty FTL value {key} in {code}");
            assert!(!value.contains('\u{2068}') && !value.contains('\u{2069}'));
        }
    }
    // Keys with variables must also be present and format without errors in both locales.
    for key in [
        "meta-value-color-icc",
        "meta-value-color-linear-hdr",
        "meta-value-color-linear-sdr",
        "meta-value-color-hdr-cicp",
    ] {
        match key {
            "meta-value-color-icc" => {
                let en_v = en.t_args(
                    key,
                    &[("name", fluent_bundle::FluentValue::from("Display P3"))],
                );
                let zh_v = zh.t_args(
                    key,
                    &[("name", fluent_bundle::FluentValue::from("Display P3"))],
                );
                assert_eq!(en_v, "Display P3 (ICC)");
                assert_ne!(en_v, zh_v);
            }
            "meta-value-color-linear-hdr" => {
                let en_v = en.t_args(
                    key,
                    &[("primaries", fluent_bundle::FluentValue::from("Rec.709"))],
                );
                assert_eq!(en_v, "Linear Rec.709 (HDR)");
            }
            "meta-value-color-linear-sdr" => {
                let args = [("primaries", fluent_bundle::FluentValue::from("Rec.709"))];
                assert_eq!(en.t_args(key, &args), "Linear Rec.709");
                assert_eq!(zh.t_args(key, &args), "线性 Rec.709");
            }
            _ => {
                let args = [
                    ("primaries", fluent_bundle::FluentValue::from("Rec.2020")),
                    ("transfer", fluent_bundle::FluentValue::from("PQ")),
                ];
                assert_eq!(en.t_args(key, &args), "Rec.2020 PQ (cICP)");
            }
        }
    }
    assert!(PANEL_CONTROLS_SRC.contains("segmented_track"));
    for (name, lines) in [
        ("shell.rs", include_str!("../src/shell.rs").lines().count()),
        (
            "shell_actions.rs",
            include_str!("../src/shell_actions.rs").lines().count(),
        ),
        (
            "shell_effects.rs",
            include_str!("../src/shell_effects.rs").lines().count(),
        ),
        (
            "shell_render.rs",
            include_str!("../src/shell_render.rs").lines().count(),
        ),
        (
            "shell_input.rs",
            include_str!("../src/shell_input.rs").lines().count(),
        ),
        (
            "shell_modals.rs",
            include_str!("../src/shell_modals.rs").lines().count(),
        ),
        (
            "menubar.rs",
            include_str!("../src/chrome/menubar.rs").lines().count(),
        ),
        (
            "panel_image.rs",
            include_str!("../src/chrome/panel_image.rs").lines().count(),
        ),
        (
            "panel_zoom.rs",
            include_str!("../src/chrome/panel_zoom.rs").lines().count(),
        ),
        (
            "panel_controls.rs",
            include_str!("../src/chrome/panel_controls.rs")
                .lines()
                .count(),
        ),
        (
            "chrome/mod.rs",
            include_str!("../src/chrome/mod.rs").lines().count(),
        ),
        (
            "osd_and_status.rs",
            include_str!("../src/chrome/osd_and_status.rs")
                .lines()
                .count(),
        ),
        (
            "meta_info.rs",
            include_str!("../src/dialogs/meta_info.rs").lines().count(),
        ),
        ("input.rs", include_str!("../src/input.rs").lines().count()),
        (
            "reading.rs",
            include_str!("../../rv-core/src/reading.rs").lines().count(),
        ),
        (
            "session.rs",
            include_str!("../../rv-core/src/session.rs").lines().count(),
        ),
    ] {
        assert!(lines <= 700, "{name} has {lines} lines (> 700)");
    }
}
