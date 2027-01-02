// SPDX-License-Identifier: GPL-3.0-only
//! Unified command and side-effect vocabulary for [`crate::ViewerSession`].

use std::path::PathBuf;
use std::sync::Arc;

use crate::color::{ColorManagementMode, HdrOutputMode, ToneMapOperator};
use crate::document_ref::{ArchiveGroupMode, DocumentRef, NaturalSortMode};
use crate::effects::{ColorChannelView, ImageAdjustments, ImageFilterKind, TransparencyBgMode};
use crate::grouping::GroupingPreference;
use crate::reading::{FitPolicy, OsdHint, ReadingMode, SortOrder};
use crate::settings::{
    DeleteMode, EscAction, InputProfile, LanguagePreference, NavBoundaryPolicy, ResampleFilterKind,
    ThemePreference,
};
use crate::slideshow::SlideshowTransition;
use crate::update::{UpdateChannel, UpdateMode};
use crate::{DecodedImage, LoadId};

/// User or system intent dispatched into [`crate::ViewerSession`].
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Open a single image path as an in-memory one-item document list.
    OpenPath(PathBuf),
    /// Open an explicit ordered list of image paths (e.g. multi-file drop).
    OpenPaths(Vec<PathBuf>),
    /// Request the platform shell to open a file picker dialog.
    RequestOpenFileDialog,
    /// Advance to the next image or spread in the current document list.
    NavNext,
    /// Move to the previous image or spread in the current document list.
    NavPrev,
    /// Jump to the first image in the current document list.
    NavFirst,
    /// Jump to the last image or spread in the current document list.
    NavLast,
    /// Step by a signed offset.
    NavStep(isize),
    /// Jump to a zero-based index in the current document list.
    NavJump(usize),
    /// Open the next sibling image folder.
    NavNextFolder,
    /// Open the previous sibling image folder.
    NavPrevFolder,
    /// Change directory sort order and re-sort the current list.
    SetSortOrder(SortOrder),
    /// Set and persist the natural name collation policy.
    SetNaturalSortMode(NaturalSortMode),
    /// Set and persist archive/folder grouping.
    SetArchiveGroupMode(ArchiveGroupMode),
    /// Fit the current image to the viewport.
    ViewFit,
    /// Switch to 1:1 actual pixel zoom centered in the viewport.
    ViewActualSize,
    /// Zoom around `(cursor_x, cursor_y)` by `notches` wheel steps.
    ViewZoomAt {
        notches: f32,
        cursor_x: f32,
        cursor_y: f32,
    },
    /// Fine-adjust zoom by integer percentage points (`±1%`) around `(cursor_x, cursor_y)`.
    ViewZoomFine {
        delta_pct: i32,
        cursor_x: f32,
        cursor_y: f32,
    },
    /// Zoom directly to a target absolute scale factor around the viewport center.
    ViewZoomTo(f32),
    /// Pan the image by `(dx, dy)` logical pixels.
    ViewPanBy { dx: f32, dy: f32 },
    /// Update the viewport logical dimensions.
    ViewResize { width: f32, height: f32 },
    /// Set the viewport fit policy.
    SetFitPolicy(FitPolicy),
    /// Toggle stretching images smaller than the viewport in fit modes.
    ToggleStretchSmall,
    /// Toggle preserving the current zoom level across page changes (`Ctrl+K`).
    ToggleFixZoomLevel,
    /// Toggle preserving the current pan offset (clamped) across page changes.
    ToggleFixScrollPosition,
    /// Set the single/dual-page reading mode.
    SetReadingMode(ReadingMode),
    /// Toggle whether page 0 is shown alone as a cover in dual-page modes.
    ToggleCoverSeparate,
    /// Set the GPU resampling filter kind.
    SetResampleFilter(ResampleFilterKind),
    /// Set and persist the spatial image filter kind.
    SetImageFilter(ImageFilterKind),
    /// Set and persist the ICC color management mode.
    SetColorManagementMode(ColorManagementMode),
    /// Cycle `Off -> Srgb -> Monitor -> Off` and persist the ICC color management mode.
    CycleColorManagementMode,
    /// Set and persist the HDR to SDR tone-mapping operator.
    SetToneMapOperator(ToneMapOperator),
    /// Set and persist the HDR output mode (`Off`, `Auto`, or `On`).
    SetHdrOutputMode(HdrOutputMode),
    /// Set and persist the optional manual HDR peak luminance override (`100..=10000` nits).
    SetHdrPeakNitsOverride(Option<u32>),
    /// Set and persist the optional manual SDR white-level override (`80.0..=1000.0` nits).
    SetHdrSdrWhiteNitsOverride(Option<f32>),
    /// Clear manual HDR peak and SDR white-level overrides back to auto-detected values.
    ResetHdrOverrides,
    /// Set and persist the backdrop mode drawn behind transparent pixels.
    SetTransparencyBgMode(TransparencyBgMode),
    /// Replace the session-only image adjustments (clamped; never persisted to `AppConfig`).
    SetImageAdjustments(ImageAdjustments),
    /// Reset all session-only image adjustments and the isolated channel view back to identity.
    ResetImageAdjustments,
    /// Set the session-only isolated color-channel view (never persisted to `AppConfig`).
    SetColorChannelView(ColorChannelView),
    /// Reset the session-only isolated color-channel view back to [`ColorChannelView::Rgb`].
    ResetColorChannelView,
    /// Rotate the image 90 degrees clockwise.
    RotateCw,
    /// Rotate the image 90 degrees counter-clockwise.
    RotateCcw,
    /// Toggle horizontal mirror flip.
    FlipHorizontal,
    /// Toggle vertical mirror flip.
    FlipVertical,
    /// Reset geometric transform back to identity.
    ResetTransform,
    /// Toggle window fullscreen state.
    ToggleFullscreen,
    /// Exit window fullscreen state.
    ExitFullscreen,
    /// Close the application / window.
    CloseApp,
    /// Open a new viewer window, optionally pointing at `PathBuf`.
    OpenNewWindow(Option<PathBuf>),
    /// Toggle window always-on-top state.
    ToggleAlwaysOnTop,
    /// Toggle mini title chrome mode.
    ToggleMiniTitle,
    /// Toggle hiding window chrome completely.
    ToggleHideChrome,
    /// Toggle locking the hover bottom bar visible.
    ToggleLockHoverBar,
    /// Toggle animated image playback.
    AnimTogglePlay,
    /// Advance to the next animation frame.
    AnimNextFrame,
    /// Step to the previous animation frame.
    AnimPrevFrame,
    /// Jump to the first animation frame.
    AnimFirstFrame,
    /// Jump to the last animation frame.
    AnimLastFrame,
    /// Start slideshow with interval clamped to `1..=9` seconds.
    SlideshowStart { interval_secs: u8 },
    /// Stop an active slideshow.
    SlideshowStop,
    /// Advance slideshow by one tick when active.
    SlideshowTick,
    /// Set and persist whether slideshow loops back to the first slide after the last slide.
    SetSlideshowRepeat(bool),
    /// Set and persist whether slideshow visits slides in deterministic shuffled order.
    SetSlideshowShuffle(bool),
    /// Set and persist the visual transition effect applied between slideshow slides.
    SetSlideshowTransition(SlideshowTransition),
    /// Set and persist the external editor executable path (`None` clears it).
    SetExternalEditorPath(Option<PathBuf>),
    /// Display an in-memory decoded image with no backing file (for example clipboard paste).
    OpenMemoryImage {
        image: Arc<DecodedImage>,
        label: String,
    },
    /// Toggle the EXIF metadata overlay.
    ToggleExifOverlay,
    /// Open the context menu overlay at `(x, y)`.
    OpenContextMenu { x: f32, y: f32 },
    /// Close any active overlay (EXIF or context menu).
    CloseOverlays,
    /// Bookmark the currently displayed image.
    AddBookmark,
    /// Jump to the bookmark at `usize` index.
    JumpBookmark(usize),
    /// Remove the bookmark at `usize` index.
    RemoveBookmark(usize),
    /// Copy the current image into configured photo folder `1..=20`.
    CopyToPhotoFolder(u8),
    /// Move the current image into configured photo folder `1..=20`.
    MoveToPhotoFolder(u8),
    /// Request deletion of the current primary image; `permanent_override` (Shift+Delete)
    /// forces a one-off permanent delete instead of the configured default.
    DeleteCurrent { permanent_override: bool },
    /// Trigger an update manifest check.
    CheckForUpdates { manual: bool },
    /// Start downloading and verifying the currently available update.
    StartUpdateDownload,
    /// Cancel an in-flight update download.
    CancelUpdateDownload,
    /// Apply the verified update and restart the application.
    ApplyUpdateAndRestart,
    /// Dismiss the currently visible update notice.
    DismissUpdateNotice,
    /// Dismiss the post-upgrade What's New banner.
    DismissWhatsNew,
    /// Set and persist the preferred UI language.
    SetLanguage(LanguagePreference),
    /// Set and persist the UI color theme preference.
    SetTheme(ThemePreference),
    /// Set and persist the update subscription channel.
    SetUpdateChannel(UpdateChannel),
    /// Skip reminders for a specific remote version and persist the preference.
    SkipUpdateVersion(String),
    /// Set and persist the update automation mode.
    SetUpdateMode(UpdateMode),
    /// Set and persist the keyboard/mouse input profile.
    SetInputProfile(InputProfile),
    /// Set and persist the Escape-key behavior.
    SetEscAction(EscAction),
    /// Set and persist the navigation boundary policy.
    SetNavBoundary(NavBoundaryPolicy),
    /// Set and persist verbose debug logging.
    SetDebugLog(bool),
    /// Set and persist GPU tile and prefetch cache budgets in MiB.
    SetCacheBudgets {
        gpu_tile_budget_mib: u32,
        prefetch_budget_mib: u32,
    },
    /// Replace and persist the photo-folder list (de-duplicated, capped at 20).
    SetPhotoFolders(Vec<PathBuf>),
    /// Append one photo folder when under the 20-slot cap and not already present.
    AddPhotoFolder(PathBuf),
    /// Remove the photo folder at zero-based `index`.
    RemovePhotoFolder(usize),
    /// Set and persist the default delete mode.
    SetDeleteMode(DeleteMode),
    /// Set and persist whether Recycle Bin deletions require confirmation.
    SetConfirmDeleteToTrash(bool),
    /// Set and persist whether same-stem RAW+JPEG / PSD+CLIP files group together.
    SetGroupPairedFiles(bool),
    /// Set and persist the preferred primary role for grouped RAW+JPEG pairs.
    SetGroupingPreference(GroupingPreference),
    /// Export a local sanitized diagnostics archive.
    ExportDiagnostics,
    /// Set and persist the update manifest URL.
    SetUpdateManifestUrl(String),
    /// Restart the application without applying an update (e.g. after startup-only settings).
    RestartApp,
    /// Open the resolved logs directory in the OS file manager.
    OpenLogsDir,
}

