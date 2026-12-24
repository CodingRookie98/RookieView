// SPDX-License-Identifier: GPL-3.0-only
//! Extensible Settings dialog: left category registry + section-based content modules.

mod diagnostics;
mod general;
mod photo_folders;
mod updates;
mod view_input;

use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb};
use rv_core::{UpdateMode, ViewSnapshot};

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{SettingsSection, ShellUiState, UiAction};
use crate::widgets::modal_frame;

/// Declarative Settings category registration entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsSectionSpec {
    pub section: SettingsSection,
    pub title_key: &'static str,
    pub icon: UiIcon,
}

/// Registered Settings categories. Future versions extend this registry and add a render arm.
pub const SETTINGS_SECTIONS: &[SettingsSectionSpec] = &[
    SettingsSectionSpec {
        section: SettingsSection::General,
        title_key: "settings-section-general",
        icon: UiIcon::Info,
    },
    SettingsSectionSpec {
        section: SettingsSection::ViewInput,
        title_key: "settings-section-view-input",
        icon: UiIcon::Image,
    },
    SettingsSectionSpec {
        section: SettingsSection::PhotoFolders,
        title_key: "settings-section-photo-folders",
        icon: UiIcon::Folder,
    },
    SettingsSectionSpec {
        section: SettingsSection::Updates,
        title_key: "settings-section-updates",
        icon: UiIcon::RotateCw,
    },
    SettingsSectionSpec {
        section: SettingsSection::Diagnostics,
        title_key: "settings-section-diagnostics",
        icon: UiIcon::List,
    },
];

/// Reserved future extension slots rendered as inactive placeholders in the sidebar.
pub const RESERVED_SETTINGS_SLOTS: &[&str] = &[
    "settings-slot-decoding",
    "settings-slot-color-hdr",
    "settings-slot-associations",
    "settings-slot-context-menu",
    "settings-slot-shortcuts",
];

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

fn section_tab(
    spec: &SettingsSectionSpec,
    active: bool,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.row_bg
    };
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.row_alt_bg
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.text_secondary
    };
    let action = UiAction::SetSettingsSection(spec.section);
    let id = SharedString::from(format!("rv-settings-tab-{:?}", spec.section).to_lowercase());
    div()
        .id(id)
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .text_xs()
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(spec.icon, 13.0, text_color))
        .child(tr.t(spec.title_key))
        .into_any_element()
}

/// Render the full Settings modal dialog.
pub fn render_settings_modal(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 32.0).clamp(500.0, 760.0);
    let modal_h = (view_h - 48.0).clamp(360.0, 560.0);
    let mut sidebar = div()
        .w(px(168.0))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_1()
        .pr_2()
        .border_r_1()
        .border_color(rgb(palette.surface_divider));
    for spec in SETTINGS_SECTIONS {
        sidebar = sidebar.child(section_tab(
            spec,
            ui.settings_section == spec.section,
            tr,
            palette,
            cx,
        ));
    }
    sidebar = sidebar.child(
        div()
            .pt_2()
            .mt_2()
            .border_t_1()
            .border_color(rgb(palette.surface_divider))
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("settings-more-categories")),
    );
    for slot_key in RESERVED_SETTINGS_SLOTS {
        sidebar = sidebar.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t(slot_key)),
        );
    }

    let content = match ui.settings_section {
        SettingsSection::General => general::render_general_section(snap, tr, palette, cx),
        SettingsSection::ViewInput => view_input::render_view_input_section(snap, tr, palette, cx),
        SettingsSection::PhotoFolders => {
            photo_folders::render_photo_folders_section(snap, tr, palette, cx)
        }
        SettingsSection::Updates => updates::render_updates_section(snap, ui, tr, palette, cx),
        SettingsSection::Diagnostics => {
            diagnostics::render_diagnostics_section(snap, tr, palette, cx)
        }
    };
    let title_key = match ui.settings_section {
        SettingsSection::General => "settings-section-general",
        SettingsSection::ViewInput => "settings-section-view-input",
        SettingsSection::PhotoFolders => "settings-section-photo-folders",
        SettingsSection::Updates => "settings-section-updates",
        SettingsSection::Diagnostics => "settings-section-diagnostics",
    };
    let card = modal_frame::card("rv-settings-modal", modal_w, palette, cx)
        .h(px(modal_h))
        .overflow_hidden()
        .child(modal_frame::title_bar(
            tr.t("dialog-settings-title"),
            Some(modal_frame::close_button(
                "rv-settings-close-x",
                icon(UiIcon::X, 12.0, palette.btn_text),
                palette,
                UiAction::CloseModal,
                cx,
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
                        .overflow_hidden()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr.t(title_key)),
                        )
                        .child(content),
                ),
        );
    modal_frame::backdrop("rv-settings-backdrop", palette, cx, card)
}
