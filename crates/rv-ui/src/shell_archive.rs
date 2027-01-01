// SPDX-License-Identifier: GPL-3.0-only
//! Wave 3B archive runtime: async listing, member decode, password submit/cancel, nested
//! navigation, and external extractor selection.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{AsyncApp, Context, KeyDownEvent, PathPromptOptions, WeakEntity, Window};
use rv_core::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveListing, DocumentList,
    DocumentRef, ImageError, LoadId, PasswordScope,
};

use super::{ViewerShell, format_image_error_for_log};
use crate::archive_flow::{
    ArchiveKeyOutcome, ArchivePasswordDialog, ArchiveStackFrame, ArchiveUiError, PasswordKey,
    PendingArchiveOpen, SolidScanProgress,
};
use crate::ui_actions::UiModalKind;

fn archive_kind_for_error(err: &ImageError) -> ArchiveErrorKind {
    match err {
        ImageError::Archive(kind, _) => *kind,
        ImageError::Cancelled => ArchiveErrorKind::Corrupt,
        ImageError::Unsupported(_) => ArchiveErrorKind::UnsupportedCompression,
        ImageError::Decode(_) => ArchiveErrorKind::Corrupt,
        ImageError::TooLarge(_) => ArchiveErrorKind::BombOrQuotaExceeded,
        ImageError::Io(_) => ArchiveErrorKind::Corrupt,
    }
}

fn password_error_kind(kind: ArchiveErrorKind) -> bool {
    matches!(
        kind,
        ArchiveErrorKind::PasswordRequired
            | ArchiveErrorKind::WrongPassword
            | ArchiveErrorKind::EncryptedHeader
    )
}

struct ArchiveOpenDetails {
    listing: ArchiveListing,
    documents: DocumentList,
    nested_archives: Vec<ArchiveEntryRef>,
}

enum ArchiveLoadOutcome {
    Ok(ArchiveOpenDetails),
    Err(ImageError),
}

fn archive_open_details(
    port: &Arc<dyn super::ArchiveServicePort>,
    path: &Path,
    format: ArchiveFormat,
    nested_chain: &[ArchiveEntryId],
    passwords: &[rv_core::ArchivePassword],
    cancel: &AtomicBool,
) -> ArchiveLoadOutcome {
    let listing = match port.list_archive(path, format, nested_chain, passwords, cancel) {
        Ok(listing) => listing,
        Err(err) => return ArchiveLoadOutcome::Err(err),
    };
    let mut documents = Vec::new();
    let mut nested_archives = Vec::new();
    for entry in &listing.entries {
        if entry.archive_format.is_some() {
            nested_archives.push(entry.clone());
        } else if entry.format.is_some() {
            documents.push(DocumentRef::ArchiveMember {
                archive_path: listing.archive_path.clone(),
                nested_chain: listing.nested_chain.clone(),
                entry_id: entry.id,
                raw_name: entry.raw_name.clone(),
                display_name: entry.display_name.clone(),
                logical_parent: entry.logical_parent.clone(),
                archive_format: listing.format,
                size_hint: entry.size,
                modified_unix_secs: entry.modified_unix_secs,
                is_encrypted: entry.is_encrypted,
            });
        }
    }
    ArchiveLoadOutcome::Ok(ArchiveOpenDetails {
        listing,
        documents: DocumentList::from_documents(documents, None),
        nested_archives,
    })
}

impl ViewerShell {
    pub(super) fn is_sort_command(cmd: &rv_core::Command) -> bool {
        matches!(
            cmd,
            rv_core::Command::SetSortOrder(_)
                | rv_core::Command::SetNaturalSortMode(_)
                | rv_core::Command::SetArchiveGroupMode(_)
        )
    }

