// SPDX-License-Identifier: GPL-3.0-only
//! Pure paired-file grouping (RAW+JPEG and PSD+CLIP) and linked-operation planning.
//!
//! This module is deterministic and filesystem-free: it never reads directories,
//! stats files, or canonicalizes paths. Callers pass candidate paths that already
//! survived navigation filtering. Files pair only when their parent directories
//! compare equal as [`Path`] values and their file stems match after ASCII
//! lowercasing (`to_string_lossy().to_ascii_lowercase()`).
//!
//! Camera RAW files are also recognized by [`crate::FormatKind::Raw`]; `.clip` is
//! a sidecar companion that RookieView does not decode or preview.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf, is_separator};

use crate::DocumentRef;

/// Non-destructive settings contract for paired-file grouping.
///
/// `group_paired_files` defaults to `false` and is persisted through [`crate::AppConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct GroupingSettings {
    /// Whether RAW+JPEG and PSD+CLIP companion files are grouped together.
    pub group_paired_files: bool,
}

/// Canonical list of 19 supported camera RAW file extensions (lowercase, without leading dot).
///
/// Shared between [`crate::FormatKind::from_path`] and [`classify_paired_format`] to prevent drift.
pub const RAW_EXTENSIONS: &[&str] = &[
    "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef", "srw",
    "3fr", "erf", "kdc", "dcr", "mrw", "x3f",
];

/// Pairing role of a file extension, independent of decodability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PairedFormat {
    /// JPEG still image: `.jpg`, `.jpeg`, `.jfif`.
    Jpeg,
    /// Camera RAW: paired with JPEG when grouping is enabled, and recognized as
    /// [`crate::FormatKind::Raw`].
    Raw,
    /// Adobe Photoshop document: `.psd` only (`.psb` is not recognized).
    Psd,
    /// CLIP STUDIO sidecar: `.clip` only; never decoded or previewed.
    Clip,
}

impl PairedFormat {
    /// Returns `true` only for the non-decodable `.clip` companion sidecar.
    pub const fn is_sidecar(self) -> bool {
        matches!(self, Self::Clip)
    }
}

/// Classify a path by extension for paired-file grouping (ASCII case-insensitive).
///
/// Returns `None` for unknown extensions, `.psb`, extension-less names, and
/// directory-like paths ending in a path separator.
pub fn classify_paired_format(path: &Path) -> Option<PairedFormat> {
    if ends_with_separator(path) {
        return None;
    }
    match path
        .extension()?
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" | "jfif" => Some(PairedFormat::Jpeg),
        ext if RAW_EXTENSIONS.contains(&ext) => Some(PairedFormat::Raw),
        "psd" => Some(PairedFormat::Psd),
        "clip" => Some(PairedFormat::Clip),
        _ => None,
    }
}

fn ends_with_separator(path: &Path) -> bool {
    path.as_os_str()
        .to_string_lossy()
        .chars()
        .last()
        .is_some_and(is_separator)
}

/// Which member is displayed as the primary image of a RAW+JPEG group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum GroupingPreference {
    /// Prefer the JPEG (`jpg`/`jpeg`/`jfif`) as primary (default).
    #[default]
    JpegFirst,
    /// Prefer the RAW as primary when the group contains one.
    RawFirst,
}

/// Supported paired-file group kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PairedGroupKind {
    /// Same-stem RAW and JPEG files in one directory.
    RawAndJpeg,
    /// Same-stem PSD and CLIP files in one directory.
    PsdAndClip,
}

/// One paired group sharing a parent directory and normalized file stem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedGroup {
    /// Which pairing rule produced this group.
    pub kind: PairedGroupKind,
    /// Shared parent directory as reported by `Path::parent` (empty for bare file names).
    pub directory: PathBuf,
    /// ASCII-lowercased file stem shared by every member.
    pub stem: String,
    /// All members, deduplicated and sorted by pairing role then path: JPEG before
    /// RAW for `RawAndJpeg`, PSD before CLIP for `PsdAndClip`.
    pub files: Vec<PathBuf>,
}

