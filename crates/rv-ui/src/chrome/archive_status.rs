// SPDX-License-Identifier: GPL-3.0-only
//! Non-blocking solid 7z scan progress strip and quiet centered archive error panel.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::ViewSnapshot;

use crate::archive_flow::{ArchiveUiError, SolidScanProgress};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction};

/// One actionable control in the archive error panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveErrorAction {
    Retry,
    ChooseExtractor,
    GoParent,
    Cancel,
}

/// Action button matrix derived only from [`ArchiveUiError`] flags.
pub fn archive_error_actions(error: &ArchiveUiError) -> Vec<ArchiveErrorAction> {
    let mut actions = Vec::new();
    if error.can_retry {
        actions.push(ArchiveErrorAction::Retry);
    }
    if error.can_choose_tool {
        actions.push(ArchiveErrorAction::ChooseExtractor);
    }
    if error.can_go_parent {
        actions.push(ArchiveErrorAction::GoParent);
    }
    actions.push(ArchiveErrorAction::Cancel);
    actions
}

/// Known-total fraction in `0.0..=1.0`; `None` when total is unknown or zero.
pub fn solid_progress_fraction(progress: &SolidScanProgress) -> Option<f32> {
    let total = progress.total?;
    if total == 0 {
        return None;
    }
    Some(progress.done.min(total) as f32 / total as f32)
}

/// Localized solid-scan status line; never fabricates a percentage for unknown totals.
pub fn format_solid_progress_text(progress: &SolidScanProgress, tr: &Translator) -> String {
    match progress.total {
        Some(total) if total > 0 => tr.t_args(
            "archive-solid-scanning-known",
            &[
                (
                    "done",
                    FluentValue::from(progress.done.min(total).to_string()),
                ),
                ("total", FluentValue::from(total.to_string())),
            ],
        ),
        _ => tr.t_args(
            "archive-solid-scanning-unknown",
            &[("done", FluentValue::from(progress.done.to_string()))],
        ),
    }
}

/// Render the non-blocking inline solid-scan strip (intentionally compact at 360 px).
pub(super) fn render_solid_progress(
    progress: &SolidScanProgress,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let strip_w = (view_w - 24.0).clamp(220.0, 460.0);
    let mut strip = div()
        .id("rv-archive-solid-progress")
        .absolute()
        .bottom(px(16.0))
        .left(px(12.0))
        .w(px(strip_w))
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(palette.surface_elevated_bg))
        .border_1()
        .border_color(rgb(palette.surface_border))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .text_xs()
        .text_color(rgb(palette.text_primary))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_1()
                .min_w(px(120.0))
                .child(format_solid_progress_text(progress, tr)),
        );
    if let Some(pct) = solid_progress_fraction(progress) {
        strip = strip.child(
            div()
                .w_full()
                .h(px(3.0))
                .rounded_sm()
                .bg(rgb(palette.progress_track_bg))
                .child(
                    div()
                        .h(px(3.0))
                        .rounded_sm()
                        .w(px((strip_w - 20.0) * pct))
                        .bg(rgb(palette.progress_fill_bg)),
                ),
        );
    }
    strip
        .child(
            div()
                .id("rv-archive-solid-cancel")
                .px_2()
                .py_1()
                .rounded_sm()
                .border_1()
                .border_color(rgb(palette.btn_border))
                .bg(rgb(palette.btn_bg))
                .cursor_pointer()
                .text_color(rgb(palette.btn_text))
                .child(tr.t("dialog-cancel"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.handle_ui_action(UiAction::CancelArchiveOperation, window, cx);
                })),
        )
        .into_any_element()
}

fn action_button(
    id: &'static str,
    label: String,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(palette.btn_border))
        .bg(rgb(palette.btn_bg))
        .text_color(rgb(palette.btn_text))
        .text_xs()
        .cursor_pointer()
        .child(label)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .into_any_element()
}

/// Render the quiet centered archive error panel (never shows raw CLI or secrets).
pub(super) fn render_archive_error_panel(
    error: &ArchiveUiError,
    view_w: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let panel_w = (view_w - 24.0).clamp(260.0, 500.0);
    let reason = match error.kind {
        rv_core::ArchiveErrorKind::PasswordRequired => tr.t("archive-password-required"),
        rv_core::ArchiveErrorKind::WrongPassword => tr.t("archive-password-wrong"),
        rv_core::ArchiveErrorKind::EncryptedHeader => tr.t("archive-password-encrypted-header"),
        kind => crate::error_format::format_archive_error_kind(kind, tr),
    };
    div()
        .id("rv-archive-error-panel")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(panel_w))
                .p_4()
                .rounded_lg()
                .bg(rgb(palette.surface_elevated_bg))
                .border_1()
                .border_color(rgb(palette.surface_border))
                .flex()
                .flex_col()
                .gap_2()
                .text_xs()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(palette.text_primary))
                        .child(tr.t("archive-error-title")),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_color(rgb(palette.text_secondary))
                        .child(reason),
                )
                .child(action_row(error, tr, palette, cx)),
        )
        .into_any_element()
}

fn action_row(
    error: &ArchiveUiError,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().items_center().gap_2();
    for action in archive_error_actions(error) {
        let (id, key, ui_action) = match action {
            ArchiveErrorAction::Retry => (
                "rv-archive-error-retry",
                "archive-error-retry",
                UiAction::RetryArchiveOpen,
            ),
            ArchiveErrorAction::ChooseExtractor => (
                "rv-archive-error-choose-extractor",
                "archive-error-choose-extractor",
                UiAction::PickExternalArchiveTool,
            ),
            ArchiveErrorAction::GoParent => (
                "rv-archive-error-parent",
                "archive-error-parent",
                UiAction::NavigateArchiveParent,
            ),
            ArchiveErrorAction::Cancel => (
                "rv-archive-error-cancel",
                "archive-error-cancel",
                UiAction::DismissArchiveError,
            ),
        };
        row = row.child(action_button(id, tr.t(key), palette, ui_action, cx));
    }
    row.into_any_element()
}

/// Combined renderer for inline solid progress, guided archive error panel,
/// and fallback generic error state (mutually exclusive to prevent overlap).
pub(super) fn render_status_layers(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: super::ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> Vec<AnyElement> {
    let mut layers = Vec::new();
    let tr = params.translator;
    let palette = params.palette;
    if let Some(progress) = &ui.archive.solid_progress {
        layers.push(render_solid_progress(
            progress,
            params.view_w,
            tr,
            palette,
            cx,
        ));
    }
    if let Some(error) = ui.archive.last_error.as_ref() {
        if snap.startup_error.is_some() {
            if let Some(err_layer) = super::osd_and_status::render_error_state(snap, tr, palette) {
                layers.push(err_layer);
            }
        } else if !matches!(snap.state, rv_core::LoadState::Loading(_))
            && ui.archive.password_modal.is_none()
        {
            layers.push(render_archive_error_panel(
                error,
                params.view_w,
                tr,
                palette,
                cx,
            ));
        }
    } else if let Some(err_layer) = super::osd_and_status::render_error_state(snap, tr, palette) {
        layers.push(err_layer);
    }
    layers
}
