// SPDX-License-Identifier: GPL-3.0-only
//! Parsers for external `7-Zip -slt` and `UnRAR lt` listing output.

use std::path::Path;

use rv_core::document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveLimits,
};
use rv_core::{ArchiveListing, FormatKind, ImageError};

use crate::common::{archive_err, civil_from_ymd};
use crate::rar_discovery::ExternalToolFlavor;
use crate::safety::sanitize_archive_entry_path;

pub(crate) fn parse_list_output(
    flavor: ExternalToolFlavor,
    stdout: &[u8],
    archive_path: &Path,
    limits: &ArchiveLimits,
) -> Result<ArchiveListing, ImageError> {
    let text = String::from_utf8_lossy(stdout);
    match flavor {
        ExternalToolFlavor::SevenZip => parse_7z_slt(&text, archive_path, limits),
        ExternalToolFlavor::UnRar => parse_unrar_lt(&text, archive_path, limits),
    }
}

#[derive(Debug, Default)]
struct RawEntry {
    path: Option<String>,
    has_folder_key: bool,
    folder: bool,
    size: Option<u64>,
    modified: Option<i64>,
    encrypted: bool,
    symbolic_link: bool,
    hard_link: bool,
    unsupported: bool,
}

impl RawEntry {
    fn is_skipped(&self) -> bool {
        self.folder || self.symbolic_link || self.hard_link || self.unsupported
    }
}

fn parse_7z_slt(
    text: &str,
    archive_path: &Path,
    limits: &ArchiveLimits,
) -> Result<ArchiveListing, ImageError> {
    let mut entries = Vec::new();
    let mut current = RawEntry::default();
    let mut has_any_field = false;
    let mut solid = false;
    let mut encrypted_header = false;
    let mut total_name_bytes = 0usize;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(value) = line.strip_prefix("Solid = ") {
            solid = value.trim() == "+";
            continue;
        }
        if let Some(value) = line.strip_prefix("Encrypted = ")
            && current.path.is_none()
            && !has_any_field
            && value.trim() == "+"
        {
            encrypted_header = true;
            continue;
        }
        if line.starts_with("----------") || line.trim().is_empty() {
            flush_listing_entry(
                &mut entries,
                &mut current,
                &mut has_any_field,
                &mut total_name_bytes,
                limits,
            )?;
            continue;
        }
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        match key.trim() {
            "Path" => {
                if current.path.is_some() {
                    flush_listing_entry(
                        &mut entries,
                        &mut current,
                        &mut has_any_field,
                        &mut total_name_bytes,
                        limits,
                    )?;
                }
                current.path = Some(value.to_owned());
                has_any_field = true;
            }
            "Folder" => {
                current.has_folder_key = true;
                current.folder = value.trim() == "+";
            }
            "Size" => current.size = value.trim().parse().ok(),
            "Modified" => current.modified = parse_modified(value.trim()),
            "Encrypted" => current.encrypted = value.trim() == "+",
            "Symbolic Link" => current.symbolic_link = true,
            "Hard Link" => current.hard_link = true,
            "Unsupported" => current.unsupported = value.trim() == "+",
            _ => {}
        }
    }
    flush_listing_entry(
        &mut entries,
        &mut current,
        &mut has_any_field,
        &mut total_name_bytes,
        limits,
    )?;
    Ok(ArchiveListing {
        archive_path: archive_path.to_path_buf(),
        format: ArchiveFormat::Rar,
        nested_chain: Vec::new(),
        entries,
        is_solid: solid,
        has_encrypted_header: encrypted_header,
        used_external_tool: true,
    })
}