impl PairedGroup {
    fn primary_role(&self, preference: GroupingPreference) -> PairedFormat {
        match self.kind {
            PairedGroupKind::PsdAndClip => PairedFormat::Psd,
            PairedGroupKind::RawAndJpeg => match preference {
                GroupingPreference::JpegFirst => PairedFormat::Jpeg,
                GroupingPreference::RawFirst => PairedFormat::Raw,
            },
        }
    }

    fn fallback_role(&self, preference: GroupingPreference) -> PairedFormat {
        match self.kind {
            PairedGroupKind::PsdAndClip => PairedFormat::Clip,
            PairedGroupKind::RawAndJpeg => match preference {
                GroupingPreference::JpegFirst => PairedFormat::Raw,
                GroupingPreference::RawFirst => PairedFormat::Jpeg,
            },
        }
    }

    /// Return the primary member for display.
    ///
    /// For [`PairedGroupKind::RawAndJpeg`], `JpegFirst` prefers JPEG and `RawFirst`
    /// prefers RAW; if the preferred role is absent (only possible for a manually
    /// constructed group), the other role is used. For [`PairedGroupKind::PsdAndClip`],
    /// the PSD is always primary regardless of `preference`. Within one role the
    /// lexicographically smallest path wins. Returns `None` only when `files` is empty.
    pub fn primary_path(&self, preference: GroupingPreference) -> Option<&Path> {
        first_path_with_role(&self.files, self.primary_role(preference))
            .or_else(|| first_path_with_role(&self.files, self.fallback_role(preference)))
    }

    /// Return every member except the primary, sorted lexicographically by path.
    pub fn companion_paths(&self, preference: GroupingPreference) -> Vec<PathBuf> {
        let primary = self.primary_path(preference);
        let mut companions: Vec<PathBuf> = self
            .files
            .iter()
            .filter(|path| Some(path.as_path()) != primary)
            .cloned()
            .collect();
        companions.sort();
        companions
    }

    /// Return the file names of all members that have one, in `files` order.
    pub fn file_names(&self) -> Vec<String> {
        file_names_of(&self.files)
    }

    /// Return whether `path` is one of this group's members (exact [`Path`] equality).
    pub fn contains(&self, path: &Path) -> bool {
        self.files.iter().any(|member| member.as_path() == path)
    }
}

fn first_path_with_role(files: &[PathBuf], role: PairedFormat) -> Option<&Path> {
    files
        .iter()
        .filter(|path| classify_paired_format(path) == Some(role))
        .min()
        .map(|path| path.as_path())
}

