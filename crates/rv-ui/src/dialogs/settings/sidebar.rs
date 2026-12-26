// SPDX-License-Identifier: GPL-3.0-only
//! Settings category registry and sidebar rendering extracted from `settings/mod.rs`.

use gpui::{AnyElement, MouseButton, SharedString, div, prelude::*, px, rgb};

use super::super::modal_controls::{DialogActionHost, DialogActions};
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::theme::ThemePalette;
use crate::ui_actions::{SettingsSection, UiAction};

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

fn section_tab<C: DialogActionHost>(
    spec: &SettingsSectionSpec,
    active: bool,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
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
        .on_click({
            let actions = actions.clone();
            move |_, window, cx| actions.dispatch(action.clone(), window, cx)
        })
        .child(icon(spec.icon, 13.0, text_color))
        .child(tr.t(spec.title_key))
        .into_any_element()
}

/// Render the Settings modal navigation sidebar with registered and reserved slots.
pub(super) fn render_settings_sidebar<C: DialogActionHost>(
    section: SettingsSection,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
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
            section == spec.section,
            tr,
            palette,
            actions,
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
    sidebar.into_any_element()
}
