// SPDX-License-Identifier: GPL-3.0-only
//! Extensible Settings dialog: left category registry + section-based content modules.

mod diagnostics;
mod general;
mod photo_folders;
mod sidebar;
mod updates;
mod view_input;

use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px};
use rv_core::{UpdateMode, ViewSnapshot};

use super::modal_controls::{DialogActionHost, DialogActions, backdrop, card, close_button};
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::theme::ThemePalette;
use crate::ui_actions::{SettingsSection, ShellUiState, UiAction};
use crate::widgets::modal_frame;

pub use sidebar::{RESERVED_SETTINGS_SLOTS, SETTINGS_SECTIONS, SettingsSectionSpec};

/// Applies one linked checkbox toggle to the current [`UpdateMode`].
///
/// Level 1 = automatic checks, level 2 = automatic download, level 3 = apply on exit.
/// Checking a deeper level implies all shallower levels; unchecking disables deeper ones.
pub fn mode_after_toggle(current: UpdateMode, level: u8, checked: bool) -> UpdateMode {
    match (level, checked) {
        (1, true) => UpdateMode::CheckOnly,
        (1, false) => UpdateMode::Manual,
        (2, true) => UpdateMode::AutoDownload,
        (2, false) => UpdateMode::CheckOnly,
        (3, true) => UpdateMode::AutoApplyOnExit,
        (3, false) => UpdateMode::AutoDownload,
        _ => current,
    }
}

/// Render the full Settings modal dialog for a [`ViewerShell`](crate::shell::ViewerShell) context.
pub fn render_settings_modal<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<C>,
) -> AnyElement {
    let actions = DialogActions::from_context(cx);
    render_settings_view(
        snap,
        ui.settings_section,
        ui.show_update_advanced,
        view_w,
        view_h,
        tr,
        palette,
        &actions,
    )
}

/// Render the Settings dialog body from explicit local view state.
#[expect(
    clippy::too_many_arguments,
    reason = "settings view forwards snapshot, section state, viewport, translator, palette, and context"
)]
pub(crate) fn render_settings_view<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    section: SettingsSection,
    show_update_advanced: bool,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let modal_w = (view_w - 32.0).clamp(500.0, 760.0);
    let modal_h = (view_h - 48.0).clamp(360.0, 560.0);
    let sidebar = sidebar::render_settings_sidebar(section, tr, palette, actions);

    let content = match section {
        SettingsSection::General => general::render_general_section(snap, tr, palette, actions),
        SettingsSection::ViewInput => {
            view_input::render_view_input_section(snap, tr, palette, actions)
        }
        SettingsSection::PhotoFolders => {
            photo_folders::render_photo_folders_section(snap, tr, palette, actions)
        }
        SettingsSection::Updates => {
            updates::render_updates_section(snap, show_update_advanced, tr, palette, actions)
        }
        SettingsSection::Diagnostics => {
            diagnostics::render_diagnostics_section(snap, tr, palette, actions)
        }
    };
    let title_key = match section {
        SettingsSection::General => "settings-section-general",
        SettingsSection::ViewInput => "settings-section-view-input",
        SettingsSection::PhotoFolders => "settings-section-photo-folders",
        SettingsSection::Updates => "settings-section-updates",
        SettingsSection::Diagnostics => "settings-section-diagnostics",
    };
    let card = card("rv-settings-modal", modal_w, palette)
        .h(px(modal_h))
        .overflow_hidden()
        .child(modal_frame::title_bar(
            tr.t("dialog-settings-title"),
            Some(close_button(
                "rv-settings-close-x",
                icon(UiIcon::X, 12.0, palette.btn_text),
                palette,
                UiAction::CloseModal,
                actions,
            )),
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h_0()
                .gap_3()
                .child(sidebar)
                .child(
                    div()
                        .id("rv-settings-content")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .overflow_y_scroll()
                        .pb_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr.t(title_key)),
                        )
                        .child(content),
                ),
        );
    backdrop("rv-settings-backdrop", palette, actions, card)
}
