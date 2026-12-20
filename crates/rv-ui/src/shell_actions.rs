// SPDX-License-Identifier: GPL-3.0-only
//! UI action dispatch, clipboard/OS helpers, sibling-folder navigation, and file copy helpers
//! extracted from `shell.rs` to keep every file well under the 1000-line limit.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fluent_bundle::FluentValue;
use gpui::{
    AsyncApp, ClipboardItem, Context, MouseDownEvent, MouseMoveEvent, PathPromptOptions,
    WeakEntity, Window,
};
use rv_core::{Command, ImageMetadata, ViewSnapshot};

use super::ViewerShell;
use crate::chrome::{
    SCRUBBER_SIDE_MARGIN, scrubber_hit_test, scrubber_index_from_x, scrubber_jump_needed,
};
use crate::i18n::Translator;
use crate::ui_actions::{UiAction, UiModalKind};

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
                if self.ui_state.active_modal == UiModalKind::DeleteConfirm {
                    let _ = crate::delete_flow::cancel_delete_dialog(&mut self.ui_state);
                }
                if modal == UiModalKind::FileNavigator {
                    self.ui_state.file_nav_selected =
                        self.session.snapshot().current_index.unwrap_or(0);
                }
                if modal == UiModalKind::WhatsNew
                    && self.ui_state.whats_new_notes.is_none()
                    && let Some(notes) = crate::dialogs::embedded_release_notes()
                    && notes.version == self.version
                {
                    self.ui_state.whats_new_notes = Some(notes);
                }
                self.ui_state.active_modal = modal;
                self.ui_state.active_top_panel = None;
                cx.notify();
            }
            UiAction::CloseModal => {
                if self.ui_state.active_modal == UiModalKind::DeleteConfirm {
                    self.cancel_delete_ui(cx);
                } else if self.ui_state.active_modal == UiModalKind::WhatsNew {
                    self.dismiss_whats_new(cx);
                } else if self.ui_state.active_modal != UiModalKind::None {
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
                let len = self.session.snapshot().files.len();
                if len > 0 {
                    self.ui_state.file_nav_selected = idx.min(len - 1);
                    cx.notify();
                }
            }
            UiAction::ConfirmFileNavJump => {
                let idx = self.ui_state.file_nav_selected;
                self.ui_state.active_modal = UiModalKind::None;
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
            UiAction::CopyImagePathToClipboard => {
                if let Some(path) = self.session.snapshot().current_path {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.display().to_string()));
                    let msg = self.translator.t("ctx-path-copied-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::RevealInExplorer => {
                if let Some(path) = self.session.snapshot().current_path.map(Path::to_path_buf) {
                    reveal_in_file_manager(&path);
                }
            }
            UiAction::OpenExternalEditor => {
                if let Some(path) = self.session.snapshot().current_path.map(Path::to_path_buf) {
                    open_external_target(&path.as_os_str().to_string_lossy());
                }
            }
            UiAction::ShowToast(msg) => self.show_ui_toast(msg, cx),
            UiAction::MinimizeWindow => window.minimize_window(),
            UiAction::ToggleWindowMaximize => {
                if let Some(cb) = &self.toggle_maximize {
                    cb(window);
                } else {
                    window.zoom_window();
                }
            }
            UiAction::StartWindowDrag => window.start_window_move(),
            UiAction::ToggleHdrPreview => {
                self.ui_state.hdr_preview_checked = !self.ui_state.hdr_preview_checked;
                cx.notify();
            }
            UiAction::OpenReleaseUrl(url) => {
                if url.starts_with("https://") {
                    open_external_target(&url);
                }
            }
            UiAction::OpenMap { lat, lon } => {
                if let Some(url) = open_map_url(lat, lon) {
                    open_external_target(&url);
                } else {
                    let msg = self.translator.t("gps-unavailable-toast");
                    self.show_ui_toast(msg, cx);
                }
            }
            UiAction::OpenDirectory(path) => open_directory_in_os(&path),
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
        let version = self.version;
        let mut next_cfg = self.session.config().clone();
        if next_cfg.last_seen_version.as_deref() != Some(version) {
            next_cfg.last_seen_version = Some(version.to_owned());
            self.session.apply_config(next_cfg);
            if let Some(persist) = &self.persist_config {
                persist(self.session.config());
            }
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
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.session.snapshot().current_path.map(Path::to_path_buf) else {
            return;
        };
        let Some(target_dir) = find_sibling_image_folder(&current, next) else {
            let msg = if next {
                self.translator.t("osd-no-next-folder")
            } else {
                self.translator.t("osd-no-prev-folder")
            };
            self.show_ui_toast(msg, cx);
            return;
        };
        self.open_selected_path(target_dir, window, cx);
    }

    pub(super) fn copy_file_to_dest_dir(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        cx: &mut Context<Self>,
    ) {
        let Some(file_name) = src.file_name() else {
            return;
        };
        if let Err(err) = std::fs::create_dir_all(dest_dir) {
            let msg = self.translator.t_args(
                "error-copy-failed",
                &[("error", FluentValue::from(err.to_string()))],
            );
            self.show_ui_toast(msg, cx);
            return;
        }
        let target = dest_dir.join(file_name);
        match std::fs::copy(src, &target) {
            Ok(_) => {
                let folder_name = dest_dir
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| dest_dir.display().to_string());
                let msg = self.translator.t_args(
                    "osd-copied-to-folder",
                    &[("name", FluentValue::from(folder_name))],
                );
                self.show_ui_toast(msg, cx);
            }
            Err(err) => {
                let msg = self.translator.t_args(
                    "error-copy-failed",
                    &[("error", FluentValue::from(err.to_string()))],
                );
                self.show_ui_toast(msg, cx);
            }
        }
    }

    pub(super) fn move_file_to_dest_dir(
        &mut self,
        src: &Path,
        dest_dir: &Path,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let (prev_index, ordered_files) = {
            let snap = self.session.snapshot();
            (snap.current_index.unwrap_or(0), snap.files.to_vec())
        };
        match move_file_without_overwrite(src, dest_dir) {
            Ok(_) => {
                let source_dir = src
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
                self.refresh_after_move(&source_dir, &ordered_files, prev_index, src, window, cx);
                let folder_name = dest_dir
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| dest_dir.display().to_string());
                let msg = self.translator.t_args(
                    "osd-moved-to-folder",
                    &[("name", FluentValue::from(folder_name))],
                );
                self.show_ui_toast(msg, cx);
            }
            Err(MoveFileError::TargetExists(_)) => {
                let msg = self.translator.t("error-move-exists");
                self.show_ui_toast(msg, cx);
            }
            Err(err) => {
                let msg = self.translator.t_args(
                    "error-move-failed",
                    &[("error", FluentValue::from(err.to_string()))],
                );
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
                snap.files.len(),
                snap.current_index,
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
        let len = self.session.snapshot().files.len();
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
        let len = self.session.snapshot().files.len();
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
    if let Some(meta) = snap.metadata {
        append_meta(
            &mut lines,
            snap.secondary_metadata.map(|_| primary_lbl.as_str()),
            meta,
        );
    } else if let Some(name) = snap.file_name.as_deref() {
        lines.push(tr.t_args("exif-copy-file", &[("name", FluentValue::from(name))]));
    }
    if let Some(sec) = snap.secondary_metadata {
        append_meta(&mut lines, Some(secondary_lbl.as_str()), sec);
    }
    lines.join("\n")
}

/// Open a local directory in the OS file manager (`explorer.exe` / `xdg-open`).
pub fn open_directory_in_os(dir: &Path) {
    open_external_target(&dir.as_os_str().to_string_lossy());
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

/// Error returned by [`move_file_without_overwrite`].
#[derive(Debug)]
pub enum MoveFileError {
    /// The destination directory already contains an entry with the same file name.
    TargetExists(PathBuf),
    /// An I/O operation failed while creating, moving, copying, or cleaning up files.
    Io {
        /// Path involved in the failed operation.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
}

impl fmt::Display for MoveFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetExists(path) => {
                write!(f, "destination file already exists: {}", path.display())
            }
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for MoveFileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TargetExists(_) => None,
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// Pick the post-move selection from the pre-move ordered list.
///
/// `files` and `current_index` come from the session snapshot before the move, so the order
/// already reflects the active sort order (for example `NameDesc` or `TakenDesc`). The moved
/// path is removed and the slot at `current_index` (clamped to the remaining length) selects
/// the adjacent image. Returns `None` when no image remains.
pub(crate) fn neighbor_after_move(
    files: &[PathBuf],
    current_index: usize,
    moved: &Path,
) -> Option<PathBuf> {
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

/// Move `src` into `dest_dir` without ever overwriting an existing destination entry.
///
/// Creates `dest_dir` when missing. Tries an atomic `std::fs::hard_link` into the destination
/// directory first, which fails with `AlreadyExists` instead of replacing an existing file.
/// Filesystems that reject hard links (cross-volume, FAT, etc.) fall back to
/// [`copy_file_exclusive`], which atomically creates the destination with `create_new`.
/// If removing the source fails after either path succeeds, the newly created destination is
/// rolled back so the source remains authoritative.
pub fn move_file_without_overwrite(src: &Path, dest_dir: &Path) -> Result<PathBuf, MoveFileError> {
    let file_name = src.file_name().ok_or_else(|| MoveFileError::Io {
        path: src.to_path_buf(),
        source: std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source path has no file name",
        ),
    })?;
    std::fs::create_dir_all(dest_dir).map_err(|source| MoveFileError::Io {
        path: dest_dir.to_path_buf(),
        source,
    })?;
    let target = dest_dir.join(file_name);

    match std::fs::hard_link(src, &target) {
        Ok(()) => {
            if let Err(source) = std::fs::remove_file(src) {
                let _ = std::fs::remove_file(&target);
                return Err(MoveFileError::Io {
                    path: src.to_path_buf(),
                    source,
                });
            }
            Ok(target)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(MoveFileError::TargetExists(target))
        }
        Err(_) => {
            copy_file_exclusive(src, &target)?;
            if let Err(source) = remove_readonly_tolerant(src) {
                let _ = std::fs::remove_file(&target);
                return Err(MoveFileError::Io {
                    path: src.to_path_buf(),
                    source,
                });
            }
            Ok(target)
        }
    }
}

/// Copy `src` to a brand-new `target` using an atomic `create_new` open.
///
/// Returns [`MoveFileError::TargetExists`] when `target` already exists, leaving both files
/// untouched. Any I/O failure after `target` is created removes it before returning
/// [`MoveFileError::Io`]; `src` is never modified.
pub(crate) fn copy_file_exclusive(src: &Path, target: &Path) -> Result<(), MoveFileError> {
    let mut source = std::fs::File::open(src).map_err(|source| MoveFileError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    let mut dest = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|source| {
            if source.kind() == std::io::ErrorKind::AlreadyExists {
                MoveFileError::TargetExists(target.to_path_buf())
            } else {
                MoveFileError::Io {
                    path: target.to_path_buf(),
                    source,
                }
            }
        })?;
    let result = std::io::copy(&mut source, &mut dest)
        .and_then(|_| dest.flush())
        .and_then(|_| dest.sync_all());
    if let Err(source) = result {
        // Close the destination handle first so Windows can unlink the partial file.
        drop(dest);
        let _ = std::fs::remove_file(target);
        return Err(MoveFileError::Io {
            path: target.to_path_buf(),
            source,
        });
    }
    if let Ok(metadata) = source.metadata()
        && let Err(source) = std::fs::set_permissions(target, metadata.permissions())
    {
        drop(dest);
        let _ = std::fs::remove_file(target);
        return Err(MoveFileError::Io {
            path: target.to_path_buf(),
            source,
        });
    }
    Ok(())
}

/// Removes `path` after a copy; clears a read-only attribute if Windows denies deletion.
fn remove_readonly_tolerant(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
            let metadata = std::fs::metadata(path)?;
            if metadata.permissions().readonly() {
                make_writable(path)?;
                return std::fs::remove_file(path);
            }
            Err(err)
        }
        other => other,
    }
}

#[cfg_attr(
    windows,
    expect(
        clippy::permissions_set_readonly_false,
        reason = "Windows read-only attribute removal is needed before deleting a moved read-only source"
    )
)]
fn make_writable(path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::metadata(path)?;
    let mut permissions = metadata.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = permissions.mode();
        permissions.set_mode(mode | 0o200);
    }
    #[cfg(windows)]
    {
        permissions.set_readonly(false);
    }
    std::fs::set_permissions(path, permissions)
}

