// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 rename dialog state: filename stem pre-selection, live validation, and key editing.

use std::path::{Path, PathBuf};

use rv_core::{RenameFilenameError, validate_rename_filename};

/// Editable filename buffer with a char-indexed selection and caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameEditor {
    chars: Vec<char>,
    anchor: usize,
    focus: usize,
}

impl RenameEditor {
    /// Create an editor for `file_name` with the filename stem selected.
    pub fn with_stem_selected(file_name: &str) -> Self {
        let chars: Vec<char> = file_name.chars().collect();
        let stem_chars = Path::new(file_name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(|stem| stem.chars().count())
            .unwrap_or(chars.len())
            .min(chars.len());
        Self {
            chars,
            anchor: 0,
            focus: stem_chars,
        }
    }

    /// Current filename text.
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Current character buffer.
    pub fn chars(&self) -> &[char] {
        &self.chars
    }

    /// Normalized `(start, end)` selection range in char indices.
    pub fn selection(&self) -> (usize, usize) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    /// Caret position in char indices.
    pub fn caret(&self) -> usize {
        self.focus
    }

    /// Select the entire buffer.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.focus = self.chars.len();
    }

    /// Move the caret to a clamped char index, optionally extending the selection.
    pub fn set_caret(&mut self, index: usize, extend_selection: bool) {
        let index = index.min(self.chars.len());
        if extend_selection {
            self.focus = index;
        } else {
            self.anchor = index;
            self.focus = index;
        }
    }

    /// Move left; without selection collapses to its start, otherwise steps one char.
    pub fn move_left(&mut self, extend_selection: bool) {
        let (start, _) = self.selection();
        let target = if !extend_selection && start != self.focus {
            start
        } else {
            self.focus.saturating_sub(1)
        };
        self.set_caret(target, extend_selection);
    }

    /// Move right; without selection collapses to its end, otherwise steps one char.
    pub fn move_right(&mut self, extend_selection: bool) {
        let (_, end) = self.selection();
        let target = if !extend_selection && end != self.focus {
            end
        } else {
            (self.focus + 1).min(self.chars.len())
        };
        self.set_caret(target, extend_selection);
    }

    /// Move to the start of the buffer.
    pub fn move_home(&mut self, extend_selection: bool) {
        self.set_caret(0, extend_selection);
    }

    /// Move to the end of the buffer.
    pub fn move_end(&mut self, extend_selection: bool) {
        self.set_caret(self.chars.len(), extend_selection);
    }

    fn delete_selection(&mut self) -> bool {
        let (start, end) = self.selection();
        if start == end {
            return false;
        }
        self.chars.drain(start..end);
        self.anchor = start;
        self.focus = start;
        true
    }

    /// Insert a single character, replacing the current selection.
    pub fn insert_char(&mut self, ch: char) {
        let (start, end) = self.selection();
        self.chars.splice(start..end, std::iter::once(ch));
        let caret = start + 1;
        self.anchor = caret;
        self.focus = caret;
    }

    /// Insert a string, replacing the current selection.
    pub fn insert_str(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let (start, end) = self.selection();
        let inserted: Vec<char> = text.chars().collect();
        let count = inserted.len();
        self.chars.splice(start..end, inserted);
        let caret = start + count;
        self.anchor = caret;
        self.focus = caret;
    }

    /// Paste clipboard text, dropping line-break/tab control characters.
    pub fn paste_text(&mut self, text: &str) {
        let cleaned: String = text
            .chars()
            .filter(|ch| !matches!(ch, '\r' | '\n' | '\t'))
            .collect();
        self.insert_str(&cleaned);
    }

    /// Delete the selection, or one character before the caret.
    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.focus > 0 {
            self.chars.remove(self.focus - 1);
            self.anchor = self.focus - 1;
            self.focus -= 1;
        }
    }

    /// Delete the selection, or one character after the caret.
    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.focus < self.chars.len() {
            self.chars.remove(self.focus);
            self.anchor = self.focus;
        }
    }
}

/// Session-only state for the F2 rename modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameDialog {
    /// Original image path being renamed.
    pub original_path: PathBuf,
    /// Original bare filename.
    pub original_name: String,
    /// Editable filename buffer with stem selection.
    pub editor: RenameEditor,
    /// Companion paths that remain untouched when grouping is enabled.
    pub companions: Vec<PathBuf>,
    validation: Result<(), RenameFilenameError>,
}

impl RenameDialog {
    /// Build a rename dialog for `original_path` and pre-select its filename stem.
    pub fn new(original_path: PathBuf, companions: Vec<PathBuf>) -> Option<Self> {
        let original_name = original_path.file_name()?.to_string_lossy().into_owned();
        if original_name.is_empty() {
            return None;
        }
        let editor = RenameEditor::with_stem_selected(&original_name);
        let mut dialog = Self {
            original_path,
            original_name,
            editor,
            companions,
            validation: Ok(()),
        };
        dialog.refresh_validation();
        Some(dialog)
    }

