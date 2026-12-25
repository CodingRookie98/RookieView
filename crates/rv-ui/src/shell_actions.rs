// SPDX-License-Identifier: GPL-3.0-only
//! UI action dispatch, clipboard helpers, sibling-folder navigation, and asynchronous file
//! copy/move orchestration extracted from `shell.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fluent_bundle::FluentValue;
use gpui::{
    AsyncApp, ClipboardItem, Context, MouseDownEvent, MouseMoveEvent, PathPromptOptions,
    WeakEntity, Window,
};
use rv_core::{Command, ImageMetadata, ViewSnapshot};

use super::{MoveFileFailure, ViewerShell};
use crate::chrome::{
    SCRUBBER_SIDE_MARGIN, scrubber_hit_test, scrubber_index_from_x, scrubber_jump_needed,
};
use crate::dialogs::group_labels::companions_with_fallback;
use crate::i18n::Translator;
use crate::ui_actions::{UiAction, UiModalKind};

fn companion_file_names(companions: &[PathBuf]) -> String {
    companions
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Pick the post-move selection from the pre-move ordered list.
///
/// `files` and `current_index` come from the session snapshot before the move, so the order
/// already reflects the active sort order (for example `NameDesc` or `TakenDesc`). The moved
/// path is removed and the slot at `current_index` (clamped to the remaining length) selects
/// the adjacent image. Returns `None` when no image remains.
fn neighbor_after_move(files: &[PathBuf], current_index: usize, moved: &Path) -> Option<PathBuf> {
    let remaining: Vec<PathBuf> = files
        .iter()
        .filter(|path| path.as_path() != moved)
        .cloned()
        .collect();
    if remaining.is_empty() {
        return None;
    }
    let next_index = current_index.min(remaining.len() - 1);
    remaining.get(next_index).cloned()
}

/// Accept a background file-operation completion only while its generation is still current
/// and the user has not navigated away from the directory or image the request started on.
fn accept_file_op_completion(
    generation: u64,
    current_generation: u64,
    origin_dir: Option<&Path>,
    current_dir: Option<&Path>,
    origin_path: Option<&Path>,
    current_path: Option<&Path>,
) -> bool {
    generation == current_generation && origin_dir == current_dir && origin_path == current_path
}

fn current_directory(path: Option<&Path>) -> Option<&Path> {
    path.and_then(Path::parent)
}

struct MoveRequest {
    src: PathBuf,
    dest_dir: PathBuf,
    prev_index: usize,
    ordered_files: Vec<PathBuf>,
    companions: Vec<PathBuf>,
    generation: u64,
    origin_dir: Option<PathBuf>,
    origin_path: Option<PathBuf>,
}

impl ViewerShell {
    pub(super) fn execute_ui_action(
        &mut self,
        action: UiAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            UiAction::Dispatch(cmd) => self.dispatch_command(cmd, window, cx),
            UiAction::Rotate180 => self.dispatch_rotate_180(window, cx),
            UiAction::ToggleTopPanel(panel) => {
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
            UiAction::OpenModal(modal) => {
                if modal == UiModalKind::DeleteConfirm {
                    return;
                }
                if self.ui_state.active_modal == UiModalKind::FileNavigator
                    && modal != UiModalKind::FileNavigator
                {
                    self.clear_thumbnail_strip(window);
                }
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
                if modal == UiModalKind::FileNavigator {
                    self.refresh_thumbnail_strip(window, cx);
                } else if modal == UiModalKind::MetaInformation {
                    self.refresh_paired_candidates(cx);
                }
                cx.notify();
            }
            UiAction::CloseModal => {
                if self.ui_state.active_modal == UiModalKind::DeleteConfirm {
                    self.cancel_delete_ui(cx);
                } else if self.ui_state.active_modal == UiModalKind::WhatsNew {
                    self.dismiss_whats_new(cx);
                } else if self.ui_state.active_modal != UiModalKind::None {
                    if self.ui_state.active_modal == UiModalKind::FileNavigator {
                        self.clear_thumbnail_strip(window);
                    }
                    self.ui_state.active_modal = UiModalKind::None;
                    cx.notify();
                }
            }
            UiAction::SetSettingsSection(section) => {
                self.ui_state.settings_section = section;
                cx.notify();
            }
            UiAction::ToggleUpdateAdvanced => {
                self.ui_state.show_update_advanced = !self.ui_state.show_update_advanced;
                cx.notify();
            }
            UiAction::PickPhotoFolder => self.pick_photo_folder(cx),
            UiAction::DismissWhatsNew => self.dismiss_whats_new(cx),
            UiAction::ConfirmDelete => self.confirm_delete_ui(Some(window), cx),
            UiAction::ToggleDeleteDontAskAgain => self.toggle_delete_dont_ask_ui(cx),
            UiAction::SetFileNavView(mode) => {
                self.ui_state.file_nav_view = mode;
                cx.notify();
            }
            UiAction::SelectFileNavIndex(idx) => {
                let len = self.session.snapshot().document.files.len();
                if len > 0 {
                    self.ui_state.file_nav_selected = idx.min(len - 1);
                    self.refresh_thumbnail_strip(window, cx);
                }
            }
            UiAction::ConfirmFileNavJump => {
                let idx = self.ui_state.file_nav_selected;
                self.ui_state.active_modal = UiModalKind::None;
                self.clear_thumbnail_strip(window);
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
                if let Some(path) = self.session.snapshot().document.current_path {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
                    let msg = self.translator.t("ctx-path-copied-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::RevealInExplorer => {
                if let Some(path) = self
                    .session
                    .snapshot()
                    .document
                    .current_path
                    .map(Path::to_path_buf)
                {
                    self.host.reveal_in_file_manager(&path);
                }
            }
            UiAction::OpenExternalEditor => {
                if let Some(path) = self
                    .session
                    .snapshot()
                    .document
                    .current_path
                    .map(Path::to_path_buf)
                {
                    self.open_external_target_in_os(&path.as_os_str().to_string_lossy());
                }
            }
            UiAction::ShowToast(msg) => self.show_ui_toast(msg, cx),
            UiAction::MinimizeWindow => window.minimize_window(),
            UiAction::ToggleWindowMaximize => {
                self.host.toggle_maximize(window);
            }
            UiAction::StartWindowDrag => window.start_window_move(),
            UiAction::ToggleHdrPreview => {
                self.ui_state.hdr_preview_checked = !self.ui_state.hdr_preview_checked;
                cx.notify();
            }
            UiAction::OpenReleaseUrl(url) => {
                if url.starts_with("https://") {
                    self.open_external_target_in_os(&url);
                }
            }
            UiAction::OpenMap { lat, lon } => {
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
        }
    }

    fn open_external_target_in_os(&self, target: &str) {
        self.host.open_external_target(target);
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
        let version = self.version;
        let mut next_cfg = self.session.config().clone();
        if next_cfg.last_seen_version.as_deref() != Some(version) {
            next_cfg.last_seen_version = Some(version.to_owned());
            self.session.apply_config(next_cfg);
            self.host.persist_config(self.session.config());
        }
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

    pub(super) fn open_sibling_folder_in_session(
        &mut self,
        next: bool,
        _window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf)
        else {
            return;
        };
        let missing_message = if next {
            self.translator.t("osd-no-next-folder")
        } else {
            self.translator.t("osd-no-prev-folder")
        };
        let host = Arc::clone(&self.host);
        self.file_op_generation = self.file_op_generation.wrapping_add(1);
        let generation = self.file_op_generation;
        let origin_dir = current_directory(Some(&current)).map(Path::to_path_buf);
        let origin_path = Some(current.clone());
        let scan_path = current;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let target_dir = cx
                .background_executor()
                .spawn(async move { host.find_sibling_folder(&scan_path, next) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.finish_sibling_folder_scan(
                    generation,
                    origin_dir,
                    origin_path,
                    target_dir,
                    missing_message,
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "sibling scan completion forwards generation, origin dir/path, result, toast, window and context"
    )]
    fn finish_sibling_folder_scan(
        &mut self,
        generation: u64,
        origin_dir: Option<PathBuf>,
        origin_path: Option<PathBuf>,
        target_dir: Option<PathBuf>,
        missing_message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_path = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf);
        let current_dir = current_directory(current_path.as_deref()).map(Path::to_path_buf);
        if !accept_file_op_completion(
            generation,
            self.file_op_generation,
            origin_dir.as_deref(),
            current_dir.as_deref(),
            origin_path.as_deref(),
            current_path.as_deref(),
        ) {
            return;
        }
        match target_dir {
            Some(target_dir) => self.open_selected_path(target_dir, Some(window), cx),
            None => self.show_ui_toast(missing_message, cx),
        }
    }

    pub(super) fn copy_file_to_dest_dir(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        cx: &mut Context<Self>,
    ) {
        if src.file_name().is_none() {
            return;
        }
        let companions = companions_with_fallback(
            &self.ui_state.paired_index,
            src,
            self.session.snapshot().config.group_paired_files,
        );
        let folder_name = dest_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| dest_dir.display().to_string());
        let names = companion_file_names(&companions);
        let host = Arc::clone(&self.host);
        let src = src.to_path_buf();
        let dest_dir = dest_dir.to_path_buf();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move { host.copy_file(&src, &dest_dir) })
                .await;
            let _ = this.update(cx, |view, cx| match result {
                Ok(_) => {
                    if !companions.is_empty() {
                        view.session.clear_osd_hint();
                        let msg = view.translator.t_args(
                            "osd-copied-with-companions-skipped",
                            &[
                                ("name", FluentValue::from(folder_name)),
                                ("names", FluentValue::from(names)),
                            ],
                        );
                        view.show_ui_toast(msg, cx);
                    }
                }
                Err(err) => {
                    let msg = view.translator.t_args(
                        "error-copy-failed",
                        &[("error", FluentValue::from(err.to_string()))],
                    );
                    view.show_ui_toast(msg, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn move_file_to_dest_dir(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        _window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let (prev_index, ordered_files, grouped) = {
            let snap = self.session.snapshot();
            (
                snap.document.current_index.unwrap_or(0),
                snap.document.files.to_vec(),
                snap.config.group_paired_files,
            )
        };
        let companions = companions_with_fallback(&self.ui_state.paired_index, src, grouped);
        self.file_op_generation = self.file_op_generation.wrapping_add(1);
        let origin_path = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf);
        let origin_dir = current_directory(origin_path.as_deref()).map(Path::to_path_buf);
        let request = MoveRequest {
            src: src.to_path_buf(),
            dest_dir: dest_dir.to_path_buf(),
            prev_index,
            ordered_files,
            companions,
            generation: self.file_op_generation,
            origin_dir,
            origin_path,
        };
        let host = Arc::clone(&self.host);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let src_for_op = request.src.clone();
            let dest_for_op = request.dest_dir.clone();
            let result = cx
                .background_executor()
                .spawn(async move { host.move_file(&src_for_op, &dest_for_op) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.finish_move_to_dest_dir(request, result, window, cx);
            });
        })
        .detach();
    }

    fn finish_move_to_dest_dir(
        &mut self,
        request: MoveRequest,
        result: Result<PathBuf, MoveFileFailure>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_path = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf);
        let current_dir = current_directory(current_path.as_deref()).map(Path::to_path_buf);
        if !accept_file_op_completion(
            request.generation,
            self.file_op_generation,
            request.origin_dir.as_deref(),
            current_dir.as_deref(),
            request.origin_path.as_deref(),
            current_path.as_deref(),
        ) {
            return;
        }
        match result {
            Ok(_) => {
                let source_dir = request
                    .src
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
                self.refresh_after_move(
                    &source_dir,
                    &request.ordered_files,
                    request.prev_index,
                    &request.src,
                    Some(window),
                    cx,
                );
                self.invalidate_paired_index(cx);
                let folder_name = request
                    .dest_dir
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| request.dest_dir.display().to_string());
                let msg = if request.companions.is_empty() {
                    self.translator.t_args(
                        "osd-moved-to-folder",
                        &[("name", FluentValue::from(folder_name))],
                    )
                } else {
                    self.session.clear_osd_hint();
                    let names = companion_file_names(&request.companions);
                    self.translator.t_args(
                        "osd-moved-with-companions-skipped",
                        &[
                            ("name", FluentValue::from(folder_name)),
                            ("names", FluentValue::from(names)),
                        ],
                    )
                };
                self.show_ui_toast(msg, cx);
            }
            Err(MoveFileFailure::TargetExists(_)) => {
                let msg = self.translator.t("error-move-exists");
                self.show_ui_toast(msg, cx);
            }
            Err(MoveFileFailure::Failed(err)) => {
                let msg = self
                    .translator
                    .t_args("error-move-failed", &[("error", FluentValue::from(err))]);
                self.show_ui_toast(msg, cx);
            }
        }
    }

    pub(super) fn refresh_after_move(
        &mut self,
        source_dir: &Path,
        ordered_files: &[PathBuf],
        prev_index: usize,
        moved_src: &Path,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        match neighbor_after_move(ordered_files, prev_index, moved_src) {
            Some(next_path) => self.open_selected_path(next_path, window, cx),
            None => self.open_selected_path(source_dir.to_path_buf(), window, cx),
        }
    }

    pub(super) fn try_begin_scrubber_drag(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (view_w, view_h) = window_view_dims(window);
        let (len, current_index, bar_visible) = {
            let snap = self.session.snapshot();
            (
                snap.document.files.len(),
                snap.document.current_index,
                self.ui_state
                    .is_bottom_bar_visible(&snap, window.is_fullscreen()),
            )
        };
        let x = event.position.x.as_f32();
        let y = event.position.y.as_f32();
        if len <= 1 || !bar_visible || !scrubber_hit_test(x, y, view_w, view_h) {
            return false;
        }
        let track_width = (view_w - 2.0 * SCRUBBER_SIDE_MARGIN).max(0.0);
        let Some(target) = scrubber_index_from_x(x, SCRUBBER_SIDE_MARGIN, track_width, len) else {
            return true;
        };
        self.reset_drag();
        self.ui_state.scrubber_dragging = true;
        self.ui_state.scrubber_last_index = current_index;
        self.drive_scrubber_to(target, window, cx);
        cx.notify();
        true
    }

    pub(super) fn update_scrubber_drag(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.ui_state.scrubber_dragging {
            return false;
        }
        let len = self.session.snapshot().document.files.len();
        if len <= 1 {
            return self.finish_scrubber_drag(cx);
        }
        let (view_w, _) = window_view_dims(window);
        let track_width = (view_w - 2.0 * SCRUBBER_SIDE_MARGIN).max(0.0);
        let x = event.position.x.as_f32();
        if let Some(target) = scrubber_index_from_x(x, SCRUBBER_SIDE_MARGIN, track_width, len) {
            self.drive_scrubber_to(target, window, cx);
        }
        true
    }

    pub(super) fn finish_scrubber_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.ui_state.scrubber_dragging {
            return false;
        }
        self.ui_state.scrubber_dragging = false;
        self.ui_state.scrubber_last_index = None;
        self.reset_drag();
        cx.notify();
        true
    }

    fn drive_scrubber_to(&mut self, target: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = scrubber_jump_needed(self.ui_state.scrubber_last_index, target) else {
            return;
        };
        let len = self.session.snapshot().document.files.len();
        if target >= len {
            return;
        }
        self.ui_state.scrubber_last_index = Some(target);
        self.dispatch_command(Command::NavJump(target), window, cx);
    }
}

fn window_view_dims(window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    let width = viewport.width.as_f32();
    let height = viewport.height.as_f32();
    (
        if width.is_finite() && width > 0.0 {
            width
        } else {
            1200.0
        },
        if height.is_finite() && height > 0.0 {
            height
        } else {
            800.0
        },
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbor_after_move_uses_sorted_order_and_clamps_index() {
        let c = PathBuf::from("c.png");
        let b = PathBuf::from("b.png");
        let a = PathBuf::from("a.png");
        let name_desc = vec![c.clone(), b.clone(), a.clone()];
        assert_eq!(neighbor_after_move(&name_desc, 0, &c), Some(b.clone()));
        assert_eq!(neighbor_after_move(&name_desc, 2, &a), Some(b.clone()));
        assert_eq!(neighbor_after_move(&name_desc, 99, &b), Some(a));
        assert_eq!(neighbor_after_move(std::slice::from_ref(&c), 0, &c), None);
        assert_eq!(neighbor_after_move(&[], 0, &c), None);
    }

    #[test]
    fn neighbor_after_move_returns_successor_when_current_is_not_moved() {
        let files = vec![
            PathBuf::from("a.png"),
            PathBuf::from("b.png"),
            PathBuf::from("c.png"),
        ];
        assert_eq!(
            neighbor_after_move(&files, 1, Path::new("other.png")),
            Some(PathBuf::from("b.png"))
        );
    }

    #[test]
    fn neighbor_after_move_handles_dual_primary_and_last_image_empty_fallback() {
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        let c = PathBuf::from("c.png");
        let d = PathBuf::from("d.png");
        // Dual spread [a, b]: deleting primary a refills from b, without skipping it.
        let files = vec![a.clone(), b.clone(), c, d];
        assert_eq!(neighbor_after_move(&files, 0, &a), Some(b.clone()));
        // After the final remaining image is deleted there is no neighbor; the shell rescans
        // the folder and lands on the empty screen instead.
        assert_eq!(neighbor_after_move(std::slice::from_ref(&a), 0, &a), None);
        assert_eq!(neighbor_after_move(std::slice::from_ref(&b), 99, &b), None);
    }

    #[test]
    fn neighbor_after_move_uses_request_time_index_not_a_later_slideshow_index() {
        let a = PathBuf::from("a.png");
        let b = PathBuf::from("b.png");
        let c = PathBuf::from("c.png");
        let requested = vec![a.clone(), b.clone(), c.clone()];
        assert_eq!(neighbor_after_move(&requested, 0, &a), Some(b));
        // Re-reading the index after a slideshow advanced to b would skip b and select c.
        assert_eq!(neighbor_after_move(&requested, 1, &a), Some(c));
    }

    #[test]
    fn stale_file_op_generation_is_rejected() {
        let album = Path::new("/album");
        let image = Path::new("/album/a.png");
        assert!(!accept_file_op_completion(
            1,
            2,
            Some(album),
            Some(album),
            Some(image),
            Some(image)
        ));
        assert!(accept_file_op_completion(
            2,
            2,
            Some(album),
            Some(album),
            Some(image),
            Some(image)
        ));
    }

    #[test]
    fn file_op_completion_is_ignored_after_user_manually_switches_directory() {
        let origin = Path::new("/album");
        let other = Path::new("/album/b");
        let image = Path::new("/album/a.png");
        assert!(
            !accept_file_op_completion(3, 3, Some(origin), Some(other), Some(image), Some(image)),
            "a move/sibling result from the old directory must not yank the user back"
        );
        assert!(
            accept_file_op_completion(3, 3, Some(origin), Some(origin), Some(image), Some(image)),
            "the same directory and generation accepts the result"
        );
    }

    #[test]
    fn file_op_completion_is_ignored_after_same_directory_navigation() {
        let album = Path::new("/album");
        let origin = Path::new("/album/a.png");
        let current = Path::new("/album/c.png");
        assert!(
            !accept_file_op_completion(4, 4, Some(album), Some(album), Some(origin), Some(current)),
            "a same-directory navigation must not be overridden by a stale move completion"
        );
        assert!(
            accept_file_op_completion(4, 4, Some(album), Some(album), Some(origin), Some(origin)),
            "the still-current image accepts the completion"
        );
    }
}
