// SPDX-License-Identifier: GPL-3.0-only
//! Wave 3B archive UI state machine: password dialog, secrets, solid progress state, and
//! archive read-only boundary predicates.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use rv_core::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchivePassword,
    PasswordPromptState, PasswordScope, ViewSnapshot,
};

use crate::rename_flow::RenameEditor;
use crate::shell::ExternalToolStatus;

/// Delay after a rejected password attempt before submit becomes available again.
pub const PASSWORD_RETRY_BACKOFF: Duration = Duration::from_millis(500);

/// Secret-free view of the last archive failure shown in the quiet status panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveUiError {
    pub kind: ArchiveErrorKind,
    /// Only true for external extractor failures (never native ZIP/7Z/TAR).
    pub can_choose_tool: bool,
    pub can_retry: bool,
    pub can_go_parent: bool,
}

impl ArchiveUiError {
    /// Build the guided error action matrix for one archive failure kind.
    pub fn new(kind: ArchiveErrorKind) -> Self {
        let can_choose_tool = matches!(
            kind,
            ArchiveErrorKind::ExternalToolMissing | ArchiveErrorKind::ExternalToolTooOld
        );
        let can_retry = matches!(
            kind,
            ArchiveErrorKind::PasswordRequired
                | ArchiveErrorKind::WrongPassword
                | ArchiveErrorKind::EncryptedHeader
                | ArchiveErrorKind::BombOrQuotaExceeded
                | ArchiveErrorKind::ExternalToolMissing
                | ArchiveErrorKind::ExternalToolTooOld
                | ArchiveErrorKind::Corrupt
        );
        let can_go_parent = matches!(
            kind,
            ArchiveErrorKind::NestingLimitExceeded | ArchiveErrorKind::BombOrQuotaExceeded
        );
        Self {
            kind,
            can_choose_tool,
            can_retry,
            can_go_parent,
        }
    }
}

impl From<ArchiveErrorKind> for ArchiveUiError {
    fn from(kind: ArchiveErrorKind) -> Self {
        Self::new(kind)
    }
}

/// Single normalized key event routed into the archive password modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PasswordKey<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key_char: Option<&'a str>,
    pub clipboard_text: Option<&'a str>,
}

impl<'a> PasswordKey<'a> {
    const fn plain(key: &'a str) -> Self {
        Self {
            key,
            ctrl: false,
            alt: false,
            shift: false,
            key_char: None,
            clipboard_text: None,
        }
    }

    /// Plain Enter key.
    pub const fn enter() -> Self {
        Self::plain("enter")
    }
    /// Plain Escape key.
    pub const fn escape() -> Self {
        Self::plain("escape")
    }
    /// Plain Backspace.
    pub const fn backspace() -> Self {
        Self::plain("backspace")
    }
    /// Plain Home.
    pub const fn home() -> Self {
        Self::plain("home")
    }
    /// Plain Delete (forward delete).
    pub const fn delete_forward() -> Self {
        Self::plain("delete")
    }

    /// Ctrl+A select-all.
    pub const fn select_all() -> Self {
        Self {
            ctrl: true,
            ..Self::plain("a")
        }
    }

    /// Ctrl+V paste from the supplied clipboard text.
    pub const fn paste(text: &'a str) -> Self {
        Self {
            ctrl: true,
            clipboard_text: Some(text),
            ..Self::plain("v")
        }
    }
}

/// Outcome of routing one key into an open archive password dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKeyOutcome {
    /// Join two independently delivered UTF-16 keystroke halves before decoding.
    BufferHighSurrogate(char),
    /// Insert a single decoded character and notify.
    Insert(char),
    /// The dialog text or selection changed.
    Edited,
    /// Key consumed without changing the dialog.
    Consumed,
    /// Escape: cancel and drop all pending secrets.
    Cancel,
    /// Enter: attempt to submit the typed password.
    Submit,
}

#[derive(Clone)]
/// Password modal backed by [`RenameEditor`] with masked display and redacted `Debug`.
pub struct ArchivePasswordDialog {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub scope: PasswordScope,
    pub prompt_state: PasswordPromptState,
    pub error_kind: Option<ArchiveErrorKind>,
    pub retry_backoff_until: Option<Instant>,
    pub in_flight: bool,
    pub is_external_rar: bool,
    pub editor: RenameEditor,
    pending_high_surrogate: Option<char>,
    error_cleared_on_edit: bool,
}

impl fmt::Debug for ArchivePasswordDialog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArchivePasswordDialog")
            .field("archive_path", &self.archive_path)
            .field("format", &self.format)
            .field("scope", &self.scope)
            .field("prompt_state", &self.prompt_state)
            .field("error_kind", &self.error_kind)
            .field("in_flight", &self.in_flight)
            .field("is_external_rar", &self.is_external_rar)
            .field("editor", &"RenameEditor([REDACTED])")
            .finish()
    }
}

