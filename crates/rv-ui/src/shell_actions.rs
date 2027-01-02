// SPDX-License-Identifier: GPL-3.0-only
//! UI action dispatch, clipboard helpers, sibling-folder navigation, and asynchronous file
//! copy/move orchestration extracted from `shell.rs`.

use std::path::Path;
use std::time::Duration;

use fluent_bundle::FluentValue;
use gpui::{AsyncApp, ClipboardItem, Context, PathPromptOptions, WeakEntity, Window};
use rv_core::{Command, ImageMetadata, LoadState, OverlayState, ViewSnapshot, ViewerSession};

use super::{HostPlatform, ViewerShell, persist_config_for_session};
use crate::archive_flow::is_archive_read_only;
use crate::chrome::{
    hidden_hover_bar_items, hidden_menu_items, spawn_hover_bar_grace, visible_hover_bar_items,
};
use crate::i18n::Translator;
use crate::ui_actions::{
    OSD_AUTO_DISMISS_DELAY, OsdDismissTransition, UiAction, UiModalKind, arm_osd_dismiss,
    observe_osd_hint, take_osd_dismiss_deadline,
};

impl ViewerShell {
    pub(super) fn execute_ui_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            UiAction::Dispatch(cmd) => {
                let _ = self.close_overflow_menus(cx);
                self.dispatch_command(cmd, window, cx);
            }
            UiAction::Rotate180 => self.dispatch_rotate_180(window, cx),
            UiAction::ToggleTopPanel(panel) => {
                let _ = self.close_overflow_menus(cx);
                if self.ui_state.active_top_panel == Some(panel) {
                    self.ui_state.active_top_panel = None;
                } else {
                    self.ui_state.active_top_panel = Some(panel);
                }
                cx.notify();
            }
            UiAction::CloseTopPanel => {
                if self.ui_state.active_top_panel.take().is_some() {
                    cx.notify();
                }
            }
            UiAction::ToggleMenuOverflow => {
                if self.ui_state.menu_overflow_open {
                    let _ = self.close_overflow_menus(cx);
                } else {
                    if matches!(
                        self.session.snapshot().chrome.overlay,
                        OverlayState::ContextMenu { .. }
                    ) {
                        let _ = self.session.dispatch(Command::CloseOverlays);
                    }
                    self.ui_state.active_top_panel = None;
                    let _ = self.close_overflow_menus(cx);
                    self.ui_state.menu_overflow_open = true;
                    cx.notify();
                }
            }
            UiAction::ToggleHoverBarOverflow => {
                if self.ui_state.hover_bar_overflow_open {
                    let _ = self.close_overflow_menus(cx);
                } else {
                    if matches!(
                        self.session.snapshot().chrome.overlay,
                        OverlayState::ContextMenu { .. }
                    ) {
                        let _ = self.session.dispatch(Command::CloseOverlays);
                    }
                    self.ui_state.active_top_panel = None;
                    self.ui_state.menu_overflow_open = false;
                    self.ui_state.hover_bar_overflow_open = true;
                    self.ui_state.hover_bar_grace_active = false;
                    self.ui_state.hover_generation = self.ui_state.hover_generation.wrapping_add(1);
                    cx.notify();
                }
            }
            UiAction::CloseOverflowMenus => {
                if self.close_overflow_menus(cx) {
                    window.focus(&self.focus_handle, cx);
                }
            }
            UiAction::OpenModal(modal) => {
                if modal == UiModalKind::DeleteConfirm {
                    return;
                }
                let _ = self.close_overflow_menus(cx);
                if modal == UiModalKind::Rename {
                    self.open_rename_modal(cx);
                    return;
                }
                self.ui_state.rename_dialog = None;
                if self.ui_state.active_modal == UiModalKind::DeleteConfirm {
                    let _ = crate::delete_flow::cancel_delete_dialog(&mut self.ui_state);
                }
                if modal == UiModalKind::FileNavigator {
                    self.ui_state.file_nav_selected =
                        self.session.snapshot().document.current_index.unwrap_or(0);
                    self.refresh_paired_candidates(cx);
                }
                if modal == UiModalKind::WhatsNew
                    && self.ui_state.whats_new_notes.is_none()
                    && let Some(notes) = self.current_release_notes()
                {
                    self.ui_state.whats_new_notes = Some(notes);
                }
                self.ui_state.active_modal = modal;
                self.ui_state.active_top_panel = None;
                self.sync_modal_views(window, cx);
                if modal == UiModalKind::MetaInformation {
                    self.refresh_paired_candidates(cx);
                }
                cx.notify();
            }
            UiAction::CloseModal => {
                if self.ui_state.active_modal == UiModalKind::ArchivePassword {
                    self.cancel_archive_password(cx);
                } else if self.ui_state.active_modal == UiModalKind::Rename {
                    self.cancel_rename(cx);
                } else if self.ui_state.active_modal == UiModalKind::DeleteConfirm {
                    self.cancel_delete_ui(cx);
                } else if self.ui_state.active_modal == UiModalKind::WhatsNew {
                    self.dismiss_whats_new(cx);
                } else if self.ui_state.active_modal != UiModalKind::None {
                    self.ui_state.active_modal = UiModalKind::None;
                    self.sync_modal_views(window, cx);
                    cx.notify();
                }
            }
            UiAction::SetSettingsSection(section) => {
                self.ui_state.settings_section = section;
                if let Some(view) = self.settings_modal.as_ref() {
                    view.update(cx, |view, child_cx| {
                        view.set_section(section, child_cx);
                    });
                } else {
                    cx.notify();
                }
            }
            UiAction::ToggleUpdateAdvanced => {
                self.ui_state.show_update_advanced = !self.ui_state.show_update_advanced;
                if let Some(view) = self.settings_modal.as_ref() {
                    view.update(cx, |view, child_cx| {
                        view.toggle_update_advanced(child_cx);
                    });
                } else {
                    cx.notify();
                }
            }
            UiAction::PickPhotoFolder => self.pick_photo_folder(cx),
            UiAction::DismissWhatsNew => self.dismiss_whats_new(cx),
            UiAction::ConfirmDelete => self.confirm_delete_ui(Some(window), cx),
            UiAction::ToggleDeleteDontAskAgain => self.toggle_delete_dont_ask_ui(cx),
            UiAction::SetFileNavView(mode) => {
                self.ui_state.file_nav_view = mode;
                if let Some(view) = self.file_navigator_modal.as_ref() {
                    view.update(cx, |view, child_cx| {
                        view.apply_host_view_mode(mode, child_cx);
                    });
                } else {
                    cx.notify();
                }
            }
            UiAction::SelectFileNavIndex(idx) => {
                let len = self.session.snapshot().document.files.len();
                if len > 0 {
                    let selected = idx.min(len - 1);
                    self.ui_state.file_nav_selected = selected;
                    if let Some(view) = self.file_navigator_modal.as_ref() {
                        view.update(cx, |view, child_cx| {
                            view.apply_host_selection(selected, child_cx);
                        });
                    }
                    self.refresh_thumbnail_strip(window, cx);
                }
            }
            UiAction::ConfirmFileNavJump => {
                let idx = self.ui_state.file_nav_selected;
                self.ui_state.active_modal = UiModalKind::None;
                self.sync_modal_views(window, cx);
                self.dispatch_command(Command::NavJump(idx), window, cx);
            }
            UiAction::CopyExifToClipboard => {
                let text = format_exif_clipboard_text_localized(
                    &self.session.snapshot(),
                    &self.translator,
                );
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    let msg = self.translator.t("exif-copied-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::CopyMetaInfoToClipboard => {
                let text = crate::dialogs::format_meta_information_clipboard_text(
                    &self.session.snapshot(),
                    &self.translator,
                );
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    let msg = self.translator.t("meta-copied-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::CopyImagePathToClipboard => {
                let snap = self.session.snapshot();
                if is_archive_read_only(&snap) {
                    let msg = self.translator.t("archive-read-only-toast");
                    self.show_ui_toast(msg, cx);
                } else if let Some(path) = snap.document.current_path {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
                    let msg = self.translator.t("ctx-path-copied-toast");
                    self.show_ui_toast(msg, cx);
                } else {
                    let msg = self.translator.t("clipboard-path-unavailable-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::CopyImageToClipboard => self.copy_current_image_to_clipboard(cx),
            UiAction::PasteFromClipboard => self.paste_from_clipboard(window, cx),
            UiAction::SaveVisibleImage => self.save_visible_image(window, cx),
            UiAction::ConfirmRename => self.confirm_rename(cx),
            UiAction::PickExternalEditor => self.pick_external_editor(cx),
            UiAction::RevealInExplorer => {
                let snap = self.session.snapshot();
                if is_archive_read_only(&snap) {
                    let msg = self.translator.t("archive-read-only-toast");
                    self.show_ui_toast(msg, cx);
                } else if let Some(path) = snap.document.current_path.map(Path::to_path_buf) {
                    self.host.reveal_in_file_manager(&path);
                }
            }
            UiAction::OpenExternalEditor => self.open_in_external_editor(cx),
            UiAction::ShowToast(msg) => {
                let _ = self.close_overflow_menus(cx);
                self.show_ui_toast(msg, cx);
            }
            UiAction::MinimizeWindow => window.minimize_window(),
            UiAction::ToggleWindowMaximize => {
                self.host.toggle_maximize(window);
            }
            UiAction::StartWindowDrag => window.start_window_move(),
            UiAction::ToggleHdrPreview => {
                self.ui_state.hdr_preview_checked = !self.ui_state.hdr_preview_checked;
                let _ = self.close_overflow_menus(cx);
                cx.notify();
            }
            UiAction::OpenReleaseUrl(url) => {
                if url.starts_with("https://") {
                    self.open_external_target_in_os(&url);
                }
            }
            UiAction::OpenMap { lat, lon } => {
                let _ = self.close_overflow_menus(cx);
                if let Some(url) = open_map_url(lat, lon) {
                    self.open_external_target_in_os(&url);
                } else {
                    let msg = self.translator.t("gps-unavailable-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::OpenDirectory(path) => {
                self.host.open_directory(&path);
            }
            UiAction::SubmitArchivePassword => self.submit_archive_password(cx),
            UiAction::CancelArchivePassword => self.cancel_archive_password(cx),
            UiAction::CancelArchiveOperation => self.cancel_archive_operation(cx),
            UiAction::RetryArchiveOpen => self.retry_archive_open(cx),
            UiAction::NavigateArchiveParent => self.navigate_archive_parent(None, cx),
            UiAction::DismissArchiveError => self.dismiss_archive_error(cx),
            UiAction::OpenNestedArchive(entry_id) => self.open_nested_archive(entry_id, None, cx),
            UiAction::PickExternalArchiveTool => self.pick_external_archive_tool(window, cx),
            UiAction::ClearExternalArchiveTool => self.clear_external_archive_tool(window, cx),
            UiAction::RefreshExternalArchiveToolStatus => {
                self.refresh_external_archive_tool_status(window, cx);
            }
        }
    }

    fn open_external_target_in_os(&self, target: &str) {
        self.host.open_external_target(target);
    }

    pub(super) fn close_overflow_menus(&mut self, cx: &mut Context<Self>) -> bool {
        let closed_menu = std::mem::take(&mut self.ui_state.menu_overflow_open);
        let closed_hb = std::mem::take(&mut self.ui_state.hover_bar_overflow_open);
        if !closed_menu && !closed_hb {
            return false;
        }
        if closed_hb && !self.ui_state.bottom_zone_hovered {
            self.ui_state.hover_bar_hovered = false;
            if !self.session.snapshot().chrome.lock_hover_bar {
                self.ui_state.hover_bar_grace_active = true;
                self.ui_state.hover_generation = self.ui_state.hover_generation.wrapping_add(1);
                spawn_hover_bar_grace(self.ui_state.hover_generation, cx);
            }
        }
        cx.notify();
        true
    }

    pub(super) fn sync_overflow_menus_for_viewport(&mut self, view_w: f32) {
        let snap = self.session.snapshot();
        if self.ui_state.menu_overflow_open
            && (snap.chrome.hide_chrome
                || snap.chrome.mini_title
                || hidden_menu_items(view_w).is_empty())
        {
            self.ui_state.menu_overflow_open = false;
        }
        if self.ui_state.hover_bar_overflow_open
            && (snap.chrome.hide_chrome
                || (matches!(snap.state, LoadState::Empty) && !snap.document.has_list)
                || hidden_hover_bar_items(visible_hover_bar_items(view_w)).is_empty())
        {
            self.ui_state.hover_bar_overflow_open = false;
            if !self.ui_state.bottom_zone_hovered {
                self.ui_state.hover_bar_hovered = false;
            }
        }
    }

    pub(super) fn pick_photo_folder(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.translator.t("settings-photo-folders-add").into()),
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |view, window, cx| {
                view.dispatch_command(Command::AddPhotoFolder(path.clone()), window, cx);
            });
        })
        .detach();
    }

    pub(super) fn dismiss_whats_new(&mut self, cx: &mut Context<Self>) {
        self.ui_state.whats_new_banner_visible = false;
        if self.ui_state.active_modal == UiModalKind::WhatsNew {
            self.ui_state.active_modal = UiModalKind::None;
        }
        let _ = self.session.dispatch(Command::DismissWhatsNew);
        let _ = persist_last_seen_version(&mut self.session, self.version, self.host.as_ref());
        cx.notify();
    }

    pub(super) fn show_ui_toast(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.ui_state.toast_message = Some(msg.into());
        self.ui_state.toast_generation = self.ui_state.toast_generation.wrapping_add(1);
        let toast_gen = self.ui_state.toast_generation;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor()
                .timer(Duration::from_millis(2200))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.ui_state.toast_generation == toast_gen {
                    view.ui_state.toast_message = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Arm or refresh the transient OSD auto-dismiss deadline after an explicit OSD trigger.
    pub(super) fn refresh_osd_dismiss(&mut self, cx: &mut Context<Self>) {
        let generation = arm_osd_dismiss(&mut self.osd_generation, &mut self.osd_dismiss_armed);
        self.spawn_osd_dismiss_task(generation, cx);
    }

    /// Reconcile the OSD timer with the live hint: cancel stale clears and arm untracked hints.
    pub(super) fn sync_osd_dismiss(&mut self, cx: &mut Context<Self>) {
        let hint_present = self.session.snapshot().osd_hint.is_some();
        match observe_osd_hint(
            &mut self.osd_generation,
            &mut self.osd_dismiss_armed,
            hint_present,
        ) {
            OsdDismissTransition::Idle => {}
            OsdDismissTransition::Arm(generation) => {
                self.spawn_osd_dismiss_task(generation, cx);
            }
            OsdDismissTransition::Cancel => {
                self.osd_dismiss_task = None;
            }
        }
    }

    fn spawn_osd_dismiss_task(&mut self, generation: u64, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(OSD_AUTO_DISMISS_DELAY).await;
            let _ = this.update(cx, |view, cx| {
                view.handle_osd_dismiss_deadline(generation, cx);
            });
        });
        self.osd_dismiss_task = Some(task);
    }

    fn handle_osd_dismiss_deadline(&mut self, generation: u64, cx: &mut Context<Self>) {
        let is_current = take_osd_dismiss_deadline(
            &mut self.osd_generation,
            &mut self.osd_dismiss_armed,
            generation,
        );
        if !is_current {
            return;
        }
        self.session.clear_osd_hint();
        self.osd_dismiss_task = None;
        cx.notify();
    }
}

/// Record `last_seen_version` on the session and persist the disk-safe config when it changes.
/// Returns `true` when the version changed and a persist was issued.
pub fn persist_last_seen_version(
    session: &mut ViewerSession,
    version: &str,
    host: &dyn HostPlatform,
) -> bool {
    let mut next_cfg = session.config().clone();
    if next_cfg.last_seen_version.as_deref() == Some(version) {
        return false;
    }
    next_cfg.last_seen_version = Some(version.to_owned());
    session.apply_config(next_cfg);
    persist_config_for_session(session, host);
    true
}

#[allow(dead_code)]
pub(crate) fn format_exif_clipboard_text(snap: &ViewSnapshot<'_>) -> String {
    format_exif_clipboard_text_localized(snap, &Translator::default())
}

pub(crate) fn format_exif_clipboard_text_localized(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
) -> String {
    let mut lines = Vec::new();
    let append_meta = |lines: &mut Vec<String>, label: Option<&str>, meta: &ImageMetadata| {
        if let Some(lbl) = label {
            lines.push(format!("[{lbl}]"));
        }
        lines.push(tr.t_args(
            "exif-copy-file",
            &[("name", FluentValue::from(meta.file_name.as_str()))],
        ));
        lines.push(tr.t_args(
            "exif-copy-size-bytes",
            &[("bytes", FluentValue::from(meta.file_size_bytes.to_string()))],
        ));
        if let (Some(w), Some(h)) = (meta.width, meta.height) {
            lines.push(tr.t_args(
                "exif-copy-dimensions",
                &[
                    ("width", FluentValue::from(w.to_string())),
                    ("height", FluentValue::from(h.to_string())),
                ],
            ));
        }
        if let Some(make) = &meta.camera_make {
            lines.push(tr.t_args(
                "exif-copy-make",
                &[("make", FluentValue::from(make.as_str()))],
            ));
        }
        if let Some(model) = &meta.camera_model {
            lines.push(tr.t_args(
                "exif-copy-model",
                &[("model", FluentValue::from(model.as_str()))],
            ));
        }
        if let Some(taken) = &meta.taken_at {
            lines.push(tr.t_args(
                "exif-copy-taken",
                &[("taken", FluentValue::from(taken.as_str()))],
            ));
        }
        if let Some(exp) = &meta.exposure_time {
            lines.push(tr.t_args(
                "exif-copy-exposure",
                &[("exposure", FluentValue::from(exp.as_str()))],
            ));
        }
        if let Some(f) = &meta.f_number {
            lines.push(tr.t_args(
                "exif-copy-aperture",
                &[("aperture", FluentValue::from(f.as_str()))],
            ));
        }
        if let Some(iso) = meta.iso {
            lines.push(tr.t_args(
                "exif-copy-iso",
                &[("iso", FluentValue::from(iso.to_string()))],
            ));
        }
        if let Some(fl) = &meta.focal_length {
            lines.push(tr.t_args(
                "exif-copy-focal",
                &[("focal", FluentValue::from(fl.as_str()))],
            ));
        }
    };
    let primary_lbl = tr.t("exif-copy-primary");
    let secondary_lbl = tr.t("exif-copy-secondary");
    if let Some(meta) = snap.document.metadata {
        append_meta(
            &mut lines,
            snap.document
                .secondary_metadata
                .map(|_| primary_lbl.as_str()),
            meta,
        );
    } else if let Some(name) = snap.document.file_name.as_deref() {
        lines.push(tr.t_args("exif-copy-file", &[("name", FluentValue::from(name))]));
    }
    if let Some(sec) = snap.document.secondary_metadata {
        append_meta(&mut lines, Some(secondary_lbl.as_str()), sec);
    }
    lines.join("\n")
}

/// Build an OpenStreetMap URL for valid finite `(lat, lon)` coordinates.
///
/// Returns `None` when either coordinate is non-finite or outside the valid WGS84 range
/// (`lat` in `-90..=90`, `lon` in `-180..=180`). Coordinates are rendered to six decimals.
pub fn open_map_url(lat: f64, lon: f64) -> Option<String> {
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some(format!(
        "https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=15/{lat:.6}/{lon:.6}"
    ))
}
