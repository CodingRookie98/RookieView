// SPDX-License-Identifier: GPL-3.0-only
//! Public read-only session snapshot and state projection types for [`crate::ViewerSession`].

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::document_ref::DocumentRef;
use crate::effects::{ColorChannelView, ImageAdjustments, ZoomLockState};
use crate::metadata::ImageMetadata;
use crate::reading::{BookmarkEntry, FitPolicy, OsdHint, ReadingMode, SortOrder};
use crate::settings::AppConfig;
use crate::slideshow::SlideshowTransition;
use crate::update::UpdateState;
use crate::{DecodedImage, ImageError, ImageTransform, LoadId, ViewportState};

/// Target page slot for dual-page or single-page decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSlot {
    /// Primary (or left in dual mode) visual page slot.
    Primary,
    /// Secondary (right in dual mode) visual page slot.
    Secondary,
}

/// Active overlay state surfaced to the UI layer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum OverlayState {
    /// No overlay is open.
    #[default]
    None,
    /// EXIF metadata inspector overlay is open.
    Exif,
    /// Context menu overlay is open at `(x, y)` logical coordinates.
    ContextMenu { x: f32, y: f32 },
}

/// Animation playback state for the currently active image.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnimationState {
    /// Whether the current primary image has multiple animation frames.
    pub is_animated: bool,
    /// Whether frame playback is currently running.
    pub playing: bool,
    /// Zero-based index of the active frame.
    pub current_frame: usize,
    /// Total number of frames when animated.
    pub frame_count: usize,
    /// Frame delay in milliseconds (clamped to at least 16 ms).
    pub delay_ms: u32,
    /// Monotonic generation token invalidated whenever playback stops or navigates.
    pub generation: u64,
}

/// Slideshow timer and playback-option state inside [`crate::ViewerSession`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SlideshowState {
    /// Whether slideshow auto-advance is currently active.
    pub active: bool,
    /// Advance interval in seconds (clamped to `1..=9`).
    pub interval_secs: u8,
    /// Monotonic generation token invalidated whenever slideshow stops or navigates.
    pub generation: u64,
    /// Whether the slideshow loops back to the first slide after the last slide.
    pub repeat: bool,
    /// Whether slides advance in deterministic shuffled order instead of document order.
    pub shuffle: bool,
    /// Visual page transition effect used between slides.
    pub transition: SlideshowTransition,
    /// Deterministic Fisher-Yates permutation of slide positions for the current shuffle cycle.
    pub shuffle_deck: Vec<usize>,
    /// Index into [`Self::shuffle_deck`] for the currently displayed slide when shuffling.
    pub shuffle_cursor: usize,
    /// Seed used to build [`Self::shuffle_deck`]; advanced deterministically on each reshuffle.
    pub shuffle_seed: u64,
}

/// Loading lifecycle of an image slot inside a [`crate::ViewerSession`].
#[derive(Debug, Clone, Default)]
pub enum LoadState {
    /// No image is loaded or loading.
    #[default]
    Empty,
    /// An asynchronous decode with the given [`LoadId`] is in flight.
    Loading(LoadId),
    /// The image for `id` decoded successfully and is ready to display.
    Ready {
        id: LoadId,
        image: Arc<DecodedImage>,
    },
    /// Decoding failed for `id`.
    Failed { id: LoadId, error: Arc<ImageError> },
}

/// Document list position, reading-mode spread projection, and image metadata.
#[derive(Debug, Clone)]
pub struct DocumentSnapshot<'a> {
    /// Current file name without path or formatting decorations.
    pub file_name: Option<Cow<'a, str>>,
    /// Parent folder name of the current file, if available.
    pub folder_name: Option<Cow<'a, str>>,
    /// Full path to the current primary image, if any (disk documents only).
    pub current_path: Option<&'a Path>,
    /// All ordered image paths in the active disk-only projection.
    pub files: &'a [PathBuf],
    /// Current typed document, including archive members.
    pub current_doc: Option<&'a DocumentRef>,
    /// All ordered typed documents, including archive members.
    pub documents: &'a [DocumentRef],
    /// Whether the active list contains any archive member.
    pub is_archive_session: bool,
    /// Human-readable current title path (`outer.cbz › 001.jpg`).
    pub title_path: Option<String>,
    /// Zero-based index of the active image within `files`.
    pub current_index: Option<usize>,
    /// Whether a [`crate::DocumentList`] is currently attached (including an empty directory list).
    pub has_list: bool,
    /// Active reading layout mode.
    pub reading_mode: ReadingMode,
    /// Visual `(left, Option<right>)` indices for the current spread.
    pub spread_indices: Option<(usize, Option<usize>)>,
    /// Zero-based spread group index for the active reading mode.
    pub spread_group_index: Option<usize>,
    /// Total number of spread groups for the active reading mode (`0` when empty).
    pub spread_group_count: usize,
    /// One-based `(group, total_groups)` spread position.
    pub spread_position: Option<(usize, usize)>,
    /// Secondary page file name in dual-page mode, if any.
    pub secondary_file_name: Option<Cow<'a, str>>,
    /// Active directory sort order.
    pub sort_order: SortOrder,
    /// Extracted metadata for the current primary image, if available.
    pub metadata: Option<&'a ImageMetadata>,
    /// Extracted metadata for the current secondary image in dual-page mode, if available.
    pub secondary_metadata: Option<&'a ImageMetadata>,
}

