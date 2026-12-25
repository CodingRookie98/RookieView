// SPDX-License-Identifier: GPL-3.0-only
//! Lazy child entity for the Update modal (owns transient progress state and notifies locally).

use gpui::{Context, IntoElement, Render, WeakEntity, Window, div};

use super::modal_controls::{DialogActionHost, DialogActions, viewport_dims};
use super::update::render_update_view;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Child view created on demand when the Update modal opens; progress state drops on close.
pub struct UpdateModalView {
    parent: WeakEntity<ViewerShell>,
    last_progress: Option<(u64, u64)>,
}

impl UpdateModalView {
    pub(crate) fn new(parent: WeakEntity<ViewerShell>) -> Self {
        Self {
            parent,
            last_progress: None,
        }
    }

    /// Record a background download progress tick and repaint only this child entity.
    pub(crate) fn on_download_progress(
        &mut self,
        downloaded_bytes: u64,
        total_bytes: u64,
        cx: &mut Context<Self>,
    ) {
        self.last_progress = Some((downloaded_bytes, total_bytes));
        cx.notify();
    }

    /// Repaint only this child entity after a lifecycle update-state change.
    pub(crate) fn notify_update(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Last progress tick observed by this view, if any.
    #[cfg(test)]
    pub(crate) fn last_progress(&self) -> Option<(u64, u64)> {
        self.last_progress
    }
}

impl DialogActionHost for UpdateModalView {
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(parent) = self.parent.upgrade() {
            parent.update(cx, |shell, parent_cx| {
                shell.handle_ui_action(action, window, parent_cx);
            });
        }
    }
}

impl Render for UpdateModalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(parent) = self.parent.upgrade() else {
            return div().into_any_element();
        };
        let (view_w, _) = viewport_dims(window);
        let actions = DialogActions::new(cx.weak_entity());
        parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let palette = ThemePalette::from_preference(snap.config.theme, shell.os_is_dark);
            render_update_view(
                &snap,
                &shell.ui_state,
                view_w,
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
    use gpui::WeakEntity;

    #[test]
    fn fresh_update_child_has_no_transient_progress() {
        let view = UpdateModalView::new(WeakEntity::new_invalid());
        assert_eq!(view.last_progress(), None);
    }
}
