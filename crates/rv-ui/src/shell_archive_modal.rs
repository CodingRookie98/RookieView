// SPDX-License-Identifier: GPL-3.0-only
//! Guided archive open-failure modal state: password dialog creation, wrong-password backoff,
//! and the solid-scan/error handoff shared by async open and decode reconciliation.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use rv_core::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchivePassword, ImageError,
    PasswordScope,
};

use super::ViewerShell;
use crate::archive_flow::{
    ArchivePasswordDialog, ArchiveStackFrame, ArchiveUiError, is_password_error_kind,
};
use crate::ui_actions::UiModalKind;

/// Result of one background archive listing: typed documents plus separately classified
/// nested archives for Wave 3B drill-down.
pub(super) struct ArchiveOpenDetails {
    pub(super) listing: rv_core::ArchiveListing,
    pub(super) documents: rv_core::DocumentList,
    pub(super) nested_archives: Vec<ArchiveEntryRef>,
}

pub(super) enum ArchiveLoadOutcome {
    Ok(ArchiveOpenDetails),
    Err(ImageError),
}

pub(super) fn archive_kind_for_error(err: &ImageError) -> ArchiveErrorKind {
    match err {
        ImageError::Archive(kind, _) => *kind,
        ImageError::Cancelled => ArchiveErrorKind::Corrupt,
        ImageError::Unsupported(_) => ArchiveErrorKind::UnsupportedCompression,
        ImageError::Decode(_) => ArchiveErrorKind::Corrupt,
        ImageError::TooLarge(_) => ArchiveErrorKind::BombOrQuotaExceeded,
        ImageError::Io(_) => ArchiveErrorKind::Corrupt,
    }
}

impl ViewerShell {
    pub(super) fn active_target_chain(&self) -> Vec<ArchiveEntryId> {
        self.ui_state.archive.pending_open.as_ref().map_or_else(
            || self.ui_state.archive.nested_chain.clone(),
            |p| p.nested_chain.clone(),
        )
    }

    pub(super) fn close_archive_password_modal(&mut self) {
        if let Some(dialog) = self.ui_state.archive.password_modal.as_mut() {
            dialog.cancel();
        }
        self.ui_state.archive.password_modal = None;
        if self.ui_state.active_modal == UiModalKind::ArchivePassword {
            self.ui_state.active_modal = UiModalKind::None;
        }
    }

    /// Open the password modal for the failed layer. A wrong password detected before the modal
    /// exists (member-encrypted ZIP/CBZ) is applied immediately so the localized error line and
    /// the retry backoff are visible on the first prompt. `PasswordRequired`/`EncryptedHeader`
    /// stay fresh; the header-only hint comes from `PasswordScope::header_only`.
    pub(super) fn show_archive_password_dialog(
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
        let mut dialog = ArchivePasswordDialog::new(path, format, scope, None);
        if kind == ArchiveErrorKind::WrongPassword {
            dialog.on_rejected(kind, Instant::now());
        }
        self.ui_state.archive.password_modal = Some(dialog);
        self.ui_state.active_modal = UiModalKind::ArchivePassword;
        self.ui_state.active_top_panel = None;
    }

    pub(super) fn fail_archive_open_guided(&mut self, kind: ArchiveErrorKind) {
        self.ui_state.archive.solid_progress = None;
        self.ui_state.archive.last_error = Some(ArchiveUiError::new(kind));
        self.ui_state.archive.password_modal = None;
        if self.ui_state.active_modal == UiModalKind::ArchivePassword {
            self.ui_state.active_modal = UiModalKind::None;
        }
    }

    /// Archive open failure handoff: password errors route to the modal, everything else
    /// clears pending navigation and surfaces the guided error panel.
    pub(super) fn fail_archive_open(
        &mut self,
        path: PathBuf,
        format: ArchiveFormat,
        kind: ArchiveErrorKind,
    ) {
        if is_password_error_kind(kind) {
            self.show_archive_password_dialog(path, format, kind);
        } else {
            self.ui_state.archive.pending_parent_frame = None;
            self.ui_state.archive.pending_pop_parent = false;
            self.ui_state.archive.last_error = Some(ArchiveUiError::new(kind));
            self.cancel_archive_in_flight();
        }
    }

    /// Push the saved parent frame when a nested archive open succeeds.
    pub(super) fn push_parent_frame(&mut self, frame: Option<ArchiveStackFrame>) {
        if let Some(frame) = frame {
            self.ui_state.archive.open_stack.push(frame);
        }
    }

    /// List `path` on the blocking executor thread without touching UI state.
    pub(super) fn list_archive_for_ui(
        port: &Arc<dyn super::ArchiveServicePort>,
        path: &std::path::Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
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
                // `archive_path` is the outer host container and `format` is its declared
                // format; `listing.format` is only the last listed layer (inner archive),
                // so it must not seed a read request's outer-container format.
                documents.push(rv_core::DocumentRef::ArchiveMember {
                    archive_path: listing.archive_path.clone(),
                    nested_chain: listing.nested_chain.clone(),
                    entry_id: entry.id,
                    raw_name: entry.raw_name.clone(),
                    display_name: entry.display_name.clone(),
                    logical_parent: entry.logical_parent.clone(),
                    archive_format: format,
                    size_hint: entry.size,
                    modified_unix_secs: entry.modified_unix_secs,
                    is_encrypted: entry.is_encrypted,
                });
            }
        }
        ArchiveLoadOutcome::Ok(ArchiveOpenDetails {
            listing,
            documents: rv_core::DocumentList::from_documents(documents, None),
            nested_archives,
        })
    }
}