fn file_names_of(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

/// Group typed disk documents into paired groups, never pairing archive members.
pub fn group_documents(docs: &[DocumentRef]) -> Vec<PairedGroup> {
    let paths: Vec<PathBuf> = docs
        .iter()
        .filter_map(|doc| doc.as_disk_path().map(Path::to_path_buf))
        .collect();
    group_paired_files(&paths)
}

/// Collapse paired RAW+JPEG companions for typed documents, preserving archive members verbatim.
pub fn collapse_paired_documents(
    docs: &[DocumentRef],
    selected: Option<&DocumentRef>,
    preference: GroupingPreference,
) -> (Vec<DocumentRef>, Option<usize>) {
    if docs.is_empty() {
        return (Vec::new(), None);
    }
    let disk_paths: Vec<PathBuf> = docs
        .iter()
        .filter_map(|doc| doc.as_disk_path().map(Path::to_path_buf))
        .collect();
    let selected_path = selected.and_then(DocumentRef::as_disk_path);
    let fixed_disk_paths = selected_path.map(|path| {
        hidden_to_primary_path_map(&disk_paths, preference)
            .get(path)
            .cloned()
            .unwrap_or_else(|| path.to_path_buf())
    });
    let (_, _) = collapse_paired_files(&disk_paths, fixed_disk_paths.as_deref(), preference);
    let (collapsed_disk_paths, _) =
        collapse_paired_files(&disk_paths, fixed_disk_paths.as_deref(), preference);
    let mut output = Vec::with_capacity(docs.len());
    for doc in docs {
        match doc.as_disk_path() {
            Some(path) => {
                if collapsed_disk_paths
                    .iter()
                    .any(|candidate| candidate.as_path() == path)
                {
                    output.push(doc.clone());
                }
            }
            None => output.push(doc.clone()),
        }
    }
    let fixed_selected_key = fixed_disk_paths
        .as_ref()
        .and_then(|path| {
            docs.iter()
                .find(|doc| doc.as_disk_path() == Some(path.as_path()))
        })
        .map(DocumentRef::cache_key);
    let index = fixed_selected_key
        .and_then(|key| {
            output
                .iter()
                .position(|candidate| candidate.cache_key() == key)
        })
        .or_else(|| (!output.is_empty()).then_some(0));
    (output, index)
}

fn hidden_to_primary_path_map(
    paths: &[PathBuf],
    preference: GroupingPreference,
) -> HashMap<PathBuf, PathBuf> {
    let mut map = HashMap::new();
    for group in group_paired_files(paths) {
        if group.kind != PairedGroupKind::RawAndJpeg {
            continue;
        }
        let Some(primary) = group.primary_path(preference) else {
            continue;
        };
        for member in &group.files {
            if member.as_path() != primary {
                map.insert(member.clone(), primary.to_path_buf());
            }
        }
    }
    map
}

#[derive(Default)]
struct RoleBuckets {
    jpeg: BTreeSet<PathBuf>,
    raw: BTreeSet<PathBuf>,
    psd: BTreeSet<PathBuf>,
    clip: BTreeSet<PathBuf>,
}

impl RoleBuckets {
    fn insert(&mut self, role: PairedFormat, path: PathBuf) {
        match role {
            PairedFormat::Jpeg => {
                self.jpeg.insert(path);
            }
            PairedFormat::Raw => {
                self.raw.insert(path);
            }
            PairedFormat::Psd => {
                self.psd.insert(path);
            }
            PairedFormat::Clip => {
                self.clip.insert(path);
            }
        }
    }
}

/// Group candidate paths into same-directory, same-stem RAW+JPEG and PSD+CLIP pairs.
///
/// A group is emitted only when both roles of a pair are present: RAW needs at
/// least one JPEG, and PSD needs at least one CLIP. Isolated RAW, JPEG, PSD, or
/// CLIP files produce no group (callers keep ordinary visible files themselves).
/// Multiple files per role are all collected and deduplicated, `.psb` and unknown
/// extensions are ignored, and the output is sorted by directory, stem, then kind.
/// Within `files`, role order is JPEG before RAW and PSD before CLIP, with paths
/// sorted lexicographically inside each role.
pub fn group_paired_files(paths: &[PathBuf]) -> Vec<PairedGroup> {
    let mut buckets: BTreeMap<(PathBuf, String), RoleBuckets> = BTreeMap::new();
    for path in paths {
        if ends_with_separator(path) {
            continue;
        }
        let Some(role) = classify_paired_format(path) else {
            continue;
        };
        let Some(stem) = path.file_stem() else {
            continue;
        };
        let stem = stem.to_string_lossy().to_ascii_lowercase();
        if stem.is_empty() {
            continue;
        }
        let directory = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
        buckets
            .entry((directory, stem))
            .or_default()
            .insert(role, path.clone());
    }

    let mut groups = Vec::new();
    for ((directory, stem), roles) in buckets {
        let RoleBuckets {
            jpeg,
            raw,
            psd,
            clip,
        } = roles;
        if !jpeg.is_empty() && !raw.is_empty() {
            let mut files = Vec::with_capacity(jpeg.len() + raw.len());
            files.extend(jpeg);
            files.extend(raw);
            groups.push(PairedGroup {
                kind: PairedGroupKind::RawAndJpeg,
                directory: directory.clone(),
                stem: stem.clone(),
                files,
            });
        }
        if !psd.is_empty() && !clip.is_empty() {
            let mut files = Vec::with_capacity(psd.len() + clip.len());
            files.extend(psd);
            files.extend(clip);
            groups.push(PairedGroup {
                kind: PairedGroupKind::PsdAndClip,
                directory,
                stem,
                files,
            });
        }
    }
    groups
}

/// Collapse paired RAW+JPEG companion files from `paths`, keeping only each group's primary
/// image in relative order and remapping `selected` if it referred to a hidden companion.
///
/// Only [`PairedGroupKind::RawAndJpeg`] groups participate in list collapsing (`.clip` is
/// never a decodable [`crate::FormatKind`] and is left untouched). Isolated RAW/JPEG files and
/// cross-directory same-stem files are never hidden. When `selected` is `None` or not found,
/// returns `Some(0)` if the collapsed list is non-empty, or `None` if it is empty.
pub fn collapse_paired_files(
    paths: &[PathBuf],
    selected: Option<&Path>,
    preference: GroupingPreference,
) -> (Vec<PathBuf>, Option<usize>) {
    if paths.is_empty() {
        return (Vec::new(), None);
    }
    let groups = group_paired_files(paths);
    let mut hidden: HashSet<&Path> = HashSet::new();
    let mut hidden_to_primary: HashMap<&Path, &Path> = HashMap::new();
    for group in &groups {
        if group.kind != PairedGroupKind::RawAndJpeg {
            continue;
        }
        let Some(primary) = group.primary_path(preference) else {
            continue;
        };
        for member in &group.files {
            if member.as_path() != primary {
                hidden.insert(member.as_path());
                hidden_to_primary.insert(member.as_path(), primary);
            }
        }
    }
    let collapsed: Vec<PathBuf> = paths
        .iter()
        .filter(|path| !hidden.contains(path.as_path()))
        .cloned()
        .collect();
    if collapsed.is_empty() {
        return (collapsed, None);
    }
    let index = selected
        .and_then(|sel| {
            let target: &Path = hidden_to_primary.get(sel).copied().unwrap_or(sel);
            collapsed.iter().position(|path| path.as_path() == target)
        })
        .unwrap_or(0);
    (collapsed, Some(index))
}

/// Files affected by an operation (delete, rename, copy, or move) on a target path.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LinkedOperationImpact {
    /// Group kind when the target belongs to a paired group.
    pub group_kind: Option<PairedGroupKind>,
    /// Paths that must be confirmed and operated on together. The primary display
    /// file is first for grouped targets; remaining members follow in path order.
    pub affected_paths: Vec<PathBuf>,
}