    fn cancel_archive_in_flight(&mut self) {
        self.ui_state.archive.open_seq = self.ui_state.archive.open_seq.wrapping_add(1);
        if let Some(token) = self.ui_state.archive.active_cancel.take() {
            token.store(true, Ordering::SeqCst);
        }
        if let Some(token) = self.ui_state.archive.primary_decode_cancel.take() {
            token.store(true, Ordering::SeqCst);
        }
        if let Some(token) = self.ui_state.archive.secondary_decode_cancel.take() {
            token.store(true, Ordering::SeqCst);
        }
    }

    fn active_target_chain(&self) -> Vec<ArchiveEntryId> {
        self.ui_state.archive.pending_open.as_ref().map_or_else(
            || self.ui_state.archive.nested_chain.clone(),
            |p| p.nested_chain.clone(),
        )
    }

    fn close_archive_password_modal(&mut self) {
        if let Some(dialog) = self.ui_state.archive.password_modal.as_mut() {
            dialog.cancel();
        }
        self.ui_state.archive.password_modal = None;
        if self.ui_state.active_modal == UiModalKind::ArchivePassword {
            self.ui_state.active_modal = UiModalKind::None;
        }
    }

    fn show_archive_password_dialog(
        &mut self,
        path: PathBuf,
        format: ArchiveFormat,
        kind: ArchiveErrorKind,
    ) {
        let nested_chain = self.active_target_chain();
        let scope = PasswordScope {
            layer_depth: nested_chain.len().min(u8::MAX as usize) as u8,
            header_only: kind == ArchiveErrorKind::EncryptedHeader,
            entry_id: nested_chain.last().copied(),
        };
        self.ui_state.archive.password_modal =
            Some(ArchivePasswordDialog::new(path, format, scope, None));
        self.ui_state.active_modal = UiModalKind::ArchivePassword;
        self.ui_state.active_top_panel = None;
    }

    fn fail_archive_open_guided(&mut self, kind: ArchiveErrorKind) {
        self.ui_state.archive.solid_progress = None;
        self.ui_state.archive.last_error = Some(ArchiveUiError::new(kind));
        self.ui_state.archive.password_modal = None;
        if self.ui_state.active_modal == UiModalKind::ArchivePassword {
            self.ui_state.active_modal = UiModalKind::None;
        }
    }

    pub(super) fn open_archive_path(
        &mut self,
        path: PathBuf,
        format: ArchiveFormat,
        nested_chain: Vec<ArchiveEntryId>,
        _window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let reset_session = nested_chain.is_empty();
        self.open_archive_path_inner(path, format, nested_chain, reset_session, cx);
    }

    fn open_archive_path_inner(
        &mut self,
        path: PathBuf,
        format: ArchiveFormat,
        nested_chain: Vec<ArchiveEntryId>,
        reset_session: bool,
        cx: &mut Context<Self>,
    ) {
        self.cancel_archive_in_flight();
        self.close_archive_password_modal();
        if reset_session {
            // Opening a fresh top-level archive must not inherit passwords or nested stack.
            self.ui_state.archive.clear_session_secrets();
        }
        self.ui_state.archive.last_error = None;
        self.ui_state.archive.solid_progress = None;
        self.ui_state.archive.pending_open = Some(PendingArchiveOpen {
            archive_path: path.clone(),
            format,
            nested_chain,
        });
        self.spawn_archive_open_task(path, format, cx);
    }

