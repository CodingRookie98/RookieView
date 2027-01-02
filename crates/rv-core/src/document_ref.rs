// SPDX-License-Identifier: GPL-3.0-only
//! Typed document identity, archive safety contracts, and natural-sort metadata contracts.
//!
//! `rv-core` remains pure `std`: this module only defines data contracts and pure comparisons.
//! Archive decoding and filesystem access live in `rv-archive` / adapter crates.

use std::cmp::Ordering;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::FormatKind;
use crate::natural_sort::natural_cmp;

/// Supported archive container formats recognized by RookieView.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    Rar,
}

impl ArchiveFormat {
    /// Identify the declared archive format from a path's extension (case-insensitive).
    ///
    /// Recognizes `.zip` / `.cbz`, `.7z` / `.cb7`, `.tar`, composite `.tar.gz` and `.tgz`,
    /// and `.rar` / `.cbr`. Plain `.gz` is intentionally not an archive.
    pub fn from_path(path: &Path) -> Option<Self> {
        let file_name = path.file_name()?.to_string_lossy();
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".tar.gz") {
            return Some(Self::TarGz);
        }
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        match ext.as_str() {
            "zip" | "cbz" => Some(Self::Zip),
            "7z" | "cb7" => Some(Self::SevenZ),
            "tar" => Some(Self::Tar),
            "tgz" => Some(Self::TarGz),
            "rar" | "cbr" => Some(Self::Rar),
            _ => None,
        }
    }

    /// Whether RookieView ships a built-in pure-Rust decoder for this format.
    pub const fn is_native_builtin(self) -> bool {
        !matches!(self, Self::Rar)
    }
}

/// Stable integer record id of one archive entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ArchiveEntryId(pub u64);

/// Metadata record for one archive entry, independent of decoded pixel content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntryRef {
    pub id: ArchiveEntryId,
    pub raw_name: Vec<u8>,
    pub display_name: String,
    pub logical_parent: String,
    pub format: Option<FormatKind>,
    pub archive_format: Option<ArchiveFormat>,
    pub size: Option<u64>,
    pub modified_unix_secs: Option<i64>,
    pub is_encrypted: bool,
}

/// Typed identity of a document: either a real disk file or a member inside an archive chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentRef {
    Disk(PathBuf),
    ArchiveMember {
        archive_path: PathBuf,
        nested_chain: Vec<ArchiveEntryId>,
        entry_id: ArchiveEntryId,
        raw_name: Vec<u8>,
        display_name: String,
        logical_parent: String,
        archive_format: ArchiveFormat,
        size_hint: Option<u64>,
        modified_unix_secs: Option<i64>,
        is_encrypted: bool,
    },
}

/// Hashable cache identity for a [`DocumentRef`].
///
/// Archive members are keyed by container path, nesting chain, and entry id; the lossy display
/// name never participates.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DocumentRefKey {
    Disk(PathBuf),
    ArchiveMember {
        archive_path: PathBuf,
        nested_chain: Vec<ArchiveEntryId>,
        entry_id: ArchiveEntryId,
    },
}

impl DocumentRef {
    /// Return the host filesystem path only for [`DocumentRef::Disk`].
    ///
    /// Archive members never masquerade as host paths; they return `None`.
    pub fn as_disk_path(&self) -> Option<&Path> {
        match self {
            Self::Disk(path) => Some(path.as_path()),
            Self::ArchiveMember { .. } => None,
        }
    }

    /// Whether this document is a member inside an archive.
    pub const fn is_archive_member(&self) -> bool {
        matches!(self, Self::ArchiveMember { .. })
    }

    /// Path of the outermost archive container (or the disk path itself for disk documents).
    pub fn container_path(&self) -> &Path {
        match self {
            Self::Disk(path) => path.as_path(),
            Self::ArchiveMember { archive_path, .. } => archive_path.as_path(),
        }
    }

    /// Leaf display name.
    pub fn display_name(&self) -> &str {
        match self {
            Self::Disk(path) => path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default(),
            Self::ArchiveMember { display_name, .. } => display_name.as_str(),
        }
    }

