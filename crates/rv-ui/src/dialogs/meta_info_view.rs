// SPDX-License-Identifier: GPL-3.0-only
//! Lazy child entity for the Meta Information modal (caches formatted sections until close).

use gpui::{Context, IntoElement, Render, WeakEntity, Window, div};

use super::meta_info::{MetaSection, render_meta_info_sections};
use super::modal_controls::{DialogActionHost, DialogActions, viewport_dims};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Child view created on demand when the metadata modal opens; cached rows drop on close.
pub struct MetaInfoModalView {
    parent: WeakEntity<ViewerShell>,
    sections: Vec<MetaSection>,
    map_coords: Option<(f64, f64)>,
}

impl MetaInfoModalView {
    pub(crate) fn new(
        parent: WeakEntity<ViewerShell>,
        sections: Vec<MetaSection>,
        map_coords: Option<(f64, f64)>,
    ) -> Self {
        Self {
            parent,
            sections,
            map_coords,
        }
    }

    /// Number of cached metadata sections (state lifetime observable in tests).
    #[cfg(test)]
    pub(crate) fn cached_section_count(&self) -> usize {
        self.sections.len()
    }
}

impl DialogActionHost for MetaInfoModalView {
    fn handle_dialog_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let local_copy = matches!(action, UiAction::CopyMetaInfoToClipboard);
        if let Some(parent) = self.parent.upgrade() {
            parent.update(cx, |shell, parent_cx| {
                shell.handle_ui_action(action, window, parent_cx);
            });
        }
        if local_copy {
            // Repaint this child locally for copy feedback; the parent toast remains host-owned.
            cx.notify();
        }
    }
}

impl Render for MetaInfoModalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(parent) = self.parent.upgrade() else {
            return div().into_any_element();
        };
        let (view_w, view_h) = viewport_dims(window);
        let actions = DialogActions::new(cx.weak_entity());
        let sections = &self.sections;
        let map_coords = self.map_coords;
        parent.read_with(&*cx, |shell, _| {
            let snap = shell.session.snapshot();
            let palette = ThemePalette::from_preference(snap.config.theme, shell.os_is_dark);
            render_meta_info_sections(
                sections.clone(),
                map_coords,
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
    use gpui::WeakEntity;

    #[test]
    fn cached_sections_are_owned_by_the_lazy_view() {
        let sections = vec![MetaSection {
            key: "image",
            title: "Image".to_owned(),
            rows: Vec::new(),
        }];
        let view = MetaInfoModalView::new(WeakEntity::new_invalid(), sections, Some((1.0, 2.0)));
        assert_eq!(view.cached_section_count(), 1);
        assert_eq!(view.map_coords, Some((1.0, 2.0)));
    }
}
