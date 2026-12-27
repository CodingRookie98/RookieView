// SPDX-License-Identifier: GPL-3.0-only
//! Reading layout modes, fit policies, directory sort orders, OSD hints, and bookmarks.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::color::ColorManagementMode;
use crate::navigation::natural_cmp;
use crate::ports::DateTakenProvider;
use crate::slideshow::SlideshowTransition;

/// Page layout mode for single or spread viewing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadingMode {
    #[default]
    Single,
    DualLtr {
        cover_separate: bool,
    },
    DualRtl {
        cover_separate: bool,
    },
}

/// Viewport fit policy when opening or resizing images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FitPolicy {
    #[default]
    FitWindow,
    FitWidth,
    FitHeight,
    ActualSize,
    Free,
}

/// Sort order applied when collecting images in a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    NameAsc,
    NameDesc,
    ModifiedAsc,
    ModifiedDesc,
    SizeAsc,
    SizeDesc,
    TypeAsc,
    TypeDesc,
    TakenAsc,
    TakenDesc,
    CreatedAsc,
    CreatedDesc,
}

/// Non-intrusive on-screen display hints surfaced to the UI layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsdHint {
    BoundaryFirst,
    BoundaryLast,
    ZoomPercent(u32),
    ReadingModeChanged(ReadingMode),
    SlideshowStarted(u8),
    SlideshowStopped,
    CopiedToFolder(PathBuf),
    /// Active ICC color-management mode after a `Ctrl+Shift+I` cycle.
    ColorManagementModeChanged(ColorManagementMode),
    /// Whether `Ctrl+K` page-change zoom-level locking is now enabled.
    FixZoomLevelChanged(bool),
    /// Whether slideshow repeat is now enabled.
    SlideshowRepeatChanged(bool),
    /// Whether slideshow shuffle is now enabled.
    SlideshowShuffleChanged(bool),
    /// Active slideshow transition effect after a panel or shortcut change.
    SlideshowTransitionChanged(SlideshowTransition),
}

/// User-saved bookmark entry pointing to an image file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkEntry {
    pub path: PathBuf,
    pub label: Option<String>,
    pub added_unix_secs: u64,
}

/// Preloaded path plus the metadata keys needed by a [`SortOrder`] comparison.
#[derive(Debug)]
pub(crate) struct SortEntry {
    pub(crate) path: PathBuf,
    pub(crate) size: u64,
    pub(crate) modified: SystemTime,
    pub(crate) taken: Option<i64>,
    pub(crate) created: Option<SystemTime>,
}

impl SortEntry {
    pub(crate) fn load(
        path: PathBuf,
        order: SortOrder,
        provider: Option<&dyn DateTakenProvider>,
    ) -> Self {
        let needs_fs = matches!(
            order,
            SortOrder::ModifiedAsc
                | SortOrder::ModifiedDesc
                | SortOrder::SizeAsc
                | SortOrder::SizeDesc
                | SortOrder::CreatedAsc
                | SortOrder::CreatedDesc
        );
        let (size, modified, created) = if needs_fs {
            read_sort_metadata(&path)
        } else {
            (0, UNIX_EPOCH, None)
        };
        let taken = if matches!(order, SortOrder::TakenAsc | SortOrder::TakenDesc) {
            provider.and_then(|provider| provider.taken_key(&path))
        } else {
            None
        };
        Self {
            path,
            size,
            modified,
            taken,
            created,
        }
    }
}

fn read_sort_metadata(path: &Path) -> (u64, SystemTime, Option<SystemTime>) {
    match fs::metadata(path) {
        Ok(meta) => {
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            let created = meta.created().or_else(|_| meta.modified()).ok();
            (meta.len(), modified, created)
        }
        Err(_) => (0, UNIX_EPOCH, None),
    }
}

fn compare_path_names(left: &Path, right: &Path) -> Ordering {
    let left_name = left
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let right_name = right
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    natural_cmp(&left_name, &right_name).then_with(|| left.cmp(right))
}

fn lower_extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn compare_optional_keys<K: Ord>(
    left: Option<&K>,
    right: Option<&K>,
    descending: bool,
) -> Ordering {
    match (left, right) {
        (Some(left_key), Some(right_key)) => {
            let ordering = left_key.cmp(right_key);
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

pub(crate) fn compare_sort_entries(
    left: &SortEntry,
    right: &SortEntry,
    order: SortOrder,
) -> Ordering {
    match order {
        SortOrder::NameAsc => compare_path_names(&left.path, &right.path),
        SortOrder::NameDesc => compare_path_names(&right.path, &left.path),
        SortOrder::ModifiedAsc => left
            .modified
            .cmp(&right.modified)
            .then_with(|| compare_path_names(&left.path, &right.path)),
        SortOrder::ModifiedDesc => right
            .modified
            .cmp(&left.modified)
            .then_with(|| compare_path_names(&left.path, &right.path)),
        SortOrder::SizeAsc => left
            .size
            .cmp(&right.size)
            .then_with(|| compare_path_names(&left.path, &right.path)),
        SortOrder::SizeDesc => right
            .size
            .cmp(&left.size)
            .then_with(|| compare_path_names(&left.path, &right.path)),
        SortOrder::TypeAsc => lower_extension(&left.path)
            .cmp(&lower_extension(&right.path))
            .then_with(|| compare_path_names(&left.path, &right.path)),
        SortOrder::TypeDesc => lower_extension(&right.path)
            .cmp(&lower_extension(&left.path))
            .then_with(|| compare_path_names(&left.path, &right.path)),
        SortOrder::TakenAsc => {
            compare_optional_keys(left.taken.as_ref(), right.taken.as_ref(), false)
                .then_with(|| compare_path_names(&left.path, &right.path))
        }
        SortOrder::TakenDesc => {
            compare_optional_keys(left.taken.as_ref(), right.taken.as_ref(), true)
                .then_with(|| compare_path_names(&left.path, &right.path))
        }
        SortOrder::CreatedAsc => {
            compare_optional_keys(left.created.as_ref(), right.created.as_ref(), false)
                .then_with(|| compare_path_names(&left.path, &right.path))
        }
        SortOrder::CreatedDesc => {
            compare_optional_keys(left.created.as_ref(), right.created.as_ref(), true)
                .then_with(|| compare_path_names(&left.path, &right.path))
        }
    }
}
