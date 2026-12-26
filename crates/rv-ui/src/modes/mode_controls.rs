// SPDX-License-Identifier: GPL-3.0-only
//! Reading-mode selector (`Single`, `Dual L->R`, `Dual R->L`, cover toggle) and multi-window controls.

use std::path::Path;

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, rgb};
use rv_core::{Command, ReadingMode, ViewSnapshot};

use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Human-readable label for a [`ReadingMode`] (English default).
pub fn reading_mode_label(mode: ReadingMode) -> &'static str {
    match mode {
        ReadingMode::Single => "Single",
        ReadingMode::DualLtr { .. } => "Dual L→R",
        ReadingMode::DualRtl { .. } => "Dual R→L",
    }
}

/// Localized label for a [`ReadingMode`].
pub fn reading_mode_label_localized(mode: ReadingMode, tr: &Translator) -> String {
    match mode {
        ReadingMode::Single => tr.t("panel-mode-single"),
        ReadingMode::DualLtr { .. } => tr.t("panel-mode-dual-ltr"),
        ReadingMode::DualRtl { .. } => tr.t("panel-mode-dual-rtl"),
    }
}

/// Whether `mode` is one of the two-page spread reading modes.
pub fn is_dual_reading_mode(mode: ReadingMode) -> bool {
    matches!(
        mode,
        ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. }
    )
}

/// Whether separate cover page mode is enabled for `mode`.
pub fn cover_separate_enabled(mode: ReadingMode) -> bool {
    match mode {
        ReadingMode::Single => false,
        ReadingMode::DualLtr { cover_separate } | ReadingMode::DualRtl { cover_separate } => {
            cover_separate
        }
    }
}

/// Construct a dual-page reading mode while preserving the existing `cover_separate` flag.
pub fn dual_mode_preserving_cover(current: ReadingMode, rtl: bool) -> ReadingMode {
    let cover_separate = cover_separate_enabled(current);
    if rtl {
        ReadingMode::DualRtl { cover_separate }
    } else {
        ReadingMode::DualLtr { cover_separate }
    }
}

/// Format the spread indicator string (`Spread [g/total]`, English default).
pub fn format_spread_indicator(spread_position: Option<(usize, usize)>) -> String {
    format_spread_indicator_localized(spread_position, &Translator::default())
}

/// Format the spread indicator string using `tr`.
pub fn format_spread_indicator_localized(
    spread_position: Option<(usize, usize)>,
    tr: &Translator,
) -> String {
    match spread_position {
        Some((group, total)) => tr.t_args(
            "panel-spread-indicator",
            &[
                ("group", FluentValue::from(group.to_string())),
                ("total", FluentValue::from(total.to_string())),
            ],
        ),
        None => tr.t("panel-spread-none"),
    }
}

fn mode_button(
    id: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    palette: &ThemePalette,
    cmd: Command,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.btn_bg
    };
    let border = if active {
        palette.btn_active_border
    } else {
        palette.btn_border
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_xs()
        .text_color(rgb(text_color))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(UiAction::Dispatch(cmd.clone()), window, cx);
        }))
        .child(label.into())
        .into_any_element()
}

/// Render reading-mode & multi-window quick controls inside the `Image` panel or mode strip.
pub fn render_mode_controls(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let is_single = snap.document.reading_mode == ReadingMode::Single;
    let is_ltr = matches!(snap.document.reading_mode, ReadingMode::DualLtr { .. });
    let is_rtl = matches!(snap.document.reading_mode, ReadingMode::DualRtl { .. });
    let dual_active = is_dual_reading_mode(snap.document.reading_mode);
    let cover_active = cover_separate_enabled(snap.document.reading_mode);

    let spread_text: SharedString =
        format_spread_indicator_localized(snap.document.spread_position, tr).into();
    let mode_name = reading_mode_label_localized(snap.document.reading_mode, tr);
    let mode_summary: SharedString = tr
        .t_args(
            "panel-mode-summary",
            &[("mode", FluentValue::from(mode_name.as_str()))],
        )
        .into();

    let mut reading_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_1()
        .child(mode_button(
            "rv-mode-single",
            tr.t("panel-mode-single"),
            is_single,
            palette,
            Command::SetReadingMode(ReadingMode::Single),
            cx,
        ))
        .child(mode_button(
            "rv-mode-dual-ltr",
            tr.t("panel-mode-dual-ltr-key"),
            is_ltr,
            palette,
            Command::SetReadingMode(dual_mode_preserving_cover(
                snap.document.reading_mode,
                false,
            )),
            cx,
        ))
        .child(mode_button(
            "rv-mode-dual-rtl",
            tr.t("panel-mode-dual-rtl-key"),
            is_rtl,
            palette,
            Command::SetReadingMode(dual_mode_preserving_cover(snap.document.reading_mode, true)),
            cx,
        ));

    if dual_active {
        reading_row = reading_row.child(mode_button(
            "rv-mode-cover-sep",
            tr.t("panel-mode-cover-sep"),
            cover_active,
            palette,
            Command::ToggleCoverSeparate,
            cx,
        ));
    }

    let window_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_1()
        .child(mode_button(
            "rv-win-always-on-top",
            tr.t("panel-win-always-on-top"),
            snap.chrome.always_on_top,
            palette,
            Command::ToggleAlwaysOnTop,
            cx,
        ))
        .child(mode_button(
            "rv-win-mini-title",
            tr.t("panel-win-mini-title"),
            snap.chrome.mini_title,
            palette,
            Command::ToggleMiniTitle,
            cx,
        ))
        .child(mode_button(
            "rv-win-hide-chrome",
            tr.t("panel-win-hide-chrome"),
            snap.chrome.hide_chrome,
            palette,
            Command::ToggleHideChrome,
            cx,
        ))
        .child(mode_button(
            "rv-win-new-window",
            tr.t("panel-win-new-window"),
            false,
            palette,
            Command::OpenNewWindow(snap.document.current_path.map(Path::to_path_buf)),
            cx,
        ));

    div()
        .id("rv-mode-controls")
        .flex()
        .flex_col()
        .gap_2()
        .text_color(rgb(palette.text_primary))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .text_xs()
                .text_color(rgb(palette.text_secondary))
                .child(mode_summary)
                .child(spread_text),
        )
        .child(reading_row)
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-section-window-chrome")),
        )
        .child(window_row)
        .into_any_element()
}