impl PartialEq for ArchivePasswordDialog {
    fn eq(&self, other: &Self) -> bool {
        self.archive_path == other.archive_path
            && self.format == other.format
            && self.scope == other.scope
            && self.prompt_state == other.prompt_state
            && self.error_kind == other.error_kind
            && self.in_flight == other.in_flight
            && self.is_external_rar == other.is_external_rar
            && self.editor == other.editor
    }
}

impl Eq for ArchivePasswordDialog {}

impl ArchivePasswordDialog {
    /// Create an empty masked password dialog for the target layer.
    pub fn new(
        archive_path: PathBuf,
        format: ArchiveFormat,
        scope: PasswordScope,
        entry_id: Option<ArchiveEntryId>,
    ) -> Self {
        let scope = PasswordScope {
            entry_id: scope.entry_id.or(entry_id),
            ..scope
        };
        Self {
            archive_path,
            format,
            scope,
            prompt_state: PasswordPromptState::Required,
            error_kind: None,
            retry_backoff_until: None,
            in_flight: false,
            is_external_rar: format == ArchiveFormat::Rar,
            editor: RenameEditor::with_stem_selected(""),
            pending_high_surrogate: None,
            error_cleared_on_edit: false,
        }
    }

    pub fn prompt_state(&self) -> PasswordPromptState {
        self.prompt_state
    }

    pub fn error_kind(&self) -> Option<ArchiveErrorKind> {
        self.error_kind
    }

    /// Only RAR/CBR external pipelines pass the password to CLI arguments.
    pub fn is_external_rar(&self) -> bool {
        self.is_external_rar
    }

    /// Masked display `(segments, caret, sel_end)` where every character is `•`.
    pub fn masked_segments(&self) -> (String, usize, usize) {
        let len = self.editor.chars().len();
        (
            "•".repeat(len),
            self.editor.caret(),
            self.editor.selection().1,
        )
    }

    /// Masked display string containing only bullets.
    pub fn format_masked_display(&self) -> String {
        self.masked_segments().0
    }

    /// Insert plain text (already-typed characters or pasted text).
    pub fn insert_text(&mut self, text: &str) {
        if !text.is_empty() {
            self.editor.insert_str(text);
            self.mark_edited();
        }
    }

    fn mark_edited(&mut self) {
        self.pending_high_surrogate = None;
        if self.in_flight {
            return;
        }
        self.error_cleared_on_edit = false;
        if self.error_kind.is_some() {
            self.error_kind = None;
        }
        if self.prompt_state == PasswordPromptState::Rejected {
            self.prompt_state = PasswordPromptState::Required;
        }
    }

    /// Clear a rejected-password error line when the user edits the input.
    pub fn clear_error(&mut self) {
        if !self.in_flight {
            self.error_kind = None;
            self.error_cleared_on_edit = false;
        }
    }

    /// Whether a new submit attempt is allowed at `now` (non-empty, not in flight, backoff over).
    pub fn can_submit(&self, now: Instant) -> bool {
        if self.in_flight || self.editor.chars().is_empty() {
            return false;
        }
        if self.retry_backoff_until.is_some_and(|until| now < until) {
            return false;
        }
        true
    }

