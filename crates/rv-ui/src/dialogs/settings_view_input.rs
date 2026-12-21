// SPDX-License-Identifier: GPL-3.0-only
//! `View & Input` Settings section (including v0.1.3 delete defaults and confirmation policy).

use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::{Command, DeleteMode, EscAction, InputProfile, NavBoundaryPolicy, ViewSnapshot};

use super::{button_row, checkbox_row, heading, option_button};
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

fn disabled_checked_row(id: &'static str, label: String, palette: &ThemePalette) -> AnyElement {
    let mut indicator = div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_shrink_0()
        .rounded_sm()
        .border_1()
        .border_color(rgb(palette.text_muted))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(palette.surface_bg));
    indicator = indicator.child(
        div()
            .w(px(8.0))
            .h(px(8.0))
            .rounded_sm()
            .bg(rgb(palette.text_muted)),
    );
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .py_1()
        .rounded_sm()
        .child(indicator)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(label),
        )
        .into_any_element()
}

pub(super) fn render_view_input_section(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let profile_buttons = vec![
        option_button(
            "rv-settings-profile-default",
            tr.t("settings-input-profile-default"),
            snap.input_profile == InputProfile::BandiViewDefault,
            palette,
            UiAction::Dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault)),
            cx,
        ),
        option_button(
            "rv-settings-profile-classic",
            tr.t("settings-input-profile-classic"),
            snap.input_profile == InputProfile::ClassicZoom,
            palette,
            UiAction::Dispatch(Command::SetInputProfile(InputProfile::ClassicZoom)),
            cx,
        ),
    ];
    let esc_buttons = vec![
        option_button(
            "rv-settings-esc-exit",
            tr.t("settings-esc-exit-app"),
            snap.esc_action == EscAction::ExitApp,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitApp)),
            cx,
        ),
        option_button(
            "rv-settings-esc-fs-only",
            tr.t("settings-esc-exit-fullscreen-only"),
            snap.esc_action == EscAction::ExitFullscreenOnly,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitFullscreenOnly)),
            cx,
        ),
        option_button(
            "rv-settings-esc-fs-then-app",
            tr.t("settings-esc-exit-fullscreen-then-app"),
            snap.esc_action == EscAction::ExitFullscreenThenApp,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp)),
            cx,
        ),
    ];
    let nav_buttons = vec![
        option_button(
            "rv-settings-nav-stop",
            tr.t("settings-nav-boundary-stop"),
            snap.nav_boundary == NavBoundaryPolicy::StopWithHint,
            palette,
            UiAction::Dispatch(Command::SetNavBoundary(NavBoundaryPolicy::StopWithHint)),
            cx,
        ),
        option_button(
            "rv-settings-nav-wrap",
            tr.t("settings-nav-boundary-wrap"),
            snap.nav_boundary == NavBoundaryPolicy::Wrap,
            palette,
            UiAction::Dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap)),
            cx,
        ),
    ];
    let delete_buttons = vec![
        option_button(
            "rv-settings-delete-recycle",
            tr.t("settings-delete-mode-recycle"),
            snap.delete_mode == DeleteMode::RecycleBin,
            palette,
            UiAction::Dispatch(Command::SetDeleteMode(DeleteMode::RecycleBin)),
            cx,
        ),
        option_button(
            "rv-settings-delete-permanent",
            tr.t("settings-delete-mode-permanent"),
            snap.delete_mode == DeleteMode::Permanent,
            palette,
            UiAction::Dispatch(Command::SetDeleteMode(DeleteMode::Permanent)),
            cx,
        ),
    ];
    let confirm_label = tr.t("settings-confirm-delete-to-trash");
    let confirm_row = if snap.delete_mode == DeleteMode::Permanent {
        disabled_checked_row("rv-settings-confirm-delete-trash", confirm_label, palette)
    } else {
        checkbox_row(
            "rv-settings-confirm-delete-trash",
            confirm_label,
            snap.confirm_delete_to_trash,
            palette,
            UiAction::Dispatch(Command::SetConfirmDeleteToTrash(
                !snap.confirm_delete_to_trash,
            )),
            cx,
        )
    };
    let mut section = div()
        .flex()
        .flex_col()
        .gap_3()
        .child(heading(tr.t("settings-input-profile-label"), palette))
        .child(button_row(profile_buttons))
        .child(heading(tr.t("settings-esc-action-label"), palette))
        .child(button_row(esc_buttons))
        .child(heading(tr.t("settings-nav-boundary-label"), palette))
        .child(button_row(nav_buttons))
        .child(heading(tr.t("settings-delete-mode-label"), palette))
        .child(button_row(delete_buttons))
        .child(confirm_row);
    if snap.delete_mode == DeleteMode::Permanent {
        section = section.child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-confirm-delete-permanent-note")),
        );
    }
    section = section
        .child(heading(tr.t("settings-group-paired-label"), palette))
        .child(checkbox_row(
            "rv-settings-group-paired-files",
            tr.t("settings-group-paired-files"),
            snap.group_paired_files,
            palette,
            UiAction::Dispatch(Command::SetGroupPairedFiles(!snap.group_paired_files)),
            cx,
        ))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-group-paired-note")),
        );
    section.into_any_element()
}
