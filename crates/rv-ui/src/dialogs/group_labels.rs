// SPDX-License-Identifier: GPL-3.0-only
//! Pure paired-file badge labels, companion lookups, and directory scanning shared by the
//! EXIF overlay, file navigator, strip, and grouped delete confirmation.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fluent_bundle::FluentValue;
use rv_core::grouping::{classify_paired_format, group_paired_files};
use rv_core::{
    GroupingPreference, PairedFormat, PairedGroup, PairedGroupKind, linked_operation_impact,
};

use crate::i18n::Translator;

/// Lightweight badge shown for a grouped file in UI surfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedBadge {
    /// Short role label such as `JPG + CR2` or `PSD + CLIP`.
    pub label: String,
    /// Present when the group has a `.clip` companion that RookieView cannot preview yet.
    pub sidecar_note: Option<String>,
}

fn extension_upper(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_uppercase())
        .filter(|ext| !ext.is_empty())
        .unwrap_or_default()
}

fn role_extensions(group: &PairedGroup, role: PairedFormat) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for path in &group.files {
        if classify_paired_format(path) == Some(role) {
            let ext = extension_upper(path);
            if !ext.is_empty() && seen.insert(ext.clone()) {
                out.push(ext);
            }
        }
    }
    out.sort();
    out
}

/// Build the short role label for `group` using [`GroupingPreference::JpegFirst`].
///
/// Only extensions are used; `.clip` is a sidecar label and never implies decodability.
pub fn paired_badge_label(group: &PairedGroup, tr: &Translator) -> String {
    paired_badge_label_with_preference(group, GroupingPreference::JpegFirst, tr)
}

/// Build the short role label for `group` under the requested [`GroupingPreference`].
///
/// For `RawAndJpeg`, `RawFirst` places the RAW extension before the JPEG extension;
/// `PsdAndClip` always keeps `PSD` first.
pub fn paired_badge_label_with_preference(
    group: &PairedGroup,
    preference: GroupingPreference,
    tr: &Translator,
) -> String {
    let (primary_role, companion_role) = match group.kind {
        PairedGroupKind::RawAndJpeg => match preference {
            GroupingPreference::JpegFirst => (PairedFormat::Jpeg, PairedFormat::Raw),
            GroupingPreference::RawFirst => (PairedFormat::Raw, PairedFormat::Jpeg),
        },
        PairedGroupKind::PsdAndClip => (PairedFormat::Psd, PairedFormat::Clip),
    };
    let primary_exts = role_extensions(group, primary_role);
    let mut companions = role_extensions(group, companion_role);
    if primary_exts.len() > 1 {
        companions.extend(primary_exts[1..].iter().cloned());
    }
    let primary = primary_exts.first().cloned().unwrap_or_default();
    let companions_joined = companions.join(" + ");
    if primary.is_empty() {
        return companions_joined;
    }
    if companions_joined.is_empty() {
        return primary;
    }
    tr.t_args(
        "group-badge-label",
        &[
            ("primary", FluentValue::from(primary)),
            ("companions", FluentValue::from(companions_joined)),
        ],
    )
}

fn clip_sidecar_note(group: &PairedGroup, tr: &Translator) -> Option<String> {
    let clip_path = group
        .files
        .iter()
        .find(|path| classify_paired_format(path) == Some(PairedFormat::Clip))?;
    let ext = clip_path
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_else(|| ".clip".to_owned());
    Some(tr.t_args(
        "group-sidecar-not-previewable",
        &[("ext", FluentValue::from(ext))],
    ))
}

/// Return the paired badge for `target` under [`GroupingPreference::JpegFirst`].
pub fn paired_badge_for_path(
    candidates: &[PathBuf],
    target: &Path,
    tr: &Translator,
) -> Option<PairedBadge> {
    paired_badge_for_path_with_preference(candidates, target, GroupingPreference::JpegFirst, tr)
}

/// Return the paired badge for `target` when it belongs to a group within `candidates`.
pub fn paired_badge_for_path_with_preference(
    candidates: &[PathBuf],
    target: &Path,
    preference: GroupingPreference,
    tr: &Translator,
) -> Option<PairedBadge> {
    let group = group_paired_files(candidates)
        .into_iter()
        .find(|group| group.contains(target))?;
    Some(PairedBadge {
        label: paired_badge_label_with_preference(&group, preference, tr),
        sidecar_note: clip_sidecar_note(&group, tr),
    })
}

