// SPDX-License-Identifier: GPL-3.0-only
//! `HDR Settings` top-bar panel (`TopPanelKind::Hdr`, `Alt+H`): read-only display/image HDR
//! telemetry, persisted output mode & luminance overrides, tone mapping, and session EV.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::{
    ActiveHdrPipeline, Command, GainMapStandard, HdrDisplayCapabilities, HdrOutputMode, LoadState,
    ToneMapOperator, TransferFunction, ViewSnapshot,
};

use super::super::action_button;
use super::super::panel_controls::{button_row, section_label};
use super::super::panel_image::{AdjustmentField, IMAGE_TONE_MAP_OPTIONS, adjustment_row};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};

/// HDR output mode buttons in display order: `(mode, element id, Fluent key)`.
pub const HDR_OUTPUT_MODE_OPTIONS: [(HdrOutputMode, &str, &str); 3] = [
    (HdrOutputMode::Off, "rv-hdr-mode-off", "panel-hdr-mode-off"),
    (
        HdrOutputMode::Auto,
        "rv-hdr-mode-auto",
        "panel-hdr-mode-auto",
    ),
    (HdrOutputMode::On, "rv-hdr-mode-on", "panel-hdr-mode-on"),
];

/// Peak luminance override presets in cd/m² (`None` = follow detected display value).
pub const HDR_PEAK_PRESETS: [(Option<u32>, &str); 5] = [
    (None, "rv-hdr-peak-auto"),
    (Some(400), "rv-hdr-peak-400"),
    (Some(600), "rv-hdr-peak-600"),
    (Some(1000), "rv-hdr-peak-1000"),
    (Some(4000), "rv-hdr-peak-4000"),
];

/// SDR white-level override presets in cd/m² (`None` = follow detected OS slider value).
pub const HDR_SDR_WHITE_PRESETS: [(Option<f32>, &str); 6] = [
    (None, "rv-hdr-white-auto"),
    (Some(80.0), "rv-hdr-white-80"),
    (Some(160.0), "rv-hdr-white-160"),
    (Some(200.0), "rv-hdr-white-200"),
    (Some(250.0), "rv-hdr-white-250"),
    (Some(300.0), "rv-hdr-white-300"),
];

/// Whether the top-bar HDR button should render its active state/label.
pub fn hdr_button_is_active(caps: &HdrDisplayCapabilities, mode: HdrOutputMode) -> bool {
    caps.active_pipeline != ActiveHdrPipeline::SdrSrgb || mode != HdrOutputMode::Auto
}

/// Localized label for the top-bar / overflow HDR button (`HDR` vs `HDR (On)`).
pub fn hdr_menu_label(
    caps: &HdrDisplayCapabilities,
    mode: HdrOutputMode,
    tr: &Translator,
) -> String {
    if hdr_button_is_active(caps, mode) {
        tr.t("menu-hdr-checked")
    } else {
        tr.t("menu-hdr-unchecked")
    }
}

/// Localized label describing the effective HDR presentation pipeline.
pub fn format_active_pipeline(pipeline: ActiveHdrPipeline, tr: &Translator) -> String {
    tr.t(match pipeline {
        ActiveHdrPipeline::SdrSrgb => "panel-hdr-pipeline-sdr",
        ActiveHdrPipeline::ScRgbLinear => "panel-hdr-pipeline-scrgb",
        ActiveHdrPipeline::Hdr10Pq => "panel-hdr-pipeline-pq",
    })
}

/// Localized label describing the active monitor's HDR hardware / OS enable state.
pub fn format_display_hdr_status(caps: &HdrDisplayCapabilities, tr: &Translator) -> String {
    if caps.hdr_enabled {
        tr.t("panel-hdr-status-enabled")
    } else if caps.hdr_supported {
        tr.t("panel-hdr-status-supported-off")
    } else {
        tr.t("panel-hdr-status-unsupported")
    }
}

fn info_row(label: String, value: String, palette: &ThemePalette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex_shrink_0()
                .text_color(rgb(palette.text_muted))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_right()
                .text_color(rgb(palette.text_primary))
                .child(value),
        )
        .into_any_element()
}

fn format_source_transfer(transfer: TransferFunction, tr: &Translator) -> String {
    tr.t(match transfer {
        TransferFunction::Srgb => "meta-value-color-srgb",
        TransferFunction::Linear => "panel-hdr-transfer-linear",
        TransferFunction::Pq => "meta-color-transfer-pq",
        TransferFunction::Hlg => "meta-color-transfer-hlg",
        TransferFunction::Unknown => "meta-value-missing",
    })
}

fn format_gain_map_badge(standard: GainMapStandard, tr: &Translator) -> String {
    tr.t(match standard {
        GainMapStandard::Iso21496_1 => "meta-gain-map-std-iso",
        GainMapStandard::UltraHdrXmp => "meta-gain-map-std-xmp",
        GainMapStandard::Both => "meta-gain-map-std-both",
    })
}

fn white_preset_matches(active: Option<f32>, preset: Option<f32>) -> bool {
    match (active, preset) {
        (None, None) => true,
        (Some(a), Some(b)) => (a - b).abs() < 0.5,
        _ => false,
    }
}