#[cfg(test)]
mod copy_permission_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "rv-copy-exclusive-{label}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn copy_file_exclusive_preserves_read_only_attribute_and_contents() {
        let dir = temp_dir("readonly");
        let src = dir.join("src.bin");
        let target = dir.join("dest.bin");
        std::fs::write(&src, b"payload").expect("write src");
        let mut permissions = std::fs::metadata(&src).expect("meta").permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&src, permissions).expect("set readonly");

        copy_file_exclusive(&src, &target).expect("copy");
        assert_eq!(std::fs::read(&target).expect("read target"), b"payload");
        assert!(
            std::fs::metadata(&target)
                .expect("target meta")
                .permissions()
                .readonly(),
            "copied file must retain the source read-only attribute"
        );

        let _ = make_writable(&target);
        let _ = make_writable(&src);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_file_exclusive_keeps_writable_source_writable() {
        let dir = temp_dir("writable");
        let src = dir.join("src.bin");
        let target = dir.join("dest.bin");
        std::fs::write(&src, b"payload").expect("write src");
        let _ = make_writable(&src);

        copy_file_exclusive(&src, &target).expect("copy");
        assert!(
            !std::fs::metadata(&target)
                .expect("target meta")
                .permissions()
                .readonly(),
            "copied file must stay writable when the source is writable"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn find_sibling_image_folder(current_file: &Path, next: bool) -> Option<PathBuf> {
    let cur_dir = current_file.parent()?;
    let grandparent = cur_dir.parent()?;
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(grandparent)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    dirs.sort_by(|a, b| {
        let an = a
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bn = b
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        rv_core::natural_cmp(&an, &bn).then_with(|| a.cmp(b))
    });
    let cur_pos = dirs.iter().position(|d| d == cur_dir)?;
    let step: isize = if next { 1 } else { -1 };
    let mut idx = cur_pos as isize + step;
    while idx >= 0 && (idx as usize) < dirs.len() {
        let candidate = &dirs[idx as usize];
        if rv_core::collect_images(candidate)
            .map(|v| !v.is_empty())
            .unwrap_or(false)
        {
            return Some(candidate.clone());
        }
        idx += step;
    }
    None
}

fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let arg = format!("/select,{}", path.display());
        let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

fn open_external_target(target: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

        const SW_SHOWNORMAL: i32 = 1;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show_cmd: i32,
            ) -> *mut c_void;
        }

        let op: Vec<u16> = std::ffi::OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file: Vec<u16> = std::ffi::OsStr::new(target)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `op` and `file` are NUL-terminated UTF-16 strings alive across the call;
        // `ShellExecuteW` invokes the Shell association directly with zero `cmd.exe` parsing.
        unsafe {
            let _ = ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "rookieview-shell-actions-{label}-{}-{id}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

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
    fn copy_file_exclusive_creates_new_target_and_preserves_source() {
        let dir = TempDir::new("copy-ok");
        let src = dir.path().join("src.png");
        let target = dir.path().join("target.png");
        fs::write(&src, b"payload").expect("write src");
        copy_file_exclusive(&src, &target).expect("exclusive copy should succeed");
        assert_eq!(fs::read(&src).expect("read src"), b"payload");
        assert_eq!(fs::read(&target).expect("read target"), b"payload");
    }

    #[test]
    fn copy_file_exclusive_refuses_existing_target_without_overwrite() {
        let dir = TempDir::new("copy-exists");
        let src = dir.path().join("src.png");
        let target = dir.path().join("target.png");
        fs::write(&src, b"source-payload").expect("write src");
        fs::write(&target, b"existing-payload").expect("write target");
        let err = copy_file_exclusive(&src, &target).expect_err("existing target must be refused");
        assert!(
            matches!(err, MoveFileError::TargetExists(ref path) if path == &target),
            "unexpected error: {err:?}"
        );
        assert_eq!(fs::read(&src).expect("read src"), b"source-payload");
        assert_eq!(fs::read(&target).expect("read target"), b"existing-payload");
    }

    #[test]
    fn copy_file_exclusive_missing_source_does_not_create_target() {
        let dir = TempDir::new("copy-missing");
        let src = dir.path().join("missing.png");
        let target = dir.path().join("target.png");
        let err = copy_file_exclusive(&src, &target).expect_err("missing source must fail");
        assert!(
            matches!(err, MoveFileError::Io { .. }),
            "unexpected error: {err:?}"
        );
        assert!(!target.exists(), "failed copy must not leave a target file");
    }
}