/// File names affected by a linked delete operation on `target` under [`GroupingPreference::JpegFirst`].
pub fn linked_operation_file_names(candidates: &[PathBuf], target: &Path) -> Vec<String> {
    linked_operation_file_names_with_preference(candidates, target, GroupingPreference::JpegFirst)
}

/// File names affected by a linked delete operation on `target` under `preference`.
///
/// Uses [`rv_core::linked_operation_impact`] so every same-group member (including `.clip`
/// sidecars) is listed with the preferred primary file first.
pub fn linked_operation_file_names_with_preference(
    candidates: &[PathBuf],
    target: &Path,
    preference: GroupingPreference,
) -> Vec<String> {
    linked_operation_impact(candidates, target, preference).file_names()
}

/// Companion paths (all other same-group members) for `target` under [`GroupingPreference::JpegFirst`].
pub fn linked_companions_for_path(candidates: &[PathBuf], target: &Path) -> Vec<PathBuf> {
    linked_companions_for_path_with_preference(candidates, target, GroupingPreference::JpegFirst)
}

/// Companion paths (all other same-group members) for `target`, ordered by `preference` and
/// never including `target` itself.
pub fn linked_companions_for_path_with_preference(
    candidates: &[PathBuf],
    target: &Path,
    preference: GroupingPreference,
) -> Vec<PathBuf> {
    let impact = linked_operation_impact(candidates, target, preference);
    if impact.group_kind.is_none() {
        return Vec::new();
    }
    impact
        .affected_paths
        .into_iter()
        .filter(|path| path.as_path() != target)
        .collect()
}

/// Language-independent paired-file lookup index for one scanned directory set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PairedIndex {
    groups_by_path: HashMap<PathBuf, Arc<PairedGroup>>,
    dirs_key: BTreeSet<PathBuf>,
    preference: GroupingPreference,
}

impl PairedIndex {
    /// Build the index from one `group_paired_files` pass over `candidates` (`JpegFirst`).
    pub fn build(candidates: &[PathBuf], dirs_key: BTreeSet<PathBuf>) -> Self {
        Self::build_with_preference(candidates, dirs_key, GroupingPreference::JpegFirst)
    }

    /// Build the index from one `group_paired_files` pass over `candidates` with `preference`.
    pub fn build_with_preference(
        candidates: &[PathBuf],
        dirs_key: BTreeSet<PathBuf>,
        preference: GroupingPreference,
    ) -> Self {
        let mut groups_by_path = HashMap::new();
        for group in group_paired_files(candidates) {
            let group = Arc::new(group);
            for path in &group.files {
                groups_by_path.insert(path.clone(), Arc::clone(&group));
            }
        }
        Self {
            groups_by_path,
            dirs_key,
            preference,
        }
    }

    /// Active grouping preference associated with this index.
    pub fn preference(&self) -> GroupingPreference {
        self.preference
    }

    /// Whether this index has completed a scan for `dir`.
    pub fn is_ready_for_dir(&self, dir: &Path) -> bool {
        self.dirs_key.contains(dir)
    }

    /// Format the badge for `target` with this index's configured preference (O(1) lookup).
    pub fn badge_for_path(&self, target: &Path, tr: &Translator) -> Option<PairedBadge> {
        self.badge_for_path_with_preference(target, self.preference, tr)
    }

    /// Format the badge for `target` under an explicit [`GroupingPreference`] (O(1) lookup).
    pub fn badge_for_path_with_preference(
        &self,
        target: &Path,
        preference: GroupingPreference,
        tr: &Translator,
    ) -> Option<PairedBadge> {
        let group = self.groups_by_path.get(target)?;
        Some(PairedBadge {
            label: paired_badge_label_with_preference(group, preference, tr),
            sidecar_note: clip_sidecar_note(group, tr),
        })
    }

    /// Return every other member of `target`'s group, excluding `target` itself.
    pub fn companions_for_path(&self, target: &Path) -> Vec<PathBuf> {
        self.companions_for_path_with_preference(target, self.preference)
    }