    /// Route one normalized key event through the shared [`RenameEditor`] semantics.
    pub fn on_key(&mut self, event: PasswordKey<'_>) -> ArchiveKeyOutcome {
        let lower = event.key.to_ascii_lowercase();
        let plain = !event.ctrl && !event.alt;
        if plain && lower == "escape" {
            return ArchiveKeyOutcome::Cancel;
        }
        if plain && lower == "enter" {
            return ArchiveKeyOutcome::Submit;
        }
        if !plain && !event.alt && !event.shift && lower == "a" && event.ctrl {
            self.editor.select_all();
            return ArchiveKeyOutcome::Edited;
        }
        if self.in_flight {
            return ArchiveKeyOutcome::Consumed;
        }
        if plain && lower == "backspace" {
            self.editor.backspace();
            self.mark_edited();
            return ArchiveKeyOutcome::Edited;
        }
        if plain && lower == "delete" {
            self.editor.delete_forward();
            self.mark_edited();
            return ArchiveKeyOutcome::Edited;
        }
        if !event.alt && lower == "left" {
            self.editor.move_left(event.shift);
            return ArchiveKeyOutcome::Edited;
        }
        if !event.alt && lower == "right" {
            self.editor.move_right(event.shift);
            return ArchiveKeyOutcome::Edited;
        }
        if !event.alt && lower == "home" {
            self.editor.move_home(event.shift);
            return ArchiveKeyOutcome::Edited;
        }
        if !event.alt && lower == "end" {
            self.editor.move_end(event.shift);
            return ArchiveKeyOutcome::Edited;
        }
        if event.ctrl && !event.alt && lower == "v" {
            let Some(text) = event.clipboard_text else {
                return ArchiveKeyOutcome::Consumed;
            };
            self.editor.paste_text(text);
            self.mark_edited();
            return ArchiveKeyOutcome::Edited;
        }
        if !plain {
            return ArchiveKeyOutcome::Consumed;
        }
        if let Some(ch) = self.pending_high_surrogate.take() {
            let second = event
                .key_char
                .and_then(|t| t.chars().next())
                .map_or(0xFFFD, |c| c as u32);
            let buf = [ch as u32 as u16, second as u16];
            if let Some(decoded) = char::decode_utf16(buf.iter().copied())
                .next()
                .and_then(Result::ok)
                .filter(|c| !c.is_control())
            {
                self.editor.insert_char(decoded);
                self.mark_edited();
                return ArchiveKeyOutcome::Insert(decoded);
            }
            return ArchiveKeyOutcome::Consumed;
        }
        if let Some(ch) = event
            .key_char
            .and_then(|t| t.chars().next())
            .filter(|c| !c.is_control())
        {
            if (0xD800..=0xDBFF).contains(&(ch as u32)) {
                self.pending_high_surrogate = Some(ch);
                return ArchiveKeyOutcome::BufferHighSurrogate(ch);
            }
            self.editor.insert_char(ch);
            self.mark_edited();
            return ArchiveKeyOutcome::Insert(ch);
        }
        if lower == "space" {
            self.editor.insert_char(' ');
            self.mark_edited();
            return ArchiveKeyOutcome::Edited;
        }
        ArchiveKeyOutcome::Consumed
    }

    /// Begin one in-flight submit attempt and return the typed password.
    pub fn begin_submit(&mut self) -> Option<ArchivePassword> {
        if !self.can_submit(Instant::now()) {
            return None;
        }
        let mut bytes = Vec::new();
        let mut buf = [0u8; 4];
        for ch in self.editor.chars() {
            bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
        self.in_flight = true;
        self.prompt_state = PasswordPromptState::Submitting;
        self.pending_high_surrogate = None;
        Some(ArchivePassword::new(bytes))
    }

    /// Reject the attempt, wipe the wrong input, and start the retry backoff.
    pub fn on_rejected(&mut self, kind: ArchiveErrorKind, now: Instant) {
        self.wipe_for_failure(kind);
        self.retry_backoff_until = Some(now + PASSWORD_RETRY_BACKOFF);
        self.error_cleared_on_edit = false;
    }

    /// A request failed for a non-password reason (e.g. corruption); wipe typed input.
    pub fn on_failed(&mut self, kind: ArchiveErrorKind) {
        self.wipe_for_failure(kind);
        self.retry_backoff_until = None;
    }

    fn wipe_for_failure(&mut self, kind: ArchiveErrorKind) {
        self.editor = RenameEditor::with_stem_selected("");
        self.error_kind = Some(kind);
        self.prompt_state = PasswordPromptState::Rejected;
        self.in_flight = false;
        self.pending_high_surrogate = None;
    }

    /// A submit attempt was accepted; wipe the input buffer immediately.
    pub fn on_accepted(&mut self) {
        self.cancel();
        self.prompt_state = PasswordPromptState::Accepted;
    }

    /// Cancel and wipe all pending input.
    pub fn cancel(&mut self) {
        self.editor = RenameEditor::with_stem_selected("");
        self.error_kind = None;
        self.in_flight = false;
        self.prompt_state = PasswordPromptState::Cancelled;
        self.pending_high_surrogate = None;
    }
}

/// Non-blocking solid 7z sequential scan progress (never fabricates a total).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SolidScanProgress {
    pub done: usize,
    pub total: Option<usize>,
}

/// Target parameters for opening a (possibly nested) archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingArchiveOpen {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub nested_chain: Vec<ArchiveEntryId>,
}

/// Saved parent container frame for safe nested-archive navigation back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveStackFrame {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub nested_chain: Vec<ArchiveEntryId>,
    pub nested_archives: Vec<ArchiveEntryRef>,
}

#[derive(Clone, Default)]
/// Per-window archive UI/session context; secrets live only here and never in `AppConfig`.
pub struct ArchiveUiState {
    pub archive_path: Option<PathBuf>,
    pub format: Option<ArchiveFormat>,
    pub nested_chain: Vec<ArchiveEntryId>,
    pub passwords: Vec<ArchivePassword>,
    pub nested_archives: Vec<ArchiveEntryRef>,
    pub password_modal: Option<ArchivePasswordDialog>,
    pub solid_progress: Option<SolidScanProgress>,
    pub last_error: Option<ArchiveUiError>,
    pub external_tool_status: Option<ExternalToolStatus>,
    pub active_cancel: Option<Arc<AtomicBool>>,
    pub primary_decode_cancel: Option<Arc<AtomicBool>>,
    pub secondary_decode_cancel: Option<Arc<AtomicBool>>,
    pub open_seq: u64,
    pub pending_open: Option<PendingArchiveOpen>,
    pub pending_parent_frame: Option<ArchiveStackFrame>,
    pub pending_pop_parent: bool,
    /// Previous nesting layers and their nested-archive entries for parent navigation.
    pub open_stack: Vec<ArchiveStackFrame>,
}