/// Side effect emitted by [`crate::ViewerSession`] for the host shell to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Decode the image at `path` under generation token `id`.
    Decode { id: LoadId, path: PathBuf },
    /// Decode an archive member without fabricating a host filesystem path.
    DecodeArchiveMember { id: LoadId, doc: DocumentRef },
    /// Prompt the user to choose an image file.
    OpenFileDialog,
    /// Toggle fullscreen window mode.
    ToggleFullscreen,
    /// Exit fullscreen window mode.
    ExitFullscreen,
    /// Terminate the application.
    ExitApp,
    /// Spawn a new viewer window, optionally opening `PathBuf`.
    SpawnWindow(Option<PathBuf>),
    /// Update the window always-on-top flag.
    SetAlwaysOnTop(bool),
    /// Request opening the next (`true`) or previous (`false`) sibling folder.
    OpenSiblingFolder { next: bool },
    /// Surface a non-intrusive on-screen display hint.
    ShowOsd(OsdHint),
    /// Schedule an animation frame timer for `id` after `delay_ms`.
    ScheduleAnimTick { id: LoadId, delay_ms: u32 },
    /// Schedule the next slideshow tick after `interval_ms`.
    ScheduleSlideshowTick { interval_ms: u32 },
    /// Extract file/EXIF metadata for `path` under generation token `id`.
    ExtractMetadata { id: LoadId, path: PathBuf },
    /// Persist the updated bookmark list to disk.
    PersistBookmarks,
    /// Copy `src` into `dest_dir`.
    CopyFileToFolder { src: PathBuf, dest_dir: PathBuf },
    /// Move `src` into `dest_dir`.
    MoveFileToFolder { src: PathBuf, dest_dir: PathBuf },
    /// Apply the UI confirmation policy and delete `path` in `mode`.
    DeleteCurrent { path: PathBuf, mode: DeleteMode },
    /// Prefetch neighboring image paths in priority order.
    PrefetchNeighbors(Vec<PathBuf>),
    /// Fetch the release update manifest over HTTPS.
    FetchUpdateManifest { manual: bool },
    /// Download, verify, and stage the available update asset.
    StartUpdateDownload,
    /// Cancel the in-flight update download.
    CancelUpdateDownload,
    /// Apply the staged update and relaunch.
    ApplyUpdateAndRestart,
    /// Restart the application process.
    RestartApp,
    /// Persist the updated [`crate::AppConfig`] to disk.
    PersistConfig,
    /// Open the application logs directory in the OS file manager.
    OpenLogsDir,
    /// Export a local sanitized diagnostics archive.
    ExportDiagnostics,
}