/// Render the `HDR Settings` top-right panel body.
pub(super) fn render_hdr_panel(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let caps = &ui.hdr_display_caps;
    let missing = tr.t("meta-value-missing");
    let display_name = caps
        .display_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| missing.clone());
    let detected_peak = caps
        .detected_peak_nits
        .map(|nits| {
            tr.t_args(
                "panel-hdr-nits",
                &[("value", FluentValue::from(nits.to_string()))],
            )
        })
        .unwrap_or_else(|| missing.clone());
    let detected_white = caps
        .detected_sdr_white_nits
        .map(|nits| {
            tr.t_args(
                "panel-hdr-nits",
                &[("value", FluentValue::from(format!("{nits:.0}")))],
            )
        })
        .unwrap_or_else(|| missing.clone());

    let mut telemetry = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(info_row(
            tr.t("panel-hdr-display-name"),
            display_name,
            palette,
        ))
        .child(info_row(
            tr.t("panel-hdr-display-status"),
            format_display_hdr_status(caps, tr),
            palette,
        ))
        .child(info_row(
            tr.t("panel-hdr-detected-peak"),
            detected_peak,
            palette,
        ))
        .child(info_row(
            tr.t("panel-hdr-detected-white"),
            detected_white,
            palette,
        ))
        .child(info_row(
            tr.t("panel-hdr-active-pipeline"),
            format_active_pipeline(caps.active_pipeline, tr),
            palette,
        ));

    if let LoadState::Ready { image, .. } = snap.state {
        telemetry = telemetry.child(info_row(
            tr.t("panel-hdr-source-transfer"),
            format_source_transfer(image.color.transfer, tr),
            palette,
        ));
        if let Some(meta) = image.color.hdr_metadata {
            if let Some(max_cll) = meta.max_cll {
                telemetry = telemetry.child(info_row(
                    tr.t("meta-label-max-cll"),
                    tr.t_args(
                        "panel-hdr-nits",
                        &[("value", FluentValue::from(max_cll.to_string()))],
                    ),
                    palette,
                ));
            }
            if let Some(max_fall) = meta.max_fall {
                telemetry = telemetry.child(info_row(
                    tr.t("meta-label-max-fall"),
                    tr.t_args(
                        "panel-hdr-nits",
                        &[("value", FluentValue::from(max_fall.to_string()))],
                    ),
                    palette,
                ));
            }
        }
        if let Some(gm) = snap
            .document
            .metadata
            .and_then(|m| m.gain_map)
            .or(image.color.gain_map)
        {
            telemetry = telemetry.child(info_row(
                tr.t("meta-label-gain-map"),
                format_gain_map_badge(gm.standard, tr),
                palette,
            ));
        }
    }

    let mode_buttons = HDR_OUTPUT_MODE_OPTIONS
        .iter()
        .map(|(mode, id, key)| {
            action_button(
                *id,
                tr.t(key),
                snap.config.hdr_output_mode == *mode,
                palette,
                UiAction::Dispatch(Command::SetHdrOutputMode(*mode)),
                cx,
            )
        })
        .collect();

    let peak_buttons = HDR_PEAK_PRESETS
        .iter()
        .map(|(preset, id)| {
            let label = preset
                .map(|nits| nits.to_string())
                .unwrap_or_else(|| tr.t("panel-hdr-auto-value"));
            action_button(
                *id,
                label,
                snap.config.hdr_peak_nits_override == *preset,
                palette,
                UiAction::Dispatch(Command::SetHdrPeakNitsOverride(*preset)),
                cx,
            )
        })
        .collect();

    let white_buttons = HDR_SDR_WHITE_PRESETS
        .iter()
        .map(|(preset, id)| {
            let label = preset
                .map(|nits| format!("{nits:.0}"))
                .unwrap_or_else(|| tr.t("panel-hdr-auto-value"));
            action_button(
                *id,
                label,
                white_preset_matches(snap.config.hdr_sdr_white_nits_override, *preset),
                palette,
                UiAction::Dispatch(Command::SetHdrSdrWhiteNitsOverride(*preset)),
                cx,
            )
        })
        .collect();

    let tone_buttons = IMAGE_TONE_MAP_OPTIONS
        .iter()
        .map(|(operator, _id, key)| {
            let id = match operator {
                ToneMapOperator::Bt2408 => "rv-hdr-tone-bt2408",
                ToneMapOperator::Reinhard => "rv-hdr-tone-reinhard",
                ToneMapOperator::Clip => "rv-hdr-tone-clip",
            };
            action_button(
                id,
                tr.t(key),
                snap.config.tone_map_operator == *operator,
                palette,
                UiAction::Dispatch(Command::SetToneMapOperator(*operator)),
                cx,
            )
        })
        .collect();

    div()
        .id("rv-hdr-panel-body")
        .flex()
        .flex_col()
        .gap_2()
        .max_h(px(520.0))
        .overflow_y_scroll()
        .pr_1()
        .child(section_label(tr.t("panel-hdr-section-status"), palette))
        .child(telemetry)
        .child(section_label(tr.t("panel-hdr-section-mode"), palette))
        .child(button_row(mode_buttons))
        .child(section_label(tr.t("panel-hdr-peak-override"), palette))
        .child(button_row(peak_buttons))
        .child(section_label(tr.t("panel-hdr-white-override"), palette))
        .child(button_row(white_buttons))
        .child(button_row(vec![action_button(
            "rv-hdr-reset-overrides",
            tr.t("panel-hdr-reset-overrides"),
            false,
            palette,
            UiAction::Dispatch(Command::ResetHdrOverrides),
            cx,
        )]))
        .child(section_label(tr.t("panel-tone-map"), palette))
        .child(button_row(tone_buttons))
        .child(adjustment_row(
            AdjustmentField::ExposureEv,
            snap.effects.adjustments,
            tr,
            palette,
            cx,
        ))
        .into_any_element()
}