    /// Return every other member of `target`'s group ordered by `preference`, excluding `target`.
    pub fn companions_for_path_with_preference(
        &self,
        target: &Path,
        preference: GroupingPreference,
    ) -> Vec<PathBuf> {
        let Some(group) = self.groups_by_path.get(target) else {
            return Vec::new();
        };
        let mut companions = Vec::with_capacity(group.files.len().saturating_sub(1));
        if let Some(primary) = group.primary_path(preference)
            && primary != target
        {
            companions.push(primary.to_path_buf());
        }
        companions.extend(
            group
                .companion_paths(preference)
                .into_iter()
                .filter(|path| path.as_path() != target),
        );
        companions
    }

    /// Drop all cached groups and the scanned-directory readiness key.
    pub fn clear(&mut self) {
        self.groups_by_path.clear();
        self.dirs_key.clear();
    }

    /// Directory set covered by this index.
    pub fn dirs_key(&self) -> &BTreeSet<PathBuf> {
        &self.dirs_key
    }
}

/// Return companions for `target`, falling back to one synchronous directory scan when
/// the async index is not ready for `target`'s parent directory.
pub fn companions_with_fallback(
    index: &PairedIndex,
    target: &Path,
    group_paired_files: bool,
) -> Vec<PathBuf> {
    companions_with_fallback_with_preference(index, target, group_paired_files, index.preference())
}

/// Return companions for `target` ordered by `preference`, falling back to one synchronous
/// directory scan when the async index is not ready for `target`'s parent directory.
pub fn companions_with_fallback_with_preference(
    index: &PairedIndex,
    target: &Path,
    group_paired_files: bool,
    preference: GroupingPreference,
) -> Vec<PathBuf> {
    if !group_paired_files {
        return Vec::new();
    }
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    if index.is_ready_for_dir(&parent) {
        return index.companions_for_path_with_preference(target, preference);
    }
    let dirs = BTreeSet::from([parent]);
    let candidates = scan_paired_dirs(&dirs);
    linked_companions_for_path_with_preference(&candidates, target, preference)
}

/// Scan the given deduplicated directories for files with pairing-role extensions.
pub fn scan_paired_dirs(dirs: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let path = entry.path();
            if classify_paired_format(&path).is_some() {
                out.push(path);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Collect pairing candidates for `files`: the list itself plus same-directory companion files.
///
/// Directory names are unique and only files whose extension is a pairing role are collected,
/// keeping the scan bounded and ignoring unsupported documents. Must be called from event
/// handlers, never from `render`.
pub fn scan_paired_candidates(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for path in files {
        if classify_paired_format(path).is_some() {
            out.push(path.clone());
        }
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            dirs.insert(parent.to_path_buf());
        }
    }
    out.extend(scan_paired_dirs(&dirs));
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_helpers_cover_raw_jpeg_and_psd_clip_roles() {
        let tr = Translator::new("en");
        let raw = vec![PathBuf::from("a/photo.JPG"), PathBuf::from("a/photo.CR2")];
        let badge =
            paired_badge_for_path(&raw, Path::new("a/photo.JPG"), &tr).expect("raw+jpeg badge");
        assert_eq!(badge.label, "JPG + CR2");
        assert!(badge.sidecar_note.is_none());

        let clip = vec![PathBuf::from("a/art.psd"), PathBuf::from("a/art.clip")];
        let badge =
            paired_badge_for_path(&clip, Path::new("a/art.psd"), &tr).expect("psd+clip badge");
        assert_eq!(badge.label, "PSD + CLIP");
        assert!(
            badge
                .sidecar_note
                .as_deref()
                .is_some_and(|note| note.contains(".clip") && note.contains("not supported"))
        );
        assert_eq!(
            linked_operation_file_names(&clip, Path::new("a/art.psd")),
            vec!["art.psd".to_owned(), "art.clip".to_owned()]
        );
        assert_eq!(
            linked_companions_for_path(&raw, Path::new("a/photo.JPG")),
            vec![PathBuf::from("a/photo.CR2")]
        );
        assert!(linked_companions_for_path(&raw, Path::new("a/solo.jpg")).is_empty());
    }
}