impl LinkedOperationImpact {
    /// File names of the affected paths in `affected_paths` order.
    pub fn file_names(&self) -> Vec<String> {
        file_names_of(&self.affected_paths)
    }

    /// Number of affected paths.
    pub fn len(&self) -> usize {
        self.affected_paths.len()
    }

    /// Whether no affected paths are recorded.
    pub fn is_empty(&self) -> bool {
        self.affected_paths.is_empty()
    }
}

/// Plan the linked-operation impact of acting on `target`.
///
/// If `target` is a member of a paired group found in `paths`, every member of
/// that group is returned regardless of which member `target` is: the
/// preference-selected primary comes first, followed by the remaining members
/// sorted by path. Otherwise `group_kind` is `None` and `affected_paths` contains
/// only `target`, even when `target` does not appear in `paths`.
pub fn linked_operation_impact(
    paths: &[PathBuf],
    target: &Path,
    preference: GroupingPreference,
) -> LinkedOperationImpact {
    let group = group_paired_files(paths)
        .into_iter()
        .find(|group| group.contains(target));
    match group {
        Some(group) => {
            let mut affected_paths = Vec::with_capacity(group.files.len());
            if let Some(primary) = group.primary_path(preference) {
                affected_paths.push(primary.to_path_buf());
            }
            affected_paths.extend(group.companion_paths(preference));
            LinkedOperationImpact {
                group_kind: Some(group.kind),
                affected_paths,
            }
        }
        None => LinkedOperationImpact {
            group_kind: None,
            affected_paths: vec![target.to_path_buf()],
        },
    }
}
