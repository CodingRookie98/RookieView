// SPDX-License-Identifier: GPL-3.0-only
//! Shared UI chrome/dialog state and action vocabulary bridging `chrome`, `modes`, `dialogs`,
//! and [`crate::ViewerShell`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rv_core::{Command, LoadState, UpdateInfo, UpdateNotes, ViewSnapshot};

use crate::delete_flow::DeleteDialog;
use crate::shell::ThumbnailFrame;

/// Top-bar dropdown / side panel currently open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopPanelKind {
    Bookmarks,
    GroupSort,
    Zoom,
    Image,
    Slideshow,
    CopyToFolder,
}

/// Modal dialog currently open over the viewer canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiModalKind {
    #[default]
    None,
    FileNavigator,
    About,
    Settings,
    Update,
    WhatsNew,
    DeleteConfirm,
    MetaInformation,
}

/// Categories shown in the left navigation rail of the Settings dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum SettingsSection {
    #[default]
    General,
    ViewInput,
    PhotoFolders,
    Updates,
    Diagnostics,
}

/// Display layout inside the `Enter` file navigator dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileNavViewMode {
    #[default]
    List,
    Grid,
}

/// Pure UI interaction state owned by [`crate::ViewerShell`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShellUiState {
    pub hover_bar_hovered: bool,
    pub bottom_zone_hovered: bool,
    pub top_zone_hovered: bool,
    pub hover_bar_grace_active: bool,
    pub hover_generation: u64,
    pub active_top_panel: Option<TopPanelKind>,
    pub active_modal: UiModalKind,
    pub file_nav_view: FileNavViewMode,
    pub file_nav_selected: usize,
    pub toast_message: Option<String>,
    pub toast_generation: u64,
    pub hdr_preview_checked: bool,
    /// Whether the user is currently dragging the bottom scrubber track.
    pub scrubber_dragging: bool,
    /// Last list index dispatched by the active scrubber drag (de-duplicates jumps).
    pub scrubber_last_index: Option<usize>,
    /// Currently selected Settings dialog category.
    pub settings_section: SettingsSection,
    /// Whether the advanced update-manifest URL row is expanded.
    pub show_update_advanced: bool,
    /// Latest known update payload, retained across download/apply state transitions.
    pub update_info: Option<UpdateInfo>,
    /// Embedded bilingual notes for the post-upgrade What's New dialog/banner.
    pub whats_new_notes: Option<UpdateNotes>,
    /// Whether the non-blocking post-upgrade What's New banner is visible.
    pub whats_new_banner_visible: bool,
    /// Pending deletion dialog details while `active_modal == UiModalKind::DeleteConfirm`.
    pub delete_dialog: Option<DeleteDialog>,
    /// Paired-file candidates (document list plus same-directory companions) when grouping is on.
    pub paired_candidates: Vec<PathBuf>,
    /// Document-list snapshot key used to avoid rescanning paired companions repeatedly.
    pub paired_candidates_key: Vec<PathBuf>,
    /// Whether the composition root injected a [`crate::shell::ThumbnailProvider`].
    pub thumbnail_pool_attached: bool,
    /// Ready thumbnail frames captured for the current filmstrip request window.
    pub thumbnail_frames: BTreeMap<PathBuf, ThumbnailFrame>,
    /// Paths whose thumbnail decode failed for the current filmstrip request window.
    pub thumbnail_failures: BTreeSet<PathBuf>,
}

impl ShellUiState {
    /// Whether the top title/menu chrome should be visible under the current state.
    pub fn is_top_bar_visible(&self, snap: &ViewSnapshot<'_>, is_fullscreen: bool) -> bool {
        if snap.hide_chrome {
            return false;
        }
        if !is_fullscreen {
            return true;
        }
        self.top_zone_hovered || self.active_top_panel.is_some()
    }

    /// Whether the 130px-zone bottom hover control bar should be visible.
    pub fn is_bottom_bar_visible(&self, snap: &ViewSnapshot<'_>, _is_fullscreen: bool) -> bool {
        if snap.hide_chrome {
            return false;
        }
        if matches!(snap.state, LoadState::Empty) && !snap.has_list {
            return false;
        }
        snap.lock_hover_bar
            || self.bottom_zone_hovered
            || self.hover_bar_hovered
            || self.hover_bar_grace_active
            || self.scrubber_dragging
    }
}

/// Unified semantic UI action emitted by `chrome`, `modes`, and `dialogs` components.
#[derive(Debug, Clone, PartialEq)]
pub enum UiAction {
    /// Dispatch a domain command into `ViewerSession`.
    Dispatch(Command),
    /// Rotate the active image by 180 degrees.
    Rotate180,
    /// Toggle or close a top-bar panel.
    ToggleTopPanel(TopPanelKind),
    /// Close any open top-bar panel.
    CloseTopPanel,
    /// Open a modal dialog (`FileNavigator` / `About`).
    OpenModal(UiModalKind),
    /// Close the currently active modal dialog.
    CloseModal,
    /// Switch list vs grid display mode inside the file navigator dialog.
    SetFileNavView(FileNavViewMode),
    /// Highlight an index in the file navigator dialog without jumping yet.
    SelectFileNavIndex(usize),
    /// Jump to the currently highlighted file navigator index and close the modal.
    ConfirmFileNavJump,
    /// Copy formatted EXIF/file metadata text to the system clipboard.
    CopyExifToClipboard,
    /// Copy the complete Meta Information modal contents to the system clipboard.
    CopyMetaInfoToClipboard,
    /// Copy current image file path to the system clipboard.
    CopyImagePathToClipboard,
    /// Reveal the current image file in the OS file explorer.
    RevealInExplorer,
    /// Open the current image in the OS default external editor/viewer.
    OpenExternalEditor,
    /// Surface a status toast (e.g. for actions reserved for future milestones).
    ShowToast(String),
    /// Minimize the current window.
    MinimizeWindow,
    /// Maximize or restore the current window.
    ToggleWindowMaximize,
    /// Begin interactive window drag from the custom titlebar.
    StartWindowDrag,
    /// Toggle the HDR preview indicator item in the top menu.
    ToggleHdrPreview,
    /// Open a release notes / update URL in the system browser.
    OpenReleaseUrl(String),
    /// Open the current image's GPS coordinates in an external map service.
    OpenMap { lat: f64, lon: f64 },
    /// Open a local directory in the OS file manager.
    OpenDirectory(PathBuf),
    /// Select a Settings category in the left navigation rail.
    SetSettingsSection(SettingsSection),
    /// Expand or collapse the advanced update manifest URL row.
    ToggleUpdateAdvanced,
    /// Prompt for a directory and append it to `photo_folders`.
    PickPhotoFolder,
    /// Dismiss the post-upgrade What's New modal or banner.
    DismissWhatsNew,
    /// Confirm the active delete dialog (or choose "Delete Permanently" after TrashUnsupported).
    ConfirmDelete,
    /// Toggle the "Don't ask again" checkbox in the Recycle Bin confirmation dialog.
    ToggleDeleteDontAskAgain,
}