    /// Human-readable title path using `›` between logical segments.
    pub fn display_title_path(&self) -> String {
        match self {
            Self::Disk(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Self::ArchiveMember {
                archive_path,
                logical_parent,
                display_name,
                ..
            } => {
                let container = archive_path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if logical_parent.is_empty() {
                    format!("{container} \u{203a} {display_name}")
                } else {
                    format!("{container} \u{203a} {logical_parent} \u{203a} {display_name}")
                }
            }
        }
    }

    /// Declared image format, derived only from the leaf display name for archive members.
    pub fn format_kind(&self) -> Option<FormatKind> {
        match self {
            Self::Disk(path) => FormatKind::from_path(path),
            Self::ArchiveMember { display_name, .. } => {
                FormatKind::from_path(Path::new(display_name))
            }
        }
    }

    /// Structured identity key for caches, deduplication, and decode fencing.
    pub fn cache_key(&self) -> DocumentRefKey {
        match self {
            Self::Disk(path) => DocumentRefKey::Disk(path.clone()),
            Self::ArchiveMember {
                archive_path,
                nested_chain,
                entry_id,
                ..
            } => DocumentRefKey::ArchiveMember {
                archive_path: archive_path.clone(),
                nested_chain: nested_chain.clone(),
                entry_id: *entry_id,
            },
        }
    }
}

/// Archive safety and resource limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveLimits {
    pub max_member_bytes: u64,
    pub max_total_session_bytes: u64,
    pub max_entries: usize,
    pub max_nesting_depth: u8,
    pub max_name_bytes: usize,
    pub max_metadata_bytes: usize,
    pub max_compression_ratio: u64,
    pub max_solid_cache_bytes: u64,
    pub external_timeout_ms: u64,
    pub external_max_stderr_bytes: usize,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_member_bytes: 64 * 1024 * 1024,
            max_total_session_bytes: 512 * 1024 * 1024,
            max_entries: 20_000,
            max_nesting_depth: 3,
            max_name_bytes: 4_096,
            max_metadata_bytes: 16 * 1024 * 1024,
            max_compression_ratio: 200,
            max_solid_cache_bytes: 128 * 1024 * 1024,
            external_timeout_ms: 15_000,
            external_max_stderr_bytes: 64 * 1024,
        }
    }
}

/// Structured archive failure taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArchiveErrorKind {
    PasswordRequired,
    WrongPassword,
    EncryptedHeader,
    NestingLimitExceeded,
    BombOrQuotaExceeded,
    UnsafeEntryPath,
    ExternalToolMissing,
    ExternalToolTooOld,
    UnsupportedCompression,
    MultiVolumeUnsupported,
    Corrupt,
}

/// Which password layer a prompt belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PasswordScope {
    pub layer_depth: u8,
    pub header_only: bool,
    pub entry_id: Option<ArchiveEntryId>,
}

/// Password prompt state machine value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PasswordPromptState {
    #[default]
    Unknown,
    Required,
    Submitting,
    Rejected,
    Accepted,
    Cancelled,
}

/// Secret archive password buffer with redacted `Debug` formatting and zeroization on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct ArchivePassword(Vec<u8>);

impl ArchivePassword {
    /// Construct from raw password bytes.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Borrow raw password bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Consume the password and return its owned byte buffer.
    ///
    /// Uses [`std::mem::take`] to move the buffer out and leaves the wrapper's buffer empty;
    /// the returned `Vec<u8>` is no longer zeroized on drop.
    pub fn into_bytes(mut self) -> Vec<u8> {
        std::mem::take(&mut self.0)
    }
}

impl fmt::Debug for ArchivePassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ArchivePassword([REDACTED])")
    }
}

impl Drop for ArchivePassword {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// Natural-collation mode for name sorting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NaturalSortMode {
    Unicode,
    #[default]
    ExplorerLogical,
}

/// How archives and folders are grouped in the listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ArchiveGroupMode {
    Mixed,
    #[default]
    FoldersAndArchivesFirst,
    ArchiveGrouping,
}

/// Pure-`std` metadata snapshot used by sort comparisons.
///
/// Archive members carry header metadata here; comparisons never fall back to `fs::metadata`
/// (which would fabricate `0` bytes and `UNIX_EPOCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortKeyMeta {
    pub size: Option<u64>,
    pub modified_unix_secs: Option<i64>,
    pub created_unix_secs: Option<i64>,
    pub taken_unix_secs: Option<i64>,
    pub is_archive_member: bool,
}

/// Injectable natural string collation seam.
pub trait NaturalComparator: std::fmt::Debug + Send + Sync {
    /// Compare two names under the active collation policy.
    fn compare(&self, left: &str, right: &str, mode: NaturalSortMode) -> Ordering;
}

/// Pure-`std` default natural comparator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnicodeNaturalComparator;

impl NaturalComparator for UnicodeNaturalComparator {
    fn compare(&self, left: &str, right: &str, mode: NaturalSortMode) -> Ordering {
        match mode {
            NaturalSortMode::Unicode | NaturalSortMode::ExplorerLogical => natural_cmp(left, right),
        }
    }
}

/// Compare two names using the supplied comparator implementation.
pub fn compare_with_natural_mode(
    left: &str,
    right: &str,
    mode: NaturalSortMode,
    comparator: &dyn NaturalComparator,
) -> Ordering {
    comparator.compare(left, right, mode)
}

