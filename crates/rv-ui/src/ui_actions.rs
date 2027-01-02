// SPDX-License-Identifier: GPL-3.0-only
//! Shared UI chrome/dialog state and action vocabulary bridging `chrome`, `modes`, `dialogs`,
//! and [`crate::ViewerShell`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use rv_core::{Command, HdrDisplayCapabilities, LoadState, UpdateInfo, UpdateNotes, ViewSnapshot};

use crate::delete_flow::DeleteDialog;
use crate::dialogs::group_labels::PairedIndex;
use crate::rename_flow::RenameDialog;
use crate::shell::ThumbnailFrame;

/// Top-bar dropdown / side panel currently open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopPanelKind {
    Bookmarks,
    GroupSort,
    Zoom,
    Hdr,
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
    Rename,
    ArchivePassword,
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
    /// Latest read-only monitor HDR capability snapshot reported by the presenter.
    pub hdr_display_caps: HdrDisplayCapabilities,
    /// Whether the responsive top-menubar overflow (`...`) dropdown is open.
    pub menu_overflow_open: bool,
    /// Whether the responsive bottom hover-bar overflow (`...`) popover is open.
    pub hover_bar_overflow_open: bool,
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
    /// Pending F2 rename modal state while `active_modal == UiModalKind::Rename`.
    pub rename_dialog: Option<RenameDialog>,
    /// Session-only archive state (secrets never persisted to `AppConfig`).
    pub archive: crate::archive_flow::ArchiveUiState,
    /// Language-independent paired-file lookup index for the current directories.
    pub paired_index: PairedIndex,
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
        if snap.chrome.hide_chrome {
            return false;
        }
        if !is_fullscreen {
            return true;
        }
        self.top_zone_hovered || self.active_top_panel.is_some() || self.menu_overflow_open
    }

    /// Whether the 130px-zone bottom hover control bar should be visible.
    pub fn is_bottom_bar_visible(&self, snap: &ViewSnapshot<'_>, _is_fullscreen: bool) -> bool {
        if snap.chrome.hide_chrome {
            return false;
        }
        if matches!(snap.state, LoadState::Empty) && !snap.document.has_list {
            return false;
        }
        snap.chrome.lock_hover_bar
            || self.bottom_zone_hovered
            || self.hover_bar_hovered
            || self.hover_bar_grace_active
            || self.scrubber_dragging
            || self.hover_bar_overflow_open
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
    /// Toggle the responsive top-menubar overflow (`...`) dropdown.
    ToggleMenuOverflow,
    /// Toggle the responsive bottom hover-bar overflow (`...`) popover.
    ToggleHoverBarOverflow,
    /// Close any open menubar or hover-bar overflow menu.
    CloseOverflowMenus,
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
    /// Copy the current full-resolution transformed/processed image to the system clipboard.
    CopyImageToClipboard,
    /// Paste an image or copied file path(s) from the system clipboard.
    PasteFromClipboard,
    /// Prompt for a destination and save the currently visible viewport image.
    SaveVisibleImage,
    /// Confirm the active rename dialog.
    ConfirmRename,
    /// Prompt for an external editor executable and persist it.
    PickExternalEditor,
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
    /// Submit the typed archive password for the active layer.
    SubmitArchivePassword,
    /// Cancel the archive password modal, wiping typed input.
    CancelArchivePassword,
    /// Cancel the active archive open/decode operation.
    CancelArchiveOperation,
    /// Retry the pending archive open with current session passwords.
    RetryArchiveOpen,
    /// Return from a nested archive to the outer archive layer.
    NavigateArchiveParent,
    /// Dismiss the quiet archive error panel (back to the previous state).
    DismissArchiveError,
    /// Open a nested archive entry id from the current listing.
    OpenNestedArchive(rv_core::ArchiveEntryId),
    /// Choose an external extractor executable for RAR/CBR.
    PickExternalArchiveTool,
    /// Clear the configured external extractor executable path.
    ClearExternalArchiveTool,
    /// Re-probe the external extractor (auto-detection) and refresh Settings status.
    RefreshExternalArchiveToolStatus,
}

/// How long a transient OSD hint stays visible before auto-dismiss (matches UI toasts).
pub(crate) const OSD_AUTO_DISMISS_DELAY: Duration = Duration::from_millis(2200);

/// Pure transition outcome for the generation-guarded OSD auto-dismiss timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OsdDismissTransition {
    /// Timer state already matches the hint state.
    Idle,
    /// Arm or refresh the dismiss timer for this wrapped generation.
    Arm(u64),
    /// The hint is gone; drop any pending timer and invalidate older generations.
    Cancel,
}

/// Arm or refresh the OSD auto-dismiss deadline for an explicit hint trigger.
pub(crate) fn arm_osd_dismiss(generation: &mut u64, armed: &mut bool) -> u64 {
    *generation = generation.wrapping_add(1);
    *armed = true;
    *generation
}

/// Reconcile the OSD timer with hint presence without extending an already armed deadline.
pub(crate) fn observe_osd_hint(
    generation: &mut u64,
    armed: &mut bool,
    hint_present: bool,
) -> OsdDismissTransition {
    match (hint_present, *armed) {
        (true, false) => OsdDismissTransition::Arm(arm_osd_dismiss(generation, armed)),
        (false, true) => {
            *armed = false;
            *generation = generation.wrapping_add(1);
            OsdDismissTransition::Cancel
        }
        _ => OsdDismissTransition::Idle,
    }
}

