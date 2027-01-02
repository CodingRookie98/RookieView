// SPDX-License-Identifier: GPL-3.0-only
//! Reading layout modes, fit policies, directory sort orders, OSD hints, and bookmarks.

use std::path::PathBuf;

use crate::color::ColorManagementMode;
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
