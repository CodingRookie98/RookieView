// SPDX-License-Identifier: GPL-3.0-only
//! Shared UI chrome/dialog state and action vocabulary bridging `chrome`, `modes`, `dialogs`,
//! and [`crate::ViewerShell`].

use std::path::PathBuf;

use rv_core::{Command, LoadState, ViewSnapshot};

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
}
