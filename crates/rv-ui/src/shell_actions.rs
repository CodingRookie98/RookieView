// SPDX-License-Identifier: GPL-3.0-only
//! UI action dispatch, clipboard/OS helpers, sibling-folder navigation, and file copy helpers
//! extracted from `shell.rs` to keep every file well under the 1000-line limit.

use std::path::{Path, PathBuf};
use std::time::Duration;

use fluent_bundle::FluentValue;
use gpui::{AsyncApp, ClipboardItem, Context, WeakEntity, Window};
use rv_core::{Command, ImageMetadata, ViewSnapshot};

use super::ViewerShell;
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
