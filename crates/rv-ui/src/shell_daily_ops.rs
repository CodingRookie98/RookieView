// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 daily operations: clipboard copy/paste, visible-view save, rename, external editor.

use super::*;
use crate::capture;
use crate::clipboard_flow::{ClipboardPayload, classify_clipboard_item};
use crate::dialogs::companions_with_fallback;
use crate::rename_flow::{RenameDialog, RenameKeyOutcome, apply_rename_key};
use std::path::Path;
use std::sync::atomic::Ordering;

use fluent_bundle::FluentValue;
use gpui::{AsyncApp, KeyDownEvent, PathPromptOptions, WeakEntity};
use rv_core::FormatKind;

impl ViewerShell {
    pub(super) fn copy_current_image_to_clipboard(&mut self, cx: &mut Context<Self>) {
        let copy_gen = self
            .clipboard_copy_gen
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        let active_copy_gen = Arc::clone(&self.clipboard_copy_gen);
        let plan = match self.prepare_primary_capture() {
            Ok(plan) => plan,
            Err(error) => {
                let msg = self.translator.t_args(
                    "error-copy-image-failed",
                    &[("error", FluentValue::from(error))],
                );
                self.show_ui_toast(msg, cx);
                return;
            }
        };
        let host = Arc::clone(&plan.host);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let gpu_frame_result = if plan.has_gpu_provider {
                let probe_image = Arc::clone(&plan.primary_image);
                let has_transparency = cx
                    .background_executor()
                    .spawn(async move { capture::decoded_has_transparency(&probe_image) })
                    .await;
                if has_transparency {
                    Ok(None)
                } else {
                    // presenter is !Send inside ViewerShell, so GPU readback stays on the UI
                    // thread; abort before readback if a newer Ctrl+C superseded this task.
                    let Ok(Some(gpu_result)) = this.update(cx, |view, _cx| {
                        if view.clipboard_copy_gen.load(Ordering::Acquire) != copy_gen {
                            return None;
                        }
                        Some(view.capture_primary_gpu_surface(&plan))
                    }) else {
                        return;
                    };
                    gpu_result
                }
            } else {
                Ok(None)
            };
            if active_copy_gen.load(Ordering::Acquire) != copy_gen {
                return;
            }
            let gpu_frame = match gpu_frame_result {
                Ok(frame) => frame,
                Err(error) => {
                    let _ = this.update(cx, |view, cx| {
                        if view.clipboard_copy_gen.load(Ordering::Acquire) != copy_gen {
                            return;
                        }
                        let msg = view.translator.t_args(
                            "error-copy-image-failed",
                            &[("error", FluentValue::from(error))],
                        );
                        view.show_ui_toast(msg, cx);
                    });
                    return;
                }
            };
            let result: Result<bool, String> = cx
                .background_executor()
                .spawn(async move {
                    if active_copy_gen.load(Ordering::Acquire) != copy_gen {
                        return Ok(false);
                    }
                    let captured = match gpu_frame {
                        Some(frame) => {
                            capture::bgra_frame_to_rgba8(frame).map_err(|err| err.to_string())?
                        }
                        None => plan.render_cpu()?,
                    };
                    if active_copy_gen.load(Ordering::Acquire) != copy_gen {
                        return Ok(false);
                    }
                    host.copy_image_to_clipboard(captured.width, captured.height, &captured.rgba8)?;
                    Ok(true)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.clipboard_copy_gen.load(Ordering::Acquire) != copy_gen {
                    return;
                }
                let msg = match result {
                    Ok(true) => view.translator.t("clipboard-image-copied-toast"),
                    Ok(false) => return,
                    Err(error) => view.translator.t_args(
                        "error-copy-image-failed",
                        &[("error", FluentValue::from(error))],
                    ),
                };
                view.show_ui_toast(msg, cx);
            });
        })
        .detach();
    }

    pub(super) fn paste_from_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            let msg = self.translator.t("clipboard-empty-toast");
            self.show_ui_toast(msg, cx);
            return;
        };
        match classify_clipboard_item(&item) {
            ClipboardPayload::Image { format, bytes } => {
                self.paste_clipboard_image(format, bytes, cx);
            }
            ClipboardPayload::Paths(paths) => {
                let existing: Vec<PathBuf> =
                    paths.into_iter().filter(|path| path.exists()).collect();
                if existing.is_empty() {
                    let msg = self.translator.t("clipboard-unsupported-toast");
                    self.show_ui_toast(msg, cx);
                    return;
                }
                if existing.len() == 1 {
                    self.open_selected_path(existing[0].clone(), Some(window), cx);
                } else {
                    self.dispatch_command(Command::OpenPaths(existing), window, cx);
                }
            }
            ClipboardPayload::Unsupported => {
                let msg = self.translator.t("clipboard-unsupported-toast");
                self.show_ui_toast(msg, cx);
            }
        }
    }

    fn paste_clipboard_image(
        &mut self,
        format: FormatKind,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let decoder = Arc::clone(&self.media.decoder);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let decoded = cx
                .background_executor()
                .spawn(async move { decoder.decode_bytes(&bytes, Some(format)) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| match decoded {
                Ok(image) => {
                    let label = view.translator.t("clipboard-pasted-image-label");
                    view.dispatch_command(
                        Command::OpenMemoryImage {
                            image: Arc::new(image),
                            label,
                        },
                        window,
                        cx,
                    );
                    let msg = view.translator.t("clipboard-image-pasted-toast");
                    view.show_ui_toast(msg, cx);
                }
                Err(error) => {
                    let msg = view.translator.t_args(
                        "error-clipboard-decode-failed",
                        &[("error", FluentValue::from(error.to_string()))],
                    );
                    view.show_ui_toast(msg, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn save_visible_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (directory, suggested) = {
            let snap = self.session.snapshot();
            (
                capture::visible_prompt_directory(&snap),
                capture::suggest_visible_save_name(&snap),
            )
        };
        let source = match self.prepare_visible_capture(window) {
            Ok(source) => source,
            Err(error) => {
                let msg = self.translator.t_args(
                    "error-save-visible-failed",
                    &[("error", FluentValue::from(error))],
                );
                self.show_ui_toast(msg, cx);
                return;
            }
        };
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        let host = Arc::clone(&self.host);
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match receiver.await {
                Ok(Ok(Some(path))) => {
                    let host_for_save = Arc::clone(&host);
                    let target = path.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            let captured = source.into_rgba8()?;
                            host_for_save.save_image_rgba8(
                                &target,
                                captured.width,
                                captured.height,
                                &captured.rgba8,
                            )
                        })
                        .await;
                    let _ = this.update(cx, |view, cx| {
                        let msg = match result {
                            Ok(()) => {
                                let name = path
                                    .file_name()
                                    .map(|name| name.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string());
                                view.translator.t_args(
                                    "visible-image-saved-toast",
                                    &[("name", FluentValue::from(name))],
                                )
                            }
                            Err(error) => view.translator.t_args(
                                "error-save-visible-failed",
                                &[("error", FluentValue::from(error))],
                            ),
                        };
                        view.show_ui_toast(msg, cx);
                    });
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => {
                    let _ = this.update(cx, |view, cx| {
                        let msg = view.translator.t_args(
                            "error-save-visible-failed",
                            &[("error", FluentValue::from(error.to_string()))],
                        );
                        view.show_ui_toast(msg, cx);
                    });
                }
                Err(_) => {}
            },
        )
        .detach();
    }

    pub(super) fn open_in_external_editor(&mut self, cx: &mut Context<Self>) {
        if crate::archive_flow::is_archive_read_only(&self.session.snapshot()) {
            let msg = self.translator.t("archive-read-only-toast");
            self.show_ui_toast(msg, cx);
            return;
        }
        let Some(path) = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf)
        else {
            let msg = self.translator.t("external-editor-clipboard-image-toast");
            self.show_ui_toast(msg, cx);
            return;
        };
        let Some(editor) = self.session.config().external_editor_path.clone() else {
            let msg = self.translator.t("external-editor-unconfigured-toast");
            self.show_ui_toast(msg, cx);
            return;
        };
        if let Err(error) = self.host.launch_external_editor(&editor, &path) {
            let msg = self.translator.t_args(
                "error-external-editor-failed",
                &[("error", FluentValue::from(error))],
            );
            self.show_ui_toast(msg, cx);
        }
    }

    pub(super) fn pick_external_editor(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.translator.t("settings-external-editor-choose").into()),
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |view, window, cx| {
                view.dispatch_command(
                    Command::SetExternalEditorPath(Some(path.clone())),
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    pub(super) fn open_rename_modal(&mut self, cx: &mut Context<Self>) {
        if crate::archive_flow::is_archive_read_only(&self.session.snapshot()) {
            let msg = self.translator.t("archive-read-only-toast");
            self.show_ui_toast(msg, cx);
            return;
        }
        let Some(path) = self
            .session
            .snapshot()
            .document
            .current_path
            .map(Path::to_path_buf)
        else {
            let msg = self.translator.t("rename-unavailable-toast");
            self.show_ui_toast(msg, cx);
            return;
        };
        let grouped = self.session.config().group_paired_files;
        let companions = companions_with_fallback(&self.ui_state.paired_index, &path, grouped);
        let Some(dialog) = RenameDialog::new(path, companions) else {
            let msg = self.translator.t("rename-unavailable-toast");
            self.show_ui_toast(msg, cx);
            return;
        };
        self.ui_state.rename_dialog = Some(dialog);
        self.ui_state.active_modal = UiModalKind::Rename;
        self.ui_state.active_top_panel = None;
        cx.notify();
    }

    pub(crate) fn handle_rename_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.ui_state.active_modal != UiModalKind::Rename {
            return;
        }
        let key = event.keystroke.key.as_str();
        let (ctrl, alt, shift) = (
            event.keystroke.modifiers.control,
            event.keystroke.modifiers.alt,
            event.keystroke.modifiers.shift,
        );
        let clipboard_text = if ctrl && !alt && !shift && key.eq_ignore_ascii_case("v") {
            cx.read_from_clipboard().and_then(|item| item.text())
        } else {
            None
        };
        let Some(dialog) = self.ui_state.rename_dialog.as_mut() else {
            self.ui_state.active_modal = UiModalKind::None;
            cx.notify();
            return;
        };
        let outcome = apply_rename_key(
            dialog,
            key,
            ctrl,
            alt,
            shift,
            event.keystroke.key_char.as_deref(),
            clipboard_text.as_deref(),
        );
        match outcome {
            RenameKeyOutcome::Cancel => self.cancel_rename(cx),
            RenameKeyOutcome::Submit => self.confirm_rename(cx),
            RenameKeyOutcome::Edited => cx.notify(),
            RenameKeyOutcome::Consumed => {}
        }
    }

    pub(super) fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.ui_state.rename_dialog = None;
        if self.ui_state.active_modal == UiModalKind::Rename {
            self.ui_state.active_modal = UiModalKind::None;
        }
        cx.notify();
    }

    pub(super) fn confirm_rename(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.ui_state.rename_dialog.as_ref() else {
            return;
        };
        if !dialog.is_valid() {
            cx.notify();
            return;
        }
        if dialog.is_unchanged() {
            self.cancel_rename(cx);
            return;
        }
        let old_path = dialog.original_path.clone();
        let new_name = dialog.new_name();
        let companions = dialog.companions.clone();
        self.ui_state.rename_dialog = None;
        self.ui_state.active_modal = UiModalKind::None;
        cx.notify();
        let host = Arc::clone(&self.host);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let old_for_bg = old_path.clone();
            let new_for_bg = new_name.clone();
            let result = cx
                .background_executor()
                .spawn(async move { host.rename_file(&old_for_bg, &new_for_bg) })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.finish_rename(old_path, new_name, companions, result, window, cx);
            });
        })
        .detach();
    }

    fn finish_rename(
        &mut self,
        old_path: PathBuf,
        new_name: String,
        companions: Vec<PathBuf>,
        result: Result<PathBuf, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(new_path) => {
                let effects = self.session.apply_rename_result(&old_path, &new_path);
                self.apply_effects_opt(effects, Some(window), cx);
                self.invalidate_paired_index(cx);
                self.sync_title_if_changed(window);
                let msg = if companions.is_empty() {
                    self.translator.t_args(
                        "rename-succeeded-toast",
                        &[("name", FluentValue::from(new_name))],
                    )
                } else {
                    let names = companions
                        .iter()
                        .filter_map(|path| path.file_name())
                        .map(|name| name.to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.translator.t_args(
                        "rename-succeeded-companions-skipped-toast",
                        &[
                            ("name", FluentValue::from(new_name)),
                            ("names", FluentValue::from(names)),
                        ],
                    )
                };
                self.show_ui_toast(msg, cx);
            }
            Err(error) => {
                let msg = self.translator.t_args(
                    "error-rename-failed",
                    &[("error", FluentValue::from(error))],
                );
                self.show_ui_toast(msg, cx);
            }
        }
    }
}
