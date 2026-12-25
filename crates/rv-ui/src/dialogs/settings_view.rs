// SPDX-License-Identifier: GPL-3.0-only
//! Lazy child entity for the Settings modal (owns tab/advanced-row state locally).

use gpui::{Context, IntoElement, Render, WeakEntity, Window, div};

use super::modal_controls::{DialogActionHost, DialogActions, viewport_dims};
use super::settings::render_settings_view;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{SettingsSection, UiAction};

/// Child view created on demand when the Settings modal opens; dropped on close.
pub struct SettingsModalView {
    parent: WeakEntity<ViewerShell>,
    section: SettingsSection,
    show_update_advanced: bool,
}

impl SettingsModalView {
    pub(crate) fn new(
        parent: WeakEntity<ViewerShell>,
        section: SettingsSection,
        show_update_advanced: bool,
    ) -> Self {
        Self {
            parent,
            section,
            show_update_advanced,
        }
    }

    /// Select a settings category locally without re-rendering the parent shell.
    pub(crate) fn set_section(&mut self, section: SettingsSection, cx: &mut Context<Self>) {
        if self.section != section {
            self.section = section;
            cx.notify();
        }
    }

    /// Expand or collapse the advanced update-manifest URL row locally.
    pub(crate) fn toggle_update_advanced(&mut self, cx: &mut Context<Self>) {
        self.show_update_advanced = !self.show_update_advanced;
        cx.notify();
    }
}

impl DialogActionHost for SettingsModalView {
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            UiAction::SetSettingsSection(section) => self.set_section(section, cx),
            UiAction::ToggleUpdateAdvanced => self.toggle_update_advanced(cx),
            other => {
                if let Some(parent) = self.parent.upgrade() {
                    parent.update(cx, |shell, parent_cx| {
                        shell.handle_ui_action(other, window, parent_cx);
                    });
                }
            }
        }
    }
}

impl Render for SettingsModalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(parent) = self.parent.upgrade() else {
            return div().into_any_element();
        };
        let (view_w, view_h) = viewport_dims(window);
        let actions = DialogActions::new(cx.weak_entity());
        let section = self.section;
        let show_update_advanced = self.show_update_advanced;
        parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let palette = ThemePalette::from_preference(snap.config.theme, shell.os_is_dark);
            render_settings_view(
                &snap,
                section,
                show_update_advanced,
                view_w,
                view_h,
                &shell.translator,
                &palette,
                &actions,
            )
        })
    }
}
