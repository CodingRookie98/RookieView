// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 rename contracts: Windows filename validation and index-preserving list updates.

use std::fmt;
use std::path::PathBuf;

use crate::document_ref::DocumentRef;
use crate::navigation::DocumentList;

/// Reason a proposed rename target filename is rejected before touching the filesystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameFilenameError {
    /// The filename is empty.
    Empty,
    /// The filename is exactly '.' or '..'.
    DotEntry,
    /// The filename contains a forward or backward slash and could escape the parent directory.
    PathSeparator,
    /// The filename contains a character that is illegal on Windows or a control character.
    InvalidCharacter(char),
    /// The filename ends with a dot or a space (silently stripped by Windows).
    TrailingDotOrSpace,
    /// The filename stem is a Windows reserved device name
    /// (CON/CONIN$/CONOUT$/PRN/AUX/NUL/COM1-9/LPT1-9 and superscript COM¹-³/LPT¹-³).
    ReservedDeviceName,
}

impl fmt::Display for RenameFilenameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("filename is empty"),
            Self::DotEntry => formatter.write_str("'.' and '..' are not valid filenames"),
            Self::PathSeparator => formatter.write_str("filename must not contain path separators"),
            Self::InvalidCharacter(ch) => {
                write!(formatter, "filename contains illegal character {ch:?}")
            }
            Self::TrailingDotOrSpace => {
                formatter.write_str("filename must not end with a dot or space")
            }
            Self::ReservedDeviceName => {
                formatter.write_str("filename is a reserved Windows device name")
            }
        }
    }
}

impl std::error::Error for RenameFilenameError {}

fn is_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "CONIN$" | "CONOUT$" | "PRN" | "AUX" | "NUL"
    ) || is_numbered_device(&upper, "COM")
        || is_numbered_device(&upper, "LPT")
}

fn is_numbered_device(upper: &str, prefix: &str) -> bool {
    upper.strip_prefix(prefix).is_some_and(|suffix| {
        let mut chars = suffix.chars();
        matches!(
            (chars.next(), chars.next()),
            (Some('1'..='9' | '\u{00B9}' | '\u{00B2}' | '\u{00B3}'), None)
        )
    })
}

/// Validate a user-entered replacement filename for the current directory on Windows.
///
/// Accepts bare file names only (no directory components): rejects empty names, '.' / '..',
/// path separators, Windows-illegal and control characters, trailing dots/spaces, and Windows
/// reserved device names (case-insensitive, also when followed by an extension). The extension
/// itself is intentionally not validated here so callers can surface format-specific warnings.
pub fn validate_rename_filename(name: &str) -> Result<(), RenameFilenameError> {
    if name.is_empty() {
        return Err(RenameFilenameError::Empty);
    }
    if name == "." || name == ".." {
        return Err(RenameFilenameError::DotEntry);
    }
    if name.contains(['/', '\\']) {
        return Err(RenameFilenameError::PathSeparator);
    }
    if let Some(invalid) = name
        .chars()
        .find(|&ch| matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/') || ch.is_control())
    {
        return Err(RenameFilenameError::InvalidCharacter(invalid));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(RenameFilenameError::TrailingDotOrSpace);
    }
    if is_reserved_device_name(name) {
        return Err(RenameFilenameError::ReservedDeviceName);
    }
    Ok(())
}

impl DocumentList {
    /// Replace the path at index with new_path while preserving the current selection.
    ///
    /// The document order and current index are never changed by a rename. Returns false
    /// and leaves the list untouched when index is out of range or new_path is empty.
    pub fn rename_at(&mut self, index: usize, new_path: impl Into<PathBuf>) -> bool {
        let new_path = new_path.into();
        if new_path.as_os_str().is_empty() {
            return false;
        }
        let Some(doc) = self.docs.get_mut(index) else {
            return false;
        };
        let DocumentRef::Disk(slot) = doc else {
            return false;
        };
        *slot = new_path.clone();
        if let Some(file_slot) = self.files.get_mut(index) {
            *file_slot = new_path;
        }
        true
    }
}
