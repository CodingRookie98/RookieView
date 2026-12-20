// SPDX-License-Identifier: GPL-3.0-only
//! rv-core — UI-independent domain models, navigation, viewport math, transform state, and ports.

pub mod command;
pub mod delete;
pub mod metadata;
pub mod navigation;
pub mod ports;
pub mod reading;
pub mod session;
pub mod settings;
pub mod snapshot;
pub mod transform;
pub mod update;
pub mod viewport;

pub use command::{Command, Effect};
pub use delete::{
    DeleteFileError, effective_delete_mode, plan_delete_effect, requires_delete_confirmation,
};
pub use metadata::{AnimationFrame, ImageMetadata};
pub use navigation::{DocumentList, NavOutcome, collect_images, natural_cmp};
pub use ports::{
    AnimatedImageStream, AnimationOpener, DateTakenProvider, ImageDecoder, MetadataExtractor,
};
pub use reading::{BookmarkEntry, FitPolicy, OsdHint, ReadingMode, SortOrder};
pub use session::ViewerSession;
pub use settings::{
    AppConfig, DEFAULT_UPDATE_MANIFEST_URL, DeleteMode, EscAction, InputProfile,
    LanguagePreference, MAX_PHOTO_FOLDERS, NavBoundaryPolicy, ResampleFilterKind, ThemePreference,
    normalize_photo_folders,
};
pub use snapshot::{
    AnimationState, LoadState, OverlayState, PageSlot, SlideshowState, ViewSnapshot,
};
pub use transform::ImageTransform;
pub use update::{
    AppPaths, LocalizedReleaseNotes, UPDATE_FAILURE_BACKOFF_SECS, UPDATE_SIGNING_PUBLIC_KEY_B64,
    UPDATE_SIGNING_PUBLIC_KEY_HEX, UpdateAsset, UpdateChannel, UpdateCheckOutcome,
    UpdateDownloadProgress, UpdateInfo, UpdateManifest, UpdateMode, UpdateNotes, UpdateState,
    WhatsNewPresentation, decide_whats_new_presentation, should_show_whats_new,
    update_backoff_secs_for_failure, version_is_newer,
};
pub use viewport::{MAX_ZOOM, MIN_ZOOM, ViewMode, ViewportState, WHEEL_ZOOM_STEP};

use std::fmt;
use std::path::Path;

/// Supported image container formats recognized by RookieView.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKind {
    Png,
    Jpeg,
    Bmp,
    Webp,
    Gif,
    Tiff,
    Ico,
    Tga,
    Qoi,
    Pnm,
}

impl FormatKind {
    /// Identify the declared format from a file path's extension (case-insensitive).
    pub fn from_path(path: &Path) -> Option<Self> {
        match path
            .extension()?
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" | "jfif" => Some(Self::Jpeg),
            "bmp" => Some(Self::Bmp),
            "webp" => Some(Self::Webp),
            "gif" => Some(Self::Gif),
            "tif" | "tiff" => Some(Self::Tiff),
            "ico" => Some(Self::Ico),
            "tga" => Some(Self::Tga),
            "qoi" => Some(Self::Qoi),
            "pbm" | "pgm" | "ppm" | "pnm" => Some(Self::Pnm),
            _ => None,
        }
    }
}

/// Monotonically increasing generation identifier for asynchronous decode requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LoadId(u64);

impl LoadId {
    /// Construct a [`LoadId`] from a raw numeric identifier.
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Return the next monotonic [`LoadId`].
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }

    /// Return the underlying numeric identifier.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Upright decoded image buffer in tightly packed RGBA8 format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    /// Width after EXIF orientation has been applied.
    pub width: u32,
    /// Height after EXIF orientation has been applied.
    pub height: u32,
    /// Tightly packed, non-premultiplied RGBA8 pixels in row-major order.
    pub rgba8: Vec<u8>,
    /// Format actually decoded (validated against the declared format).
    pub format: FormatKind,
}

/// Domain and decoding error taxonomy shared across all RookieView crates.
#[derive(Debug)]
pub enum ImageError {
    /// The file could not be opened or read.
    Io(std::io::Error),
    /// The format is outside the five supported image formats.
    Unsupported(String),
    /// The data is empty, truncated, corrupt, or does not match the declared format.
    Decode(String),
    /// The input exceeds the decode limits (file bytes, dimensions, pixels, or memory).
    TooLarge(String),
    /// The decode request was superseded or cancelled before completion.
    Cancelled,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::Unsupported(s) => write!(f, "unsupported image: {s}"),
            Self::Decode(s) => write!(f, "decode error: {s}"),
            Self::TooLarge(s) => write!(f, "image too large: {s}"),
            Self::Cancelled => write!(f, "decode cancelled"),
        }
    }
}

impl std::error::Error for ImageError {}

impl From<std::io::Error> for ImageError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