/// Compare two already-loaded sort metadata records.
///
/// Deliberately uses only the supplied metadata; archive members are never resolved against
/// the host filesystem and missing values remain explicit `None` (never fabricated `0` or
/// `UNIX_EPOCH`).
pub fn compare_sort_meta(
    left: &SortKeyMeta,
    right: &SortKeyMeta,
    order: crate::SortOrder,
    left_name: &str,
    right_name: &str,
    mode: NaturalSortMode,
    comparator: &dyn NaturalComparator,
) -> Ordering {
    use crate::SortOrder;
    let tie = || compare_with_natural_mode(left_name, right_name, mode, comparator);
    match order {
        SortOrder::NameAsc => tie(),
        SortOrder::NameDesc => tie().reverse(),
        SortOrder::SizeAsc => compare_optional_ord(left.size, right.size, false).then_with(tie),
        SortOrder::SizeDesc => compare_optional_ord(left.size, right.size, true).then_with(tie),
        SortOrder::ModifiedAsc => {
            compare_optional_ord(left.modified_unix_secs, right.modified_unix_secs, false)
                .then_with(tie)
        }
        SortOrder::ModifiedDesc => {
            compare_optional_ord(left.modified_unix_secs, right.modified_unix_secs, true)
                .then_with(tie)
        }
        SortOrder::CreatedAsc => {
            compare_optional_ord(left.created_unix_secs, right.created_unix_secs, false)
                .then_with(tie)
        }
        SortOrder::CreatedDesc => {
            compare_optional_ord(left.created_unix_secs, right.created_unix_secs, true)
                .then_with(tie)
        }
        SortOrder::TakenAsc => {
            compare_optional_ord(left.taken_unix_secs, right.taken_unix_secs, false).then_with(tie)
        }
        SortOrder::TakenDesc => {
            compare_optional_ord(left.taken_unix_secs, right.taken_unix_secs, true).then_with(tie)
        }
        SortOrder::TypeAsc => compare_type(left_name, right_name, false).then_with(tie),
        SortOrder::TypeDesc => compare_type(left_name, right_name, true).then_with(tie),
    }
}

