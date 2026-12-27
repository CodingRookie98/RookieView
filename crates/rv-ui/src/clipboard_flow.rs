// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 clipboard paste classification: images, copied file paths, or unsupported text.

use std::path::PathBuf;

use gpui::{ClipboardEntry, ClipboardItem, ImageFormat as ClipboardImageFormat};
use rv_core::FormatKind;

/// Payload extracted from one system clipboard snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardPayload {
    /// Encoded image bytes with their declared container format.
    Image {
        /// Declared image format from the clipboard entry.
        format: FormatKind,
        /// Encoded image bytes (decoded on a background executor by the shell).
        bytes: Vec<u8>,
    },
    /// One or more existing local file or directory paths.
    Paths(Vec<PathBuf>),
    /// No usable image or path was found.
    Unsupported,
}

/// Map a GPUI clipboard image format to the shared decoder format kind.
pub fn format_kind_for_clipboard_image(format: ClipboardImageFormat) -> FormatKind {
    match format {
        ClipboardImageFormat::Png => FormatKind::Png,
        ClipboardImageFormat::Jpeg => FormatKind::Jpeg,
        ClipboardImageFormat::Webp => FormatKind::Webp,
        ClipboardImageFormat::Gif => FormatKind::Gif,
        ClipboardImageFormat::Svg => FormatKind::Svg,
        ClipboardImageFormat::Bmp => FormatKind::Bmp,
        ClipboardImageFormat::Tiff => FormatKind::Tiff,
        ClipboardImageFormat::Ico => FormatKind::Ico,
        ClipboardImageFormat::Pnm => FormatKind::Pnm,
    }
}

/// Interpret one clipboard string as a single existing local path.
///
/// Surrounding whitespace and matching quotes (Windows "Copy as path") are ignored.
/// Multiline strings and non-path text are rejected.
pub fn clipboard_text_paths(text: &str) -> Option<Vec<PathBuf>> {
    let trimmed = text.trim().trim_matches('"').trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.contains('\r') {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.exists().then_some(vec![path])
}

/// Classify a clipboard snapshot, preferring image bytes, then external file paths,
/// then a text entry that names an existing local path.
pub fn classify_clipboard_item(item: &ClipboardItem) -> ClipboardPayload {
    for entry in item.entries() {
        if let ClipboardEntry::Image(image) = entry {
            return ClipboardPayload::Image {
                format: format_kind_for_clipboard_image(image.format()),
                bytes: image.bytes().to_vec(),
            };
        }
    }
    for entry in item.entries() {
        if let ClipboardEntry::ExternalPaths(paths) = entry {
            let entries: Vec<PathBuf> = paths.paths().to_vec();
            if !entries.is_empty() {
                return ClipboardPayload::Paths(entries);
            }
        }
    }
    for entry in item.entries() {
        if let ClipboardEntry::String(text) = entry
            && let Some(paths) = clipboard_text_paths(&text.text)
        {
            return ClipboardPayload::Paths(paths);
        }
    }
    ClipboardPayload::Unsupported
}
