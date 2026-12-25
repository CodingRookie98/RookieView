// SPDX-License-Identifier: GPL-3.0-only
//! `Diagnostics` Settings section: restart badge, debug log, cache budgets, and logs.

use gpui::{AnyElement, SharedString, div, prelude::*, rgb};
use rv_core::{Command, ViewSnapshot};

use super::super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, checkbox_row, text_button,
};
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;
use crate::widgets::section::{button_row, heading};

fn restart_badge(tr: &Translator, palette: &ThemePalette) -> AnyElement {
    div()
        .px_2()
        .py(gpui::px(2.0))
        .rounded_sm()
        .bg(rgb(palette.btn_active_bg))
        .text_xs()
        .text_color(rgb(palette.accent_text))
        .child(tr.t("settings-restart-required"))
        .into_any_element()
}

pub(super) fn render_diagnostics_section<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let gpu_presets = [128u32, 256, 512];
    let mut gpu_buttons = Vec::new();
    for preset in gpu_presets {
        gpu_buttons.push(text_button(
            SharedString::from(format!("rv-settings-gpu-{preset}")),
            format!("{preset} MiB"),
            ButtonVariant::from_active(snap.config.gpu_tile_budget_mib == preset),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetCacheBudgets {
                gpu_tile_budget_mib: preset,
                prefetch_budget_mib: snap.config.prefetch_budget_mib,
            }),
            actions,
        ));
    }
    let prefetch_presets = [64u32, 128, 192, 256];
    let mut prefetch_buttons = Vec::new();
    for preset in prefetch_presets {
        prefetch_buttons.push(text_button(
            SharedString::from(format!("rv-settings-prefetch-{preset}")),
            format!("{preset} MiB"),
            ButtonVariant::from_active(snap.config.prefetch_budget_mib == preset),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetCacheBudgets {
                gpu_tile_budget_mib: snap.config.gpu_tile_budget_mib,
                prefetch_budget_mib: preset,
            }),
            actions,
        ));
    }
    let debug_checked = snap.config.debug_log;
    let debug_row = checkbox_row(
        "rv-settings-debug-log",
        tr.t("settings-debug-log-label"),
        debug_checked,
        palette,
        UiAction::Dispatch(Command::SetDebugLog(!debug_checked)),
        actions,
    );
    let restart_button = text_button(
        "rv-settings-restart-now",
        tr.t("settings-restart-now"),
        ButtonVariant::Active,
        ButtonLayout::Compact,
        palette,
        UiAction::Dispatch(Command::RestartApp),
        actions,
    );
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(heading(tr.t("settings-restart-section"), palette))
                .child(button_row(vec![restart_badge(tr, palette), restart_button])),
        )
        .child(debug_row)
        .child(heading(
            format!(
                "{} ({} MiB)",
                tr.t("settings-gpu-budget-label"),
                snap.config.gpu_tile_budget_mib
            ),
            palette,
        ))
        .child(button_row(gpu_buttons))
        .child(heading(
            format!(
                "{} ({} MiB)",
                tr.t("settings-prefetch-budget-label"),
                snap.config.prefetch_budget_mib
            ),
            palette,
        ))
        .child(button_row(prefetch_buttons))
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(palette.surface_divider))
                .child(button_row(vec![
                    text_button(
                        "rv-settings-open-logs",
                        tr.t("settings-open-logs"),
                        ButtonVariant::Default,
                        ButtonLayout::Compact,
                        palette,
                        UiAction::Dispatch(Command::OpenLogsDir),
                        actions,
                    ),
                    text_button(
                        "rv-settings-export-diagnostics",
                        tr.t("settings-export-diagnostics"),
                        ButtonVariant::Default,
                        ButtonLayout::Compact,
                        palette,
                        UiAction::Dispatch(Command::ExportDiagnostics),
                        actions,
                    ),
                ])),
        )
        .into_any_element()
}
