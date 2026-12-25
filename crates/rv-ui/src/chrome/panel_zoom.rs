// SPDX-License-Identifier: GPL-3.0-only
//! Zoom top-bar panel: fine ±1% steps, 25%..400% presets, quick fit policies and the
//! session-only Fix zoom level (Ctrl+K) / Fix scroll position page-turn locks.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, div, prelude::*, px};
use rv_core::{Command, FitPolicy, ViewSnapshot, ZoomLockState};

use super::action_button;
use super::panel_controls::{button_row, section_label};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// One quick-zoom preset button in the Zoom panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomPreset {
    pub zoom: f32,
    pub id: &'static str,
    pub label_key: &'static str,
}

/// Quick presets in display order (25%..400%).
pub const ZOOM_PRESETS: [ZoomPreset; 6] = [
    ZoomPreset {
        zoom: 0.25,
        id: "rv-zoom-25",
        label_key: "panel-zoom-preset-25",
    },
    ZoomPreset {
        zoom: 0.5,
        id: "rv-zoom-50",
        label_key: "panel-zoom-preset-50",
    },
    ZoomPreset {
        zoom: 1.0,
        id: "rv-zoom-100",
        label_key: "panel-zoom-preset-100",
    },
    ZoomPreset {
        zoom: 1.5,
        id: "rv-zoom-150",
        label_key: "panel-zoom-preset-150",
    },
    ZoomPreset {
        zoom: 2.0,
        id: "rv-zoom-200",
        label_key: "panel-zoom-preset-200",
    },
    ZoomPreset {
        zoom: 4.0,
        id: "rv-zoom-400",
        label_key: "panel-zoom-preset-400",
    },
];

/// Integer percentage shown in the panel readout.
pub fn zoom_percent_label(zoom: f32) -> u32 {
    if zoom.is_finite() {
        (zoom * 100.0).round().max(0.0) as u32
    } else {
        0
    }
}

/// Fine ±1% step around the viewport center (same source as Shift+wheel 1% steps).
pub fn zoom_fine_command(snap: &ViewSnapshot<'_>, delta_pct: i32) -> Command {
    let (view_w, view_h) = snap.viewport.viewport_size();
    Command::ViewZoomFine {
        delta_pct,
        cursor_x: view_w * 0.5,
        cursor_y: view_h * 0.5,
    }
}

/// Command dispatched by a quick preset (100% uses actual-size so mode stays consistent).
pub fn zoom_preset_command(preset: &ZoomPreset) -> Command {
    if (preset.zoom - 1.0).abs() < f32::EPSILON {
        Command::ViewActualSize
    } else {
        Command::ViewZoomTo(preset.zoom)
    }
}

/// Whether a preset button should render active for the current zoom.
pub fn zoom_preset_is_active(preset: &ZoomPreset, zoom: f32) -> bool {
    (zoom - preset.zoom).abs() < 0.01
}

/// Whether the top-bar Zoom button should show the lightweight active-lock indicator.
pub fn zoom_lock_indicator_visible(lock: ZoomLockState) -> bool {
    lock.any_enabled()
}

/// Render the complete Zoom panel body.
pub(super) fn render_zoom_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let zoom = snap.viewport.zoom();
    let pct = zoom_percent_label(zoom);
    let zoom_label = tr.t_args(
        "panel-zoom-current",
        &[("pct", FluentValue::from(pct.to_string()))],
    );
    let lock = snap.effects.zoom_lock;
    let mut root = div()
        .id("rv-zoom-panel-body")
        .flex()
        .flex_col()
        .gap_2()
        .max_h(px(520.0))
        .overflow_y_scroll()
        .pr_1()
        .child(zoom_label)
        .child(section_label(tr.t("panel-zoom-section-fine"), palette))
        .child(button_row(vec![
            action_button(
                "rv-zoom-minus",
                tr.t("panel-zoom-minus"),
                false,
                palette,
                UiAction::Dispatch(zoom_fine_command(snap, -1)),
                cx,
            ),
            action_button(
                "rv-zoom-plus",
                tr.t("panel-zoom-plus"),
                false,
                palette,
                UiAction::Dispatch(zoom_fine_command(snap, 1)),
                cx,
            ),
        ]))
        .child(section_label(tr.t("panel-zoom-section-presets"), palette));
    let preset_buttons = ZOOM_PRESETS
        .iter()
        .map(|preset| {
            action_button(
                preset.id,
                tr.t(preset.label_key),
                zoom_preset_is_active(preset, zoom),
                palette,
                UiAction::Dispatch(zoom_preset_command(preset)),
                cx,
            )
        })
        .collect();
    root = root
        .child(button_row(preset_buttons))
        .child(button_row(vec![
            action_button(
                "rv-zoom-fit",
                tr.t("panel-zoom-fit"),
                snap.fit_policy == FitPolicy::FitWindow,
                palette,
                UiAction::Dispatch(Command::ViewFit),
                cx,
            ),
            action_button(
                "rv-zoom-fit-width",
                tr.t("panel-zoom-fit-width"),
                snap.fit_policy == FitPolicy::FitWidth,
                palette,
                UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitWidth)),
                cx,
            ),
            action_button(
                "rv-zoom-fit-height",
                tr.t("panel-zoom-fit-height"),
                snap.fit_policy == FitPolicy::FitHeight,
                palette,
                UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitHeight)),
                cx,
            ),
        ]));
    root = root
        .child(section_label(tr.t("panel-zoom-section-locks"), palette))
        .child(button_row(vec![
            action_button(
                "rv-zoom-fix-level",
                tr.t("panel-zoom-fix-level"),
                lock.fix_zoom_level,
                palette,
                UiAction::Dispatch(Command::ToggleFixZoomLevel),
                cx,
            ),
            action_button(
                "rv-zoom-fix-scroll",
                tr.t("panel-zoom-fix-scroll"),
                lock.fix_scroll_position,
                palette,
                UiAction::Dispatch(Command::ToggleFixScrollPosition),
                cx,
            ),
        ]));
    root.into_any_element()
}