impl<'a> DocumentSnapshot<'a> {
    /// Build a human-readable title path for `doc`.
    pub fn title_path_for(doc: Option<&DocumentRef>) -> Option<String> {
        doc.map(DocumentRef::display_title_path)
    }
}

/// Window chrome and overlay visibility flags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromeSnapshot {
    /// Window always-on-top toggle state.
    pub always_on_top: bool,
    /// Mini title chrome toggle state.
    pub mini_title: bool,
    /// Hide window chrome toggle state.
    pub hide_chrome: bool,
    /// Lock hover bar toggle state.
    pub lock_hover_bar: bool,
    /// Independent EXIF overlay visibility flag.
    pub exif_visible: bool,
    /// Active overlay state.
    pub overlay: OverlayState,
}

/// Release update checker projection.
#[derive(Debug, Clone)]
pub struct UpdateSnapshot<'a> {
    /// Current release update checker state.
    pub state: &'a UpdateState,
    /// Whether the user has dismissed the current update notice.
    pub notice_dismissed: bool,
    /// Whether the post-upgrade What's New banner has been dismissed.
    pub whats_new_dismissed: bool,
}

/// Animation and slideshow playback state.
#[derive(Debug, Clone, Copy)]
pub struct PlaybackSnapshot<'a> {
    /// Animation playback state.
    pub animation: &'a AnimationState,
    /// Slideshow timer state.
    pub slideshow: &'a SlideshowState,
}

/// Session-level visual effects and page-change zoom/scroll locks.
///
/// These values are transient session state: they never round-trip through [`AppConfig`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectsSnapshot {
    /// Session-only image color adjustments (persist across page flips, reset by command).
    pub adjustments: ImageAdjustments,
    /// Session-only isolated color-channel view (persists across page flips, never persisted).
    pub channel_view: ColorChannelView,
    /// Zoom and scroll lock toggles applied when navigating to another image.
    pub zoom_lock: ZoomLockState,
}

impl EffectsSnapshot {
    /// Return `true` when session visual adjustments and channel view are all at identity.
    pub fn is_identity(&self) -> bool {
        self.adjustments.is_identity() && self.channel_view.is_rgb()
    }
}

/// Borrowed read-only projection of [`crate::ViewerSession`] state for UI rendering.
///
/// Persistent preferences are borrowed directly through [`Self::config`], while document,
/// chrome, update, playback, and session-effects state are grouped into domain sub-snapshots.
/// The per-frame page-presentation fields (`state`, `secondary_state`, `display_dimensions`,
/// `transform`, `viewport`, `fit_policy`, `stretch_small`, `startup_error`, `position`)
/// remain top-level because both `rv-ui` and external `rv-image` tests read them directly.
#[derive(Debug, Clone)]
pub struct ViewSnapshot<'a> {
    /// Active persistent user configuration.
    pub config: &'a AppConfig,
    /// Current loading/display state of the primary page slot.
    pub state: &'a LoadState,
    /// Current loading/display state of the secondary page slot in dual-page mode.
    pub secondary_state: &'a LoadState,
    /// Startup error message if the initial open failed before any list was built.
    pub startup_error: Option<&'a str>,
    /// Displayed pixel dimensions after applying `transform` when `Ready`, else `None`.
    pub display_dimensions: Option<(u32, u32)>,
    /// Active geometric transform for the current image.
    pub transform: ImageTransform,
    /// Active viewport pan/zoom state.
    pub viewport: ViewportState,
    /// Active viewport fit policy.
    pub fit_policy: FitPolicy,
    /// Whether small images are stretched in fit modes.
    pub stretch_small: bool,
    /// One-based `(current, total)` position in the document list.
    pub position: Option<(usize, usize)>,
    /// Document list, reading-mode spread projection, and current image metadata.
    pub document: DocumentSnapshot<'a>,
    /// Window chrome and overlay visibility flags.
    pub chrome: ChromeSnapshot,
    /// Release update checker projection.
    pub update: UpdateSnapshot<'a>,
    /// Animation and slideshow playback state.
    pub playback: PlaybackSnapshot<'a>,
    /// Session-level image adjustments and zoom/scroll locks.
    pub effects: EffectsSnapshot,
    /// Latest non-intrusive OSD hint, if any.
    pub osd_hint: Option<&'a OsdHint>,
    /// Saved bookmarks.
    pub bookmarks: &'a [BookmarkEntry],
}