impl fmt::Debug for ArchiveUiState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArchiveUiState")
            .field("archive_path", &self.archive_path)
            .field("format", &self.format)
            .field("nested_chain", &self.nested_chain)
            .field("passwords_count", &self.passwords.len())
            .field("nested_archives_len", &self.nested_archives.len())
            .field("password_modal", &self.password_modal)
            .field("solid_progress", &self.solid_progress)
            .field("last_error", &self.last_error)
            .field("external_tool_status", &self.external_tool_status)
            .field("pending_open", &self.pending_open)
            .field("open_seq", &self.open_seq)
            .finish()
    }
}

impl ArchiveUiState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancel the in-flight archive operation and clear every session-only secret.
    pub fn clear_session_secrets(&mut self) {
        if let Some(token) = self.active_cancel.take() {
            token.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        if let Some(token) = self.primary_decode_cancel.take() {
            token.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        if let Some(token) = self.secondary_decode_cancel.take() {
            token.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        self.open_seq = self.open_seq.wrapping_add(1);
        self.passwords.clear();
        self.password_modal = None;
        self.solid_progress = None;
        self.pending_open = None;
        self.pending_parent_frame = None;
        self.pending_pop_parent = false;
        self.last_error = None;
        self.nested_archives.clear();
        self.nested_chain.clear();
        self.open_stack.clear();
        self.archive_path = None;
        self.format = None;
    }

    /// Push a verified password into the ordered outer→inner chain.
    pub fn push_password(&mut self, password: ArchivePassword) {
        self.passwords.push(password);
    }
}

impl PartialEq for ArchiveUiState {
    fn eq(&self, other: &Self) -> bool {
        self.archive_path == other.archive_path
            && self.format == other.format
            && self.nested_chain == other.nested_chain
            && self.passwords == other.passwords
            && self.nested_archives == other.nested_archives
            && self.password_modal == other.password_modal
            && self.solid_progress == other.solid_progress
            && self.last_error == other.last_error
            && self.external_tool_status == other.external_tool_status
            && self.pending_open == other.pending_open
            && self.pending_parent_frame == other.pending_parent_frame
            && self.pending_pop_parent == other.pending_pop_parent
            && self.open_stack == other.open_stack
            && self.open_seq == other.open_seq
            && self.active_cancel.is_some() == other.active_cancel.is_some()
            && self.primary_decode_cancel.is_some() == other.primary_decode_cancel.is_some()
            && self.secondary_decode_cancel.is_some() == other.secondary_decode_cancel.is_some()
    }
}

impl Eq for ArchiveUiState {}

/// Whether the active snapshot is an archive member/session with no writable host path.
pub fn is_archive_read_only(snap: &ViewSnapshot<'_>) -> bool {
    snap.document.is_archive_session
        || snap.document.current_path.is_none()
            && (snap.position.is_some() || snap.document.current_doc.is_some())
}

/// Password-class failure kinds that must open the archive password modal rather than the
/// guided error panel.
pub fn is_password_error_kind(kind: ArchiveErrorKind) -> bool {
    matches!(
        kind,
        ArchiveErrorKind::PasswordRequired
            | ArchiveErrorKind::WrongPassword
            | ArchiveErrorKind::EncryptedHeader
    )
}

/// Friendly safe file stem for saving the visible archive member, stripping `::` and
/// filesystem separators. Returns `None` for ordinary disk files.
pub fn archive_friendly_save_stem(snap: &ViewSnapshot<'_>) -> Option<String> {
    if snap.document.current_path.is_some() {
        return None;
    }
    let raw = snap
        .document
        .current_doc
        .map(|doc| doc.display_name().to_owned())
        .or_else(|| snap.document.file_name.as_deref().map(str::to_owned))?;
    if raw.trim().is_empty() {
        return None;
    }
    let leaf = raw.rsplit(['/', '\\', ':']).next().unwrap_or(&raw).trim();
    let without_ext = Path::new(leaf)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(leaf);
    let sanitized: String = without_ext
        .chars()
        .filter(|&ch| {
            !matches!(
                ch,
                ':' | '/' | '\\' | '\0' | '<' | '>' | '"' | '|' | '?' | '*'
            ) && !ch.is_control()
        })
        .collect();
    let trimmed = sanitized.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        Some("archive-image".to_owned())
    } else {
        Some(trimmed.to_owned())
    }
}