fn parse_unrar_lt(
    text: &str,
    archive_path: &Path,
    limits: &ArchiveLimits,
) -> Result<ArchiveListing, ImageError> {
    let mut entries = Vec::new();
    let mut current = RawEntry::default();
    let mut has_any_field = false;
    let mut total_name_bytes = 0usize;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            flush_listing_entry(
                &mut entries,
                &mut current,
                &mut has_any_field,
                &mut total_name_bytes,
                limits,
            )?;
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" => {
                if current.path.is_some() {
                    flush_listing_entry(
                        &mut entries,
                        &mut current,
                        &mut has_any_field,
                        &mut total_name_bytes,
                        limits,
                    )?;
                }
                current.path = Some(value.to_owned());
                has_any_field = true;
            }
            "Type" => {
                current.has_folder_key = true;
                let lower = value.to_ascii_lowercase();
                if lower == "directory" || lower == "folder" {
                    current.folder = true;
                }
            }
            "Size" => current.size = value.parse().ok(),
            "Modified" => current.modified = parse_modified(value),
            "Encrypted" => current.encrypted = value == "+",
            "Symbolic Link" => current.symbolic_link = true,
            "Hard Link" => current.hard_link = true,
            "Unsupported" => current.unsupported = value == "+",
            _ => {}
        }
    }
    flush_listing_entry(
        &mut entries,
        &mut current,
        &mut has_any_field,
        &mut total_name_bytes,
        limits,
    )?;
    Ok(ArchiveListing {
        archive_path: archive_path.to_path_buf(),
        format: ArchiveFormat::Rar,
        nested_chain: Vec::new(),
        entries,
        is_solid: false,
        has_encrypted_header: false,
        used_external_tool: true,
    })
}

fn flush_listing_entry(
    entries: &mut Vec<ArchiveEntryRef>,
    current: &mut RawEntry,
    has_any_field: &mut bool,
    total_name_bytes: &mut usize,
    limits: &ArchiveLimits,
) -> Result<(), ImageError> {
    if !*has_any_field {
        return Ok(());
    }
    *has_any_field = false;
    let mut entry = std::mem::take(current);
    // 7-Zip's archive header card carries a `Path = <archive>` line without the per-entry
    // `Folder` key; real member cards always include `Folder = -`/`+`. UnRAR cards always
    // carry a `Type:` line. Skip the header card only; never drop a real member.
    if !entry.has_folder_key {
        return Ok(());
    }
    if entry.is_skipped() {
        return Ok(());
    }
    let Some(path) = entry.path.take() else {
        return Ok(());
    };
    let raw_bytes = path.as_bytes().to_vec();
    *total_name_bytes = total_name_bytes
        .checked_add(raw_bytes.len())
        .ok_or_else(|| {
            archive_err(
                ArchiveErrorKind::UnsafeEntryPath,
                "archive member name metadata overflows",
            )
        })?;
    if *total_name_bytes > limits.max_metadata_bytes {
        return Err(archive_err(
            ArchiveErrorKind::UnsafeEntryPath,
            "archive member name metadata exceeds max_metadata_bytes",
        ));
    }
    let (logical_parent, display_name) = sanitize_archive_entry_path(&raw_bytes, &path, limits)?;
    let id = entries.len() as u64;
    entries.push(ArchiveEntryRef {
        id: ArchiveEntryId(id),
        raw_name: raw_bytes,
        display_name: display_name.clone(),
        logical_parent,
        format: FormatKind::from_path(Path::new(&display_name)),
        archive_format: ArchiveFormat::from_path(Path::new(&display_name)),
        size: entry.size,
        modified_unix_secs: entry.modified,
        is_encrypted: entry.encrypted,
    });
    Ok(())
}

fn parse_modified(value: &str) -> Option<i64> {
    // `2024-01-02 03:04:06` (optionally with fractional seconds). Interpreted as UTC.
    let mut parts = value.split_whitespace();
    let date = parts.next()?;
    let time = parts.next()?;
    let date_parts: Vec<i64> = date
        .split('-')
        .map(|p| p.parse().ok())
        .collect::<Option<Vec<_>>>()?;
    if date_parts.len() != 3 {
        return None;
    }
    let time_hm: Vec<&str> = time.split(':').collect();
    if time_hm.len() < 2 {
        return None;
    }
    let hour: i64 = time_hm[0].parse().ok()?;
    let minute: i64 = time_hm[1].parse().ok()?;
    let second: i64 = time_hm
        .get(2)
        .map(|s| s.split('.').next().unwrap_or(s))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let days = civil_from_ymd(date_parts[0], date_parts[1], date_parts[2]);
    Some(days + hour * 3600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_size_is_preserved_as_none() {
        let stdout = b"----------\nPath = page_01.png\nFolder = -\nAttributes = A\n";
        let listing = parse_list_output(
            ExternalToolFlavor::SevenZip,
            stdout,
            Path::new("book.cbr"),
            &ArchiveLimits::default(),
        )
        .expect("parse listing");
        assert_eq!(listing.entries.len(), 1);
        assert_eq!(listing.entries[0].size, None);
    }
}
