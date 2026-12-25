// SPDX-License-Identifier: GPL-3.0-only
//! `View & Input` Settings section (including delete defaults and confirmation policy).

use gpui::{AnyElement, div, prelude::*, rgb};
use rv_core::{
    Command, DeleteMode, EscAction, GroupingPreference, InputProfile, NavBoundaryPolicy,
    ViewSnapshot,
};

use super::super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, checkbox_row,
    disabled_checked_row, text_button,
};
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;
use crate::widgets::section::{button_row, heading};

pub(super) fn render_view_input_section<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let profile_buttons = vec![
        text_button(
            "rv-settings-profile-default",
            tr.t("settings-input-profile-default"),
            ButtonVariant::from_active(snap.config.input_profile == InputProfile::BandiViewDefault),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault)),
            actions,
        ),
        text_button(
            "rv-settings-profile-classic",
            tr.t("settings-input-profile-classic"),
            ButtonVariant::from_active(snap.config.input_profile == InputProfile::ClassicZoom),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetInputProfile(InputProfile::ClassicZoom)),
            actions,
        ),
    ];
    let esc_buttons = vec![
        text_button(
            "rv-settings-esc-exit",
            tr.t("settings-esc-exit-app"),
            ButtonVariant::from_active(snap.config.esc_action == EscAction::ExitApp),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitApp)),
            actions,
        ),
        text_button(
            "rv-settings-esc-fs-only",
            tr.t("settings-esc-exit-fullscreen-only"),
            ButtonVariant::from_active(snap.config.esc_action == EscAction::ExitFullscreenOnly),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitFullscreenOnly)),
            actions,
        ),
        text_button(
            "rv-settings-esc-fs-then-app",
            tr.t("settings-esc-exit-fullscreen-then-app"),
            ButtonVariant::from_active(snap.config.esc_action == EscAction::ExitFullscreenThenApp),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp)),
            actions,
        ),
    ];
    let nav_buttons = vec![
        text_button(
            "rv-settings-nav-stop",
            tr.t("settings-nav-boundary-stop"),
            ButtonVariant::from_active(snap.config.nav_boundary == NavBoundaryPolicy::StopWithHint),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetNavBoundary(NavBoundaryPolicy::StopWithHint)),
            actions,
        ),
        text_button(
            "rv-settings-nav-wrap",
            tr.t("settings-nav-boundary-wrap"),
            ButtonVariant::from_active(snap.config.nav_boundary == NavBoundaryPolicy::Wrap),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap)),
            actions,
        ),
    ];
    let delete_buttons = vec![
        text_button(
            "rv-settings-delete-recycle",
            tr.t("settings-delete-mode-recycle"),
            ButtonVariant::from_active(snap.config.delete_mode == DeleteMode::RecycleBin),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetDeleteMode(DeleteMode::RecycleBin)),
            actions,
        ),
        text_button(
            "rv-settings-delete-permanent",
            tr.t("settings-delete-mode-permanent"),
            ButtonVariant::from_active(snap.config.delete_mode == DeleteMode::Permanent),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetDeleteMode(DeleteMode::Permanent)),
            actions,
        ),
    ];
    let confirm_label = tr.t("settings-confirm-delete-to-trash");
    let confirm_row = if snap.config.delete_mode == DeleteMode::Permanent {
        disabled_checked_row("rv-settings-confirm-delete-trash", confirm_label, palette)
    } else {
        checkbox_row(
            "rv-settings-confirm-delete-trash",
            confirm_label,
            snap.config.confirm_delete_to_trash,
            palette,
            UiAction::Dispatch(Command::SetConfirmDeleteToTrash(
                !snap.config.confirm_delete_to_trash,
            )),
            actions,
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
    if snap.config.delete_mode == DeleteMode::Permanent {
        section = section.child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-confirm-delete-permanent-note")),
        );
    }
    let grouping_pref_buttons = vec![
        text_button(
            "rv-settings-grouping-jpeg-first",
            tr.t("settings-grouping-pref-jpeg-first"),
            ButtonVariant::from_active(
                snap.config.grouping_preference == GroupingPreference::JpegFirst,
            ),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetGroupingPreference(
                GroupingPreference::JpegFirst,
            )),
            actions,
        ),
        text_button(
            "rv-settings-grouping-raw-first",
            tr.t("settings-grouping-pref-raw-first"),
            ButtonVariant::from_active(
                snap.config.grouping_preference == GroupingPreference::RawFirst,
            ),
            ButtonLayout::Compact,
            palette,
            UiAction::Dispatch(Command::SetGroupingPreference(GroupingPreference::RawFirst)),
            actions,
        ),
    ];
    section = section
        .child(heading(tr.t("settings-group-paired-label"), palette))
        .child(checkbox_row(
            "rv-settings-group-paired-files",
            tr.t("settings-group-paired-files"),
            snap.config.group_paired_files,
            palette,
            UiAction::Dispatch(Command::SetGroupPairedFiles(
                !snap.config.group_paired_files,
            )),
            actions,
        ))
        .child(heading(tr.t("settings-grouping-pref-label"), palette))
        .child(button_row(grouping_pref_buttons))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-group-paired-note")),
        );
    section.into_any_element()
}
