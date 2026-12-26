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

    /// Apply a Settings-local UI action; returns true when the child owns this action.
    fn apply_local_action(&mut self, action: &UiAction) -> bool {
        match action {
            UiAction::SetSettingsSection(section) => {
                self.section = *section;
                true
            }
            UiAction::ToggleUpdateAdvanced => {
                self.show_update_advanced = !self.show_update_advanced;
                true
            }
            _ => false,
        }
    }

    /// Mirror the child-owned state into the parent shell's `ui_state`.
    fn mirror_state_to_parent(&self, cx: &mut Context<Self>) {
        if let Some(parent) = self.parent.upgrade() {
            let section = self.section;
            let show_update_advanced = self.show_update_advanced;
            parent.update(cx, |shell, _| {
                mirror_settings_state_to_ui_state(
                    &mut shell.ui_state,
                    section,
                    show_update_advanced,
                );
            });
        }
    }
}

/// Keep `ShellUiState` in lockstep with the Settings child entity's local state.
pub(crate) fn mirror_settings_state_to_ui_state(
    ui_state: &mut crate::ui_actions::ShellUiState,
    section: SettingsSection,
    show_update_advanced: bool,
) {
    ui_state.settings_section = section;
    ui_state.show_update_advanced = show_update_advanced;
}

impl DialogActionHost for SettingsModalView {
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The child is the single source for the selected category and advanced-row flag;
        // mirror every local change into the parent's ui_state so closing and reopening
        // Settings restores the same view without re-entering parent action dispatch.
        let before = (self.section, self.show_update_advanced);
        if self.apply_local_action(&action) {
            if (self.section, self.show_update_advanced) != before {
                cx.notify();
            }
            self.mirror_state_to_parent(cx);
            return;
        }
        if let Some(parent) = self.parent.upgrade() {
            parent.update(cx, |shell, parent_cx| {
                shell.handle_ui_action(action, window, parent_cx);
            });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_actions::{SettingsSection, ShellUiState};
    use gpui::WeakEntity;

    #[test]
    fn reopen_lifecycle_restores_host_ui_state_after_settings_actions_round_trip() {
        let mut ui = ShellUiState::default();
        let mut first = SettingsModalView::new(
            WeakEntity::new_invalid(),
            ui.settings_section,
            ui.show_update_advanced,
        );
        assert_eq!(
            (first.section, first.show_update_advanced),
            (SettingsSection::General, false)
        );

        assert!(
            first.apply_local_action(&UiAction::SetSettingsSection(SettingsSection::Diagnostics))
        );
        mirror_settings_state_to_ui_state(&mut ui, first.section, first.show_update_advanced);
        assert_eq!(ui.settings_section, SettingsSection::Diagnostics);
        assert!(first.apply_local_action(&UiAction::ToggleUpdateAdvanced));
        mirror_settings_state_to_ui_state(&mut ui, first.section, first.show_update_advanced);
        assert!(ui.show_update_advanced);
        assert_eq!(
            (first.section, first.show_update_advanced),
            (SettingsSection::Diagnostics, true)
        );
        drop(first);

        // Close drops the child entity; reopening seeds a fresh child from the retained host state.
        let reopened = SettingsModalView::new(
            WeakEntity::new_invalid(),
            ui.settings_section,
            ui.show_update_advanced,
        );
        assert_eq!(
            (reopened.section, reopened.show_update_advanced),
            (SettingsSection::Diagnostics, true)
        );
    }
}