fn compare_optional_ord<T: Ord>(left: Option<T>, right: Option<T>, descending: bool) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => {
            let ordering = left.cmp(&right);
            if descending {
                ordering.reverse()
            } else {
                ordering
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn compare_type(left_name: &str, right_name: &str, descending: bool) -> Ordering {
    let left_ext = Path::new(left_name)
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let right_ext = Path::new(right_name)
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if descending {
        right_ext.cmp(&left_ext)
    } else {
        left_ext.cmp(&right_ext)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arch_member(
        archive: &str,
        chain: Vec<u64>,
        id: u64,
        display_name: &str,
        logical_parent: &str,
    ) -> DocumentRef {
        DocumentRef::ArchiveMember {
            archive_path: PathBuf::from(archive),
            nested_chain: chain.into_iter().map(ArchiveEntryId).collect(),
            entry_id: ArchiveEntryId(id),
            raw_name: display_name.as_bytes().to_vec(),
            display_name: display_name.to_owned(),
            logical_parent: logical_parent.to_owned(),
            archive_format: ArchiveFormat::Zip,
            size_hint: Some(123),
            modified_unix_secs: Some(1_700_000_000),
            is_encrypted: false,
        }
    }

    #[test]
    fn archive_format_from_path_recognizes_all_and_excludes_plain_gz() {
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.zip")),
            Some(ArchiveFormat::Zip)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.CBZ")),
            Some(ArchiveFormat::Zip)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.7z")),
            Some(ArchiveFormat::SevenZ)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.CB7")),
            Some(ArchiveFormat::SevenZ)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.tar")),
            Some(ArchiveFormat::Tar)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.tar.gz")),
            Some(ArchiveFormat::TarGz)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.TGZ")),
            Some(ArchiveFormat::TarGz)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.rar")),
            Some(ArchiveFormat::Rar)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("a.cbr")),
            Some(ArchiveFormat::Rar)
        );
        assert_eq!(ArchiveFormat::from_path(Path::new("a.gz")), None);
        assert_eq!(ArchiveFormat::from_path(Path::new("a.jpg")), None);
    }

    #[test]
    fn archive_format_native_builtin_excludes_rar_only() {
        for format in [
            ArchiveFormat::Zip,
            ArchiveFormat::SevenZ,
            ArchiveFormat::Tar,
            ArchiveFormat::TarGz,
        ] {
            assert!(format.is_native_builtin(), "{format:?} should be native");
        }
        assert!(!ArchiveFormat::Rar.is_native_builtin());
    }

    #[test]
    fn document_ref_cache_key_distinguishes_same_display_name_by_entry_id() {
        let a = arch_member("book.cbz", vec![1], 10, "001.jpg", "chapter1");
        let b = arch_member("book.cbz", vec![1], 11, "001.jpg", "chapter1");
        assert_ne!(a.cache_key(), b.cache_key());
        assert_eq!(a.cache_key(), a.cache_key());
        assert_ne!(a, b);
    }

    #[test]
    fn document_ref_display_title_path_uses_chevron_separator() {
        let member = arch_member("book.cbz", vec![1, 2], 7, "page.png", "ch1");
        assert_eq!(
            member.display_title_path(),
            "book.cbz \u{203a} ch1 \u{203a} page.png"
        );
        let disk = DocumentRef::Disk(PathBuf::from("folder/photo.jpg"));
        assert_eq!(disk.display_title_path(), "photo.jpg");
    }

    #[test]
    fn document_ref_archive_member_never_returns_disk_path() {
        let member = arch_member("book.cbz", vec![1], 3, "001.jpg", "");
        assert!(member.as_disk_path().is_none());
        assert!(member.is_archive_member());
        assert_eq!(member.format_kind(), Some(FormatKind::Jpeg));
        let disk = DocumentRef::Disk(PathBuf::from("a/b.jpg"));
        assert_eq!(disk.as_disk_path(), Some(Path::new("a/b.jpg")));
        assert!(!disk.is_archive_member());
    }

    #[test]
    fn archive_password_debug_is_redacted() {
        let password = ArchivePassword::new(b"super-secret".to_vec());
        let debug = format!("{password:?}");
        assert_eq!(debug, "ArchivePassword([REDACTED])");
        assert!(!debug.contains("super-secret"));
    }

    #[test]
    fn archive_limits_match_adr_defaults() {
        let limits = ArchiveLimits::default();
        assert_eq!(limits.max_member_bytes, 64 * 1024 * 1024);
        assert_eq!(limits.max_total_session_bytes, 512 * 1024 * 1024);
        assert_eq!(limits.max_entries, 20_000);
        assert_eq!(limits.max_nesting_depth, 3);
        assert_eq!(limits.max_name_bytes, 4_096);
        assert_eq!(limits.max_metadata_bytes, 16 * 1024 * 1024);
        assert_eq!(limits.max_compression_ratio, 200);
        assert_eq!(limits.max_solid_cache_bytes, 128 * 1024 * 1024);
        assert_eq!(limits.external_timeout_ms, 15_000);
        assert_eq!(limits.external_max_stderr_bytes, 64 * 1024);
    }

    #[test]
    fn archive_member_sort_uses_header_metadata_not_zero_or_unix_epoch() {
        let comparator = UnicodeNaturalComparator;
        let left = SortKeyMeta {
            size: None,
            modified_unix_secs: None,
            created_unix_secs: None,
            taken_unix_secs: None,
            is_archive_member: true,
        };
        let right = SortKeyMeta {
            size: Some(500),
            modified_unix_secs: Some(1_700_000_500),
            created_unix_secs: None,
            taken_unix_secs: None,
            is_archive_member: true,
        };
        // Missing header metadata is an explicit stable fallback that sorts after present
        // values in both directions; it never fabricates `0` or `UNIX_EPOCH`.
        assert_eq!(
            compare_sort_meta(
                &left,
                &right,
                crate::SortOrder::SizeAsc,
                "a.jpg",
                "b.jpg",
                NaturalSortMode::ExplorerLogical,
                &comparator
            ),
            Ordering::Greater
        );
        assert_eq!(
            compare_sort_meta(
                &left,
                &right,
                crate::SortOrder::ModifiedAsc,
                "a.jpg",
                "b.jpg",
                NaturalSortMode::ExplorerLogical,
                &comparator
            ),
            Ordering::Greater
        );
        assert_eq!(
            compare_sort_meta(
                &left,
                &right,
                crate::SortOrder::SizeDesc,
                "a.jpg",
                "b.jpg",
                NaturalSortMode::ExplorerLogical,
                &comparator
            ),
            Ordering::Greater
        );
        // Present header values compare against each other, not against fabricated zero/epoch.
        let smaller = SortKeyMeta {
            size: Some(10),
            modified_unix_secs: Some(1_700_000_010),
            ..left
        };
        let larger = SortKeyMeta {
            size: Some(50),
            modified_unix_secs: Some(1_700_000_050),
            ..right
        };
        assert_eq!(
            compare_sort_meta(
                &smaller,
                &larger,
                crate::SortOrder::SizeAsc,
                "a.jpg",
                "b.jpg",
                NaturalSortMode::ExplorerLogical,
                &comparator
            ),
            Ordering::Less
        );
        assert_eq!(
            compare_sort_meta(
                &smaller,
                &larger,
                crate::SortOrder::SizeDesc,
                "a.jpg",
                "b.jpg",
                NaturalSortMode::ExplorerLogical,
                &comparator
            ),
            Ordering::Greater
        );
    }
}