    /// Recompute live validation from the current editor text.
    pub fn refresh_validation(&mut self) {
        self.validation = validate_rename_filename(&self.new_name());
    }

    /// Current candidate filename.
    pub fn new_name(&self) -> String {
        self.editor.text()
    }

    /// Live validation result for the current candidate filename.
    pub fn validation(&self) -> Result<(), RenameFilenameError> {
        self.validation
    }

    /// Whether the current candidate filename passes validation.
    pub fn is_valid(&self) -> bool {
        self.validation.is_ok()
    }

    /// Whether the candidate still equals the original filename.
    pub fn is_unchanged(&self) -> bool {
        self.new_name() == self.original_name
    }

    /// Whether the Rename button can be activated.
    pub fn can_confirm(&self) -> bool {
        self.is_valid() && !self.is_unchanged()
    }

    /// Whether the current candidate changes the extension relative to the original filename.
    pub fn extension_changed(&self) -> bool {
        rename_extension_changed(&self.original_name, &self.new_name())
    }
}

/// Return whether `proposed` changes the file extension relative to `original`.
///
/// ASCII extension comparison is case-insensitive so case-only renames such as
/// `photo.jpg` -> `Photo.JPG` do not trigger a spurious format-mismatch warning.
pub fn rename_extension_changed(original: &str, proposed: &str) -> bool {
    let orig_ext = Path::new(original).extension().and_then(|ext| ext.to_str());
    let next_ext = Path::new(proposed).extension().and_then(|ext| ext.to_str());
    match (orig_ext, next_ext) {
        (None, None) => false,
        (Some(a), Some(b)) => !a.eq_ignore_ascii_case(b),
        _ => true,
    }
}

/// Result of routing one key event into an open rename dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameKeyOutcome {
    /// The dialog text or selection changed and should re-render.
    Edited,
    /// The key was consumed without touching the dialog.
    Consumed,
    /// Escape: cancel and close the rename modal.
    Cancel,
    /// Enter: attempt to confirm the rename.
    Submit,
}

/// Apply a normalized key event to an open rename dialog.
///
/// `clipboard_text` is only consulted for Ctrl+V and must be fetched by the caller
/// from the system clipboard. No filesystem access happens here.
pub fn apply_rename_key(
    dialog: &mut RenameDialog,
    key: &str,
    ctrl: bool,
    alt: bool,
    shift: bool,
    key_char: Option<&str>,
    clipboard_text: Option<&str>,
) -> RenameKeyOutcome {
    let lower = key.to_ascii_lowercase();
    if !ctrl && !alt && lower == "escape" {
        return RenameKeyOutcome::Cancel;
    }
    if !ctrl && !alt && lower == "enter" {
        return RenameKeyOutcome::Submit;
    }
    if !ctrl && !alt && lower == "backspace" {
        dialog.editor.backspace();
        dialog.refresh_validation();
        return RenameKeyOutcome::Edited;
    }
    if !ctrl && !alt && lower == "delete" {
        dialog.editor.delete_forward();
        dialog.refresh_validation();
        return RenameKeyOutcome::Edited;
    }
    if !alt && lower == "left" {
        dialog.editor.move_left(shift);
        return RenameKeyOutcome::Edited;
    }
    if !alt && lower == "right" {
        dialog.editor.move_right(shift);
        return RenameKeyOutcome::Edited;
    }
    if !alt && lower == "home" {
        dialog.editor.move_home(shift);
        return RenameKeyOutcome::Edited;
    }
    if !alt && lower == "end" {
        dialog.editor.move_end(shift);
        return RenameKeyOutcome::Edited;
    }
    if ctrl && !alt && !shift && lower == "a" {
        dialog.editor.select_all();
        return RenameKeyOutcome::Edited;
    }
    if ctrl && !alt && lower == "v" {
        let Some(text) = clipboard_text else {
            return RenameKeyOutcome::Consumed;
        };
        dialog.editor.paste_text(text);
        dialog.refresh_validation();
        return RenameKeyOutcome::Edited;
    }
    if !ctrl && !alt {
        let mut edited = false;
        if let Some(text) = key_char {
            for ch in text.chars() {
                if !ch.is_control() {
                    dialog.editor.insert_char(ch);
                    edited = true;
                }
            }
        } else if lower == "space" {
            dialog.editor.insert_char(' ');
            edited = true;
        }
        if edited {
            dialog.refresh_validation();
            return RenameKeyOutcome::Edited;
        }
    }
    RenameKeyOutcome::Consumed
}