/// Consume a fired deadline; true only when it still matches the live armed generation.
pub(crate) fn take_osd_dismiss_deadline(
    generation: &mut u64,
    armed: &mut bool,
    deadline_generation: u64,
) -> bool {
    if *armed && *generation == deadline_generation {
        *armed = false;
        *generation = generation.wrapping_add(1);
        true
    } else {
        false
    }
}

/// Whether `cmd` writes `osd_hint` directly (without `Effect::ShowOsd`) and should refresh the timer.
pub(crate) fn command_refreshes_osd(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::SetReadingMode(_)
            | Command::ToggleCoverSeparate
            | Command::ViewZoomAt { .. }
            | Command::ViewZoomFine { .. }
            | Command::ViewZoomTo(_)
            | Command::SlideshowStart { .. }
            | Command::SlideshowStop
            | Command::CopyToPhotoFolder(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::{ReadingMode, SlideshowTransition};

    #[test]
    fn osd_dismiss_timer_arms_refreshes_cancels_and_ignores_stale_generations() {
        assert_eq!(OSD_AUTO_DISMISS_DELAY, Duration::from_millis(2200));
        let mut generation = 0_u64;
        let mut armed = false;
        assert_eq!(
            observe_osd_hint(&mut generation, &mut armed, false),
            OsdDismissTransition::Idle
        );
        assert!(!armed);

        let first = observe_osd_hint(&mut generation, &mut armed, true);
        let OsdDismissTransition::Arm(first_generation) = first else {
            panic!("visible hint must arm the timer, got {first:?}");
        };
        assert!(armed);
        assert_eq!(first_generation, 1);

        assert_eq!(
            observe_osd_hint(&mut generation, &mut armed, true),
            OsdDismissTransition::Idle,
            "an already armed timer must not be extended by unrelated passes"
        );

        let refreshed = arm_osd_dismiss(&mut generation, &mut armed);
        assert_eq!(refreshed, 2);
        assert!(
            !take_osd_dismiss_deadline(&mut generation, &mut armed, first_generation),
            "stale generation must not clear the hint"
        );
        assert!(armed, "stale timer must not disarm the live deadline");
        assert!(take_osd_dismiss_deadline(
            &mut generation,
            &mut armed,
            refreshed
        ));
        assert!(!armed);
        assert!(
            !take_osd_dismiss_deadline(&mut generation, &mut armed, refreshed),
            "a fired deadline must clear at most once"
        );

        let armed_generation = arm_osd_dismiss(&mut generation, &mut armed);
        assert_eq!(
            observe_osd_hint(&mut generation, &mut armed, false),
            OsdDismissTransition::Cancel
        );
        assert!(!armed);
        assert!(
            !take_osd_dismiss_deadline(&mut generation, &mut armed, armed_generation),
            "cancelled deadline cannot clear the hint"
        );
        assert_eq!(
            observe_osd_hint(&mut generation, &mut armed, false),
            OsdDismissTransition::Idle
        );

        let OsdDismissTransition::Arm(reconciled) =
            observe_osd_hint(&mut generation, &mut armed, true)
        else {
            panic!("a hint introduced outside dispatch_command must arm the timer");
        };
        assert!(armed);
        assert!(take_osd_dismiss_deadline(
            &mut generation,
            &mut armed,
            reconciled
        ));
        assert!(generation > reconciled);
    }

    #[test]
    fn osd_dismiss_generation_wraps_without_colliding_with_stale_timer() {
        let mut generation = u64::MAX;
        let mut armed = false;
        let wrapped = arm_osd_dismiss(&mut generation, &mut armed);
        assert_eq!(wrapped, 0);
        assert!(!take_osd_dismiss_deadline(
            &mut generation,
            &mut armed,
            u64::MAX
        ));
        assert!(take_osd_dismiss_deadline(&mut generation, &mut armed, 0));
    }

    #[test]
    fn osd_refreshing_commands_cover_direct_hint_writers_only() {
        for cmd in [
            Command::SetReadingMode(ReadingMode::Single),
            Command::ToggleCoverSeparate,
            Command::ViewZoomAt {
                notches: 1.0,
                cursor_x: 0.0,
                cursor_y: 0.0,
            },
            Command::ViewZoomFine {
                delta_pct: 1,
                cursor_x: 0.0,
                cursor_y: 0.0,
            },
            Command::ViewZoomTo(2.0),
            Command::SlideshowStart { interval_secs: 2 },
            Command::SlideshowStop,
            Command::CopyToPhotoFolder(1),
        ] {
            assert!(
                command_refreshes_osd(&cmd),
                "expected {cmd:?} to refresh the OSD timer"
            );
        }
        for cmd in [
            Command::ViewFit,
            Command::ViewActualSize,
            Command::NavNext,
            Command::NavLast,
            Command::SlideshowTick,
            Command::ToggleFixZoomLevel,
            Command::CycleColorManagementMode,
            Command::MoveToPhotoFolder(1),
            Command::RotateCw,
            Command::CloseOverlays,
            Command::SetSlideshowRepeat(true),
            Command::SetSlideshowShuffle(true),
            Command::SetSlideshowTransition(SlideshowTransition::Fade),
        ] {
            assert!(
                !command_refreshes_osd(&cmd),
                "expected {cmd:?} to rely on Effect::ShowOsd or leave the hint untouched"
            );
        }
    }
}
