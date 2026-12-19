// SPDX-License-Identifier: GPL-3.0-only
//! UI action dispatch, clipboard/OS helpers, sibling-folder navigation, and file copy helpers
//! extracted from `shell.rs` to keep every file well under the 1000-line limit.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fluent_bundle::FluentValue;
use gpui::{AsyncApp, ClipboardItem, Context, MouseDownEvent, MouseMoveEvent, WeakEntity, Window};
use rv_core::{Command, DocumentList, ImageMetadata, ViewSnapshot};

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
                if modal == UiModalKind::FileNavigator {
                    self.ui_state.file_nav_selected =
                        self.session.snapshot().current_index.unwrap_or(0);
                }
                self.ui_state.active_modal = modal;
                self.ui_state.active_top_panel = None;
                cx.notify();
            }
            UiAction::CloseModal => {
                if self.ui_state.active_modal != UiModalKind::None {
                    self.ui_state.active_modal = UiModalKind::None;
                    cx.notify();
                }
            }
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
        let prev_index = self.session.snapshot().current_index.unwrap_or(0);
        match move_file_without_overwrite(src, dest_dir) {
            Ok(_) => {
                let source_dir = src
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
                self.refresh_after_move(&source_dir, prev_index, src, window, cx);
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

    fn refresh_after_move(
        &mut self,
        source_dir: &Path,
        prev_index: usize,
        moved_src: &Path,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        match DocumentList::from_dir(source_dir) {
            Ok(list) if !list.is_empty() => {
                let next_index = prev_index.min(list.len() - 1);
                if let Some(next_path) = list.files().get(next_index).cloned() {
                    self.open_selected_path(next_path, window, cx);
                }
            }
            Ok(_) => {
                self.open_selected_path(source_dir.to_path_buf(), window, cx);
            }
            Err(err) => {
                log::warn!("failed to reload source folder after move: {err}");
                let remaining: Vec<PathBuf> = self
                    .session
                    .snapshot()
                    .files
                    .iter()
                    .filter(|path| path.as_path() != moved_src)
                    .cloned()
                    .collect();
                if remaining.is_empty() {
                    return;
                }
                let next_index = prev_index.min(remaining.len() - 1);
                if let Some(next_path) = remaining.get(next_index).cloned() {
                    self.open_selected_path(next_path, window, cx);
                }
            }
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

/// Move `src` into `dest_dir` without overwriting an existing destination entry.
///
/// Creates `dest_dir` when missing. Tries `std::fs::rename` first and falls back to
/// `std::fs::copy` + `std::fs::remove_file` for cross-volume moves. When the copy fallback
/// cannot finish removing the source, the copied destination is cleaned up so the source
/// remains authoritative.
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
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(MoveFileError::TargetExists(target));
    }
    match std::fs::rename(src, &target) {
        Ok(()) => Ok(target),
        Err(_rename_err) => {
            if std::fs::symlink_metadata(&target).is_ok() {
                return Err(MoveFileError::TargetExists(target));
            }
            if let Err(source) = std::fs::copy(src, &target) {
                let _ = std::fs::remove_file(&target);
                return Err(MoveFileError::Io {
                    path: target,
                    source,
                });
            }
            if let Err(source) = std::fs::remove_file(src) {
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