    fn spawn_archive_open_task(
        &mut self,
        path: PathBuf,
        format: ArchiveFormat,
        cx: &mut Context<Self>,
    ) {
        let Some(port) = self.media.archive.clone() else {
            self.fail_archive_open_guided(ArchiveErrorKind::ExternalToolMissing);
            cx.notify();
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.ui_state.archive.active_cancel = Some(Arc::clone(&cancel));
        let seq = self.ui_state.archive.open_seq;
        let passwords = self.ui_state.archive.passwords.clone();
        let nested_chain = self.active_target_chain();
        if format == ArchiveFormat::SevenZ {
            self.ui_state.archive.solid_progress = Some(SolidScanProgress {
                done: 0,
                total: None,
            });
        }
        let path_for_bg = path.clone();
        let chain_for_bg = nested_chain.clone();
        let cancel_check = Arc::clone(&cancel);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    archive_open_details(
                        &port,
                        &path_for_bg,
                        format,
                        &chain_for_bg,
                        &passwords,
                        &cancel,
                    )
                })
                .await;
            if cancel_check.load(Ordering::SeqCst) {
                return;
            }
            let _ = this.update(cx, |view, cx| {
                view.finish_archive_open(seq, path, format, nested_chain, result, cx)
            });
        })
        .detach();
    }

    fn finish_archive_open(
        &mut self,
        seq: u64,
        path: PathBuf,
        format: ArchiveFormat,
        nested_chain: Vec<ArchiveEntryId>,
        result: ArchiveLoadOutcome,
        cx: &mut Context<Self>,
    ) {
        if self.ui_state.archive.open_seq != seq {
            return;
        }
        self.ui_state.archive.active_cancel = None;
        self.ui_state.archive.solid_progress = None;
        match result {
            ArchiveLoadOutcome::Ok(details) => {
                if details.documents.is_empty() && details.nested_archives.is_empty() {
                    self.ui_state.archive.pending_parent_frame = None;
                    self.ui_state.archive.pending_pop_parent = false;
                    self.fail_archive_open_guided(ArchiveErrorKind::Corrupt);
                    cx.notify();
                    return;
                }
                if self.ui_state.archive.pending_pop_parent {
                    self.ui_state.archive.pending_pop_parent = false;
                    let _ = self.ui_state.archive.open_stack.pop();
                }
                if let Some(frame) = self.ui_state.archive.pending_parent_frame.take() {
                    self.ui_state.archive.open_stack.push(frame);
                }
                self.ui_state.archive.nested_archives = details.nested_archives;
                self.ui_state.archive.archive_path = Some(path);
                self.ui_state.archive.format = Some(format);
                self.ui_state.archive.nested_chain = nested_chain;
                self.ui_state.archive.last_error = None;
                self.ui_state.archive.password_modal = None;
                if self.ui_state.active_modal == UiModalKind::ArchivePassword {
                    self.ui_state.active_modal = UiModalKind::None;
                }
                if details.listing.is_solid && !details.documents.is_empty() {
                    self.ui_state.archive.solid_progress = Some(SolidScanProgress {
                        done: 0,
                        total: None,
                    });
                }
                let effects = self.session.with_open_list_sorted(details.documents);
                self.apply_effects_opt(effects, None, cx);
                self.refresh_paired_candidates(cx);
                cx.notify();
            }
            ArchiveLoadOutcome::Err(err) => {
                let kind = archive_kind_for_error(&err);
                if password_error_kind(kind) {
                    self.show_archive_password_dialog(path, format, kind);
                } else {
                    self.ui_state.archive.pending_parent_frame = None;
                    self.ui_state.archive.pending_pop_parent = false;
                    self.ui_state.archive.last_error = Some(ArchiveUiError::new(kind));
                    self.cancel_archive_in_flight();
                }
                log::warn!(
                    "archive open failed kind={:?} detail={}",
                    kind,
                    format_image_error_for_log(&err, self.debug_log)
                );
                cx.notify();
            }
        }
    }

    pub(super) fn handle_decode_member(
        &mut self,
        id: LoadId,
        doc: rv_core::DocumentRef,
        cx: &mut Context<Self>,
    ) {
        let slot = super::decode_slot_for_id(&self.session, id);
        let Some(port) = self.media.archive.clone() else {
            let err = ImageError::Archive(
                ArchiveErrorKind::ExternalToolMissing,
                "archive service unavailable".to_owned(),
            );
            self.finish_decode(slot, id, Path::new(doc.display_name()), Err(err), 0.0, cx);
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let slot_cancel = match slot {
            super::DecodeTargetSlot::Primary => &mut self.ui_state.archive.primary_decode_cancel,
            super::DecodeTargetSlot::Secondary => {
                &mut self.ui_state.archive.secondary_decode_cancel
            }
        };
        if let Some(old) = slot_cancel.replace(Arc::clone(&cancel)) {
            old.store(true, Ordering::SeqCst);
        }
        let passwords = self.ui_state.archive.passwords.clone();
        let display = doc.display_name().to_owned();
        let cancel_check = Arc::clone(&cancel);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (decoded, elapsed_ms) = cx
                .background_executor()
                .spawn(async move {
                    let started = Instant::now();
                    let decoded = port.decode_member(&doc, &passwords, &cancel).map(Arc::new);
                    (decoded, started.elapsed().as_secs_f64() * 1000.0)
                })
                .await;
            if cancel_check.load(Ordering::SeqCst) {
                return;
            }
            let _ = this.update(cx, |view, cx| {
                let slot_cancel = match slot {
                    super::DecodeTargetSlot::Primary => {
                        &mut view.ui_state.archive.primary_decode_cancel
                    }
                    super::DecodeTargetSlot::Secondary => {
                        &mut view.ui_state.archive.secondary_decode_cancel
                    }
                };
                if slot_cancel
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, &cancel_check))
                {
                    *slot_cancel = None;
                }
                view.finish_decode(
                    slot,
                    id,
                    Path::new(display.as_str()),
                    decoded,
                    elapsed_ms,
                    cx,
                );
                view.ui_state.archive.solid_progress = None;
                view.reconcile_archive_decode_failure(id);
                cx.notify();
            });
        })
        .detach();
    }

    fn reconcile_archive_decode_failure(&mut self, id: LoadId) {
        let kind = match &self.session.snapshot().state {
            rv_core::LoadState::Failed {
                id: failed_id,
                error,
            } if *failed_id == id => archive_kind_for_error(error),
            _ => return,
        };
        if password_error_kind(kind) {
            if let Some(pending) = self.ui_state.archive.pending_open.clone() {
                self.show_archive_password_dialog(pending.archive_path, pending.format, kind);
            }
        } else {
            self.ui_state.archive.last_error = Some(ArchiveUiError::new(kind));
        }
    }

    /// Submit the currently typed archive password.
    pub(super) fn submit_archive_password(&mut self, cx: &mut Context<Self>) {
        let nested_chain = self.active_target_chain();
        let Some(dialog) = self.ui_state.archive.password_modal.as_mut() else {
            return;
        };
        let Some(password) = dialog.begin_submit() else {
            cx.notify();
            return;
        };
        let layer = dialog.scope.layer_depth;
        let path = dialog.archive_path.clone();
        let format = dialog.format;
        let Some(port) = self.media.archive.clone() else {
            dialog.on_failed(ArchiveErrorKind::ExternalToolMissing);
            self.ui_state.archive.last_error =
                Some(ArchiveUiError::new(ArchiveErrorKind::ExternalToolMissing));
            cx.notify();
            return;
        };
        self.ui_state.archive.passwords.truncate(layer as usize);
        self.ui_state.archive.passwords.push(password);
        let passwords = self.ui_state.archive.passwords.clone();
        self.ui_state.archive.open_seq = self.ui_state.archive.open_seq.wrapping_add(1);
        let seq = self.ui_state.archive.open_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        if let Some(old) = self
            .ui_state
            .archive
            .active_cancel
            .replace(Arc::clone(&cancel))
        {
            old.store(true, Ordering::SeqCst);
        }
        let path_for_bg = path.clone();
        let chain_for_bg = nested_chain.clone();
        let cancel_check = Arc::clone(&cancel);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    archive_open_details(
                        &port,
                        &path_for_bg,
                        format,
                        &chain_for_bg,
                        &passwords,
                        &cancel,
                    )
                })
                .await;
            if cancel_check.load(Ordering::SeqCst) {
                return;
            }
            let _ = this.update(cx, |view, cx| {
                if view.ui_state.archive.open_seq != seq {
                    return;
                }
                match result {
                    ArchiveLoadOutcome::Ok(details) => {
                        if let Some(dialog) = view.ui_state.archive.password_modal.as_mut() {
                            dialog.on_accepted();
                        }
                        view.finish_archive_open(
                            seq,
                            path,
                            format,
                            nested_chain,
                            ArchiveLoadOutcome::Ok(details),
                            cx,
                        );
                    }
                    ArchiveLoadOutcome::Err(err) => {
                        view.ui_state.archive.active_cancel = None;
                        view.ui_state.archive.solid_progress = None;
                        let kind = archive_kind_for_error(&err);
                        if password_error_kind(kind) {
                            if let Some(dialog) = view.ui_state.archive.password_modal.as_mut() {
                                dialog.on_rejected(kind, Instant::now());
                            }
                        } else {
                            view.ui_state.archive.pending_parent_frame = None;
                            view.ui_state.archive.pending_pop_parent = false;
                            view.fail_archive_open_guided(kind);
                            view.cancel_archive_in_flight();
                        }
                        view.ui_state.archive.passwords.truncate(layer as usize);
                        log::warn!(
                            "archive password attempt failed kind={:?} detail={}",
                            kind,
                            format_image_error_for_log(&err, view.debug_log)
                        );
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn cancel_archive_password(&mut self, cx: &mut Context<Self>) {
        self.close_archive_password_modal();
        self.cancel_archive_in_flight();
        self.ui_state.archive.pending_parent_frame = None;
        self.ui_state.archive.pending_pop_parent = false;
        self.ui_state.archive.solid_progress = None;
        cx.notify();
    }

    /// Keyboard routing while the archive password modal is open (blocks global shortcuts).
    pub(crate) fn handle_archive_password_key_down(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        if self.ui_state.active_modal != UiModalKind::ArchivePassword {
            return;
        }
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control;
        let alt = event.keystroke.modifiers.alt;
        let shift = event.keystroke.modifiers.shift;
        let clipboard_text = if ctrl && !alt && !shift && key.eq_ignore_ascii_case("v") {
            cx.read_from_clipboard().and_then(|item| item.text())
        } else {
            None
        };
        let Some(dialog) = self.ui_state.archive.password_modal.as_mut() else {
            self.ui_state.active_modal = UiModalKind::None;
            cx.notify();
            return;
        };
        let password_key = PasswordKey {
            key,
            ctrl,
            alt,
            shift,
            key_char: event.keystroke.key_char.as_deref(),
            clipboard_text: clipboard_text.as_deref(),
        };
        match dialog.on_key(password_key) {
            ArchiveKeyOutcome::Cancel => self.cancel_archive_password(cx),
            ArchiveKeyOutcome::Submit => self.submit_archive_password(cx),
            _ => cx.notify(),
        }
    }

    /// Open a nested archive entry id belonging to the current outer archive listing.
    pub(super) fn open_nested_archive(
        &mut self,
        entry_id: ArchiveEntryId,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self
            .ui_state
            .archive
            .nested_archives
            .iter()
            .find(|e| e.id == entry_id)
            .cloned()
        else {
            return;
        };
        let (Some(_inner_format), Some(path), Some(root_format)) = (
            entry.archive_format,
            self.ui_state.archive.archive_path.clone(),
            self.ui_state.archive.format,
        ) else {
            return;
        };
        let mut chain = self.ui_state.archive.nested_chain.clone();
        self.ui_state.archive.pending_pop_parent = false;
        self.ui_state.archive.pending_parent_frame = Some(ArchiveStackFrame {
            archive_path: path.clone(),
            format: root_format,
            nested_chain: chain.clone(),
            nested_archives: self.ui_state.archive.nested_archives.clone(),
        });
        chain.push(entry.id);
        let _ = window;
        // `list_archive` opens the outer host file first and detects each inner layer's format
        // from its magic bytes, so `format` must remain the outer host archive's format.
        self.open_archive_path_inner(path, root_format, chain, false, cx);
    }

    /// Navigate back to the immediate parent archive container (if nested).
    pub(super) fn navigate_archive_parent(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.ui_state.archive.nested_chain.is_empty() {
            return;
        }
        let Some(parent) = self.ui_state.archive.open_stack.last().cloned() else {
            return;
        };
        self.ui_state.archive.pending_parent_frame = None;
        self.ui_state.archive.pending_pop_parent = true;
        self.ui_state
            .archive
            .passwords
            .truncate(parent.nested_chain.len().saturating_add(1));
        let _ = window;
        self.open_archive_path_inner(
            parent.archive_path,
            parent.format,
            parent.nested_chain,
            false,
            cx,
        );
    }

    pub(super) fn cancel_archive_operation(&mut self, cx: &mut Context<Self>) {
        self.cancel_archive_in_flight();
        self.ui_state.archive.solid_progress = None;
        cx.notify();
    }

    pub(super) fn retry_archive_open(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.ui_state.archive.pending_open.clone() else {
            return;
        };
        self.cancel_archive_in_flight();
        self.ui_state.archive.last_error = None;
        self.close_archive_password_modal();
        self.spawn_archive_open_task(pending.archive_path, pending.format, cx);
    }

    pub(super) fn dismiss_archive_error(&mut self, cx: &mut Context<Self>) {
        self.ui_state.archive.last_error = None;
        cx.notify();
    }

    /// Prompt for an external RAR/CBR extractor executable and persist only valid executables.
    pub(super) fn pick_external_archive_tool(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                self.translator
                    .t("archive-settings-extractor-choose")
                    .into(),
            ),
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |view, window, cx| {
                view.apply_external_archive_tool_path(Some(path), window, cx)
            });
        })
        .detach();
    }

    pub(super) fn clear_external_archive_tool(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_external_archive_tool_path(None, window, cx);
    }

    fn apply_external_archive_tool_path(
        &mut self,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if path.as_ref().is_some_and(|candidate| !candidate.is_file()) {
            let msg = self
                .translator
                .t("error-kind-archive-external-tool-missing");
            self.show_ui_toast(msg, cx);
            return;
        }
        let Some(port) = self.media.archive.clone() else {
            self.refresh_external_archive_tool_status(window, cx);
            return;
        };
        let prev_path = self.session.config().external_archive_tool_path.clone();
        port.update_external_tool_path(path.clone());
        if path.is_none() {
            // Clearing the explicit override must always succeed even without an auto-detected tool.
            self.ui_state.archive.external_tool_status = port.probe_external_tool().ok();
            self.persist_external_archive_path(None, cx);
            cx.notify();
            return;
        }
        match port.probe_external_tool() {
            Ok(status) => {
                self.ui_state.archive.external_tool_status = Some(status);
                self.persist_external_archive_path(path, cx);
            }
            Err(err) => {
                // Restore the previously accepted runtime path so the port never stays
                // pointed at a rejected executable.
                port.update_external_tool_path(prev_path);
                self.ui_state.archive.external_tool_status = port.probe_external_tool().ok();
                let msg_key = match archive_kind_for_error(&err) {
                    ArchiveErrorKind::ExternalToolTooOld => {
                        "error-kind-archive-external-tool-too-old"
                    }
                    _ => "error-kind-archive-external-tool-missing",
                };
                let msg = self.translator.t(msg_key);
                self.show_ui_toast(msg, cx);
            }
        }
        cx.notify();
    }

    fn persist_external_archive_path(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        let mut config = self.session.config().clone();
        if config.external_archive_tool_path == path {
            return;
        }
        config.external_archive_tool_path = path;
        self.session.apply_config(config);
        super::persist_config_for_session(&self.session, self.host.as_ref());
        cx.notify();
    }

    pub(super) fn refresh_external_archive_tool_status(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(port) = self.media.archive.clone() else {
            self.ui_state.archive.external_tool_status = None;
            cx.notify();
            return;
        };
        self.ui_state.archive.external_tool_status = port.probe_external_tool().ok();
        cx.notify();
    }
}
