// SPDX-License-Identifier: GPL-3.0-only
//! rv-core — UI-independent domain models, navigation, viewport math, transform state, and ports.

pub mod archive_port;
pub mod cli_overrides;
pub mod color;
pub mod command;
pub mod delete;
pub mod document_ref;
pub mod effects;
pub mod grouping;
pub mod metadata;
pub mod natural_sort;
pub mod navigation;
pub mod ports;
pub mod reading;
pub mod rename;
pub mod session;
pub mod settings;
pub mod slideshow;
pub mod snapshot;
mod spread;
pub mod transform;
pub mod update;
pub mod viewport;

pub use archive_port::{
    ArchiveCatalog, ArchiveListing, ArchiveReadRequest, ArchiveSessionBackend, OpenTargetKind,
    classify_open_path,
};
pub use cli_overrides::CliConfigOverrides;
pub use color::{
    ActiveHdrPipeline, ColorInfo, ColorManagementMode, ColorPrimaries, GainMapInfo,
    GainMapStandard, HDR_PEAK_NITS_MAX, HDR_PEAK_NITS_MIN, HDR_SDR_WHITE_NITS_MAX,
    HDR_SDR_WHITE_NITS_MIN, HdrDisplayCapabilities, HdrMetadata, HdrOutputMode,
    MAX_ICC_PROFILE_BYTES, PixelBuffer, ToneMapOperator, TransferFunction, half_to_f32,
    normalize_hdr_peak_nits_override, normalize_hdr_sdr_white_nits_override, rgba16f_to_rgba8_sdr,
};
pub use command::{Command, Effect};
pub use delete::{
    DeleteFileError, effective_delete_mode, plan_delete_effect, requires_delete_confirmation,
};
pub use document_ref::{
    ArchiveEntryId, ArchiveEntryRef, ArchiveErrorKind, ArchiveFormat, ArchiveGroupMode,
    ArchiveLimits, ArchivePassword, DocumentRef, DocumentRefKey, NaturalComparator,
    NaturalSortMode, PasswordPromptState, PasswordScope, SortKeyMeta, UnicodeNaturalComparator,
    compare_sort_meta, compare_with_natural_mode,
};
pub use effects::{
    ColorChannelView, ColorEffect, ImageAdjustments, ImageFilterKind, TransparencyBgMode,
    ZoomLockState,
};
pub use grouping::{
    GroupingPreference, GroupingSettings, LinkedOperationImpact, PairedFormat, PairedGroup,
    PairedGroupKind, RAW_EXTENSIONS, classify_paired_format, collapse_paired_documents,
    collapse_paired_files, group_documents, group_paired_files, linked_operation_impact,
};
pub use metadata::{AnimationFrame, ImageMetadata};
pub use natural_sort::natural_cmp;
pub use navigation::{DocumentList, NavOutcome, collect_images};
pub use ports::{
    AnimatedImageStream, AnimationOpener, DateTakenProvider, ImageDecoder, MetadataExtractor,
};
pub use reading::{BookmarkEntry, FitPolicy, OsdHint, ReadingMode, SortOrder};
pub use rename::{RenameFilenameError, validate_rename_filename};
pub use session::ViewerSession;
pub use settings::{
    AppConfig, DEFAULT_SLIDESHOW_INTERVAL_SECS, DEFAULT_UPDATE_MANIFEST_URL, DeleteMode, EscAction,
    InputProfile, LanguagePreference, MAX_PHOTO_FOLDERS, NavBoundaryPolicy, ResampleFilterKind,
    ThemePreference, normalize_photo_folders,
};
pub use slideshow::{SlideshowAdvance, SlideshowTransition};
pub use snapshot::{
    AnimationState, ChromeSnapshot, DocumentSnapshot, EffectsSnapshot, LoadState, OverlayState,
    PageSlot, PlaybackSnapshot, SlideshowState, UpdateSnapshot, ViewSnapshot,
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

use std::borrow::Cow;
use std::fmt;
use std::path::Path;

/// Supported image container formats recognized by RookieView.
///
/// `.psb` and `.clip` remain intentionally absent (`.clip` is a pairing-only
/// sidecar in [`crate::grouping`]).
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
    /// Radiance HDR (`.hdr`), previewed through an SDR tone-mapping path.
    Hdr,
    /// OpenEXR (`.exr`).
    Exr,
    /// DirectDraw Surface (`.dds`).
    Dds,
    /// JPEG XL (`.jxl`).
    Jxl,
    /// Adobe Photoshop document (`.psd`); `.psb` is intentionally not accepted.
    Psd,
    /// Scalable Vector Graphics (`.svg`).
    Svg,
    /// JPEG 2000 container or codestream (`.jp2`, `.j2k`, `.j2c`).
    Jp2,
    /// ZSoft PCX (`.pcx`).
    Pcx,
    /// AVIF image or image sequence (`.avif`, `.avifs`).
    Avif,
    /// HEIC/HEIF/HIF container (`.heic`, `.heif`, `.hif`).
    ///
    /// Used only to route the Windows WIC runtime capability probe and surface a
    /// readable availability hint. It is never registered as a default
    /// `Open with` association and does not imply a bundled HEVC decoder.
    Heif,
    /// Camera RAW container (19 extensions in [`RAW_EXTENSIONS`]).
    Raw,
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
            "hdr" => Some(Self::Hdr),
            "exr" => Some(Self::Exr),
            "dds" => Some(Self::Dds),
            "jxl" => Some(Self::Jxl),
            "psd" => Some(Self::Psd),
            "svg" => Some(Self::Svg),
            "jp2" | "j2k" | "j2c" => Some(Self::Jp2),
            "pcx" => Some(Self::Pcx),
            "avif" | "avifs" => Some(Self::Avif),
            "heic" | "heif" | "hif" => Some(Self::Heif),
            ext if RAW_EXTENSIONS.contains(&ext) => Some(Self::Raw),
            _ => None,
        }
    }

    /// Canonical user-visible format name used by metadata and overlay surfaces.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Bmp => "BMP",
            Self::Webp => "WebP",
            Self::Gif => "GIF",
            Self::Tiff => "TIFF",
            Self::Ico => "ICO",
            Self::Tga => "TGA",
            Self::Qoi => "QOI",
            Self::Pnm => "PNM",
            Self::Hdr => "HDR",
            Self::Exr => "OpenEXR",
            Self::Dds => "DDS",
            Self::Jxl => "JPEG XL",
            Self::Psd => "PSD",
            Self::Svg => "SVG",
            Self::Jp2 => "JPEG 2000",
            Self::Pcx => "PCX",
            Self::Avif => "AVIF",
            Self::Heif => "HEIF/HEIC",
            Self::Raw => "RAW",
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

/// Upright decoded image backed by a single [`PixelBuffer`] and its color interpretation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    /// Width after EXIF orientation has been applied.
    pub width: u32,
    /// Height after EXIF orientation has been applied.
    pub height: u32,
    /// Single owned pixel buffer (`Rgba8` or linear `Rgba16F`, never both).
    pub pixels: PixelBuffer,
    /// Color primaries, transfer function, HDR metadata, and embedded ICC profile.
    pub color: ColorInfo,
    /// Format actually decoded (validated against the declared format).
    pub format: FormatKind,
}

impl DecodedImage {
    /// Construct an upright RGBA8 image with default SDR sRGB [`ColorInfo`].
    pub fn from_rgba8(width: u32, height: u32, rgba8: Vec<u8>, format: FormatKind) -> Self {
        Self {
            width,
            height,
            pixels: PixelBuffer::Rgba8(rgba8),
            color: ColorInfo::srgb(),
            format,
        }
    }

    /// Construct an upright linear-light RGBA16F image with linear color metadata.
    pub fn from_rgba16f(width: u32, height: u32, rgba16f: Vec<u16>, format: FormatKind) -> Self {
        Self {
            width,
            height,
            pixels: PixelBuffer::Rgba16F(rgba16f),
            color: ColorInfo {
                primaries: ColorPrimaries::Bt709,
                transfer: TransferFunction::Linear,
                is_hdr: true,
                ..ColorInfo::srgb()
            },
            format,
        }
    }

    /// Replace the color metadata attached to this image.
    pub fn with_color(mut self, color: ColorInfo) -> Self {
        self.color = color;
        self
    }

    /// Borrow tightly packed RGBA8 pixels, or `None` for an `Rgba16F` image.
    pub fn as_rgba8(&self) -> Option<&[u8]> {
        self.pixels.as_rgba8()
    }

    /// Borrow linear RGBA16F words, or `None` for an `Rgba8` image.
    pub fn as_rgba16f(&self) -> Option<&[u16]> {
        self.pixels.as_rgba16f()
    }

    /// Exact byte length of the owned pixel buffer (4 bytes/pixel RGBA8, 8 bytes/pixel RGBA16F).
    pub fn byte_len(&self) -> usize {
        self.pixels.byte_len()
    }

    /// Borrow RGBA8 pixels directly, or derive an SDR RGBA8 fallback from RGBA16F (clamped
    /// linear light with sRGB OETF) for thumbnails and non-GPU CPU presentation.
    pub fn to_rgba8_sdr(&self) -> Cow<'_, [u8]> {
        self.pixels.to_rgba8_sdr()
    }
}

/// Structured machine-readable classification for [`ImageError`], enabling localized UI copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageErrorKind {
    IoNotFound,
    IoPermissionDenied,
    IoOther,
    UnsupportedFormat,
    HeifWicProbeInstalled,
    HeifWicExtensionMissing,
    HeifUnsupportedPlatform,
    RawPluginMissing,
    RawHostTimeout,
    RawHostCrashed,
    TooLargeFile,
    TooLargeDimensions,
    TooLargePixels,
    TooLargeMemory,
    DecodeEmpty,
    DecodeFormatMismatch,
    DecodeCorrupt,
    DecodeUnsupportedVariant,
    Cancelled,
    ArchivePasswordRequired,
    ArchiveWrongPassword,
    ArchiveEncryptedHeader,
    ArchiveNestingLimitExceeded,
    ArchiveBombOrQuotaExceeded,
    ArchiveUnsafeEntryPath,
    ArchiveExternalToolMissing,
    ArchiveExternalToolTooOld,
    ArchiveUnsupportedCompression,
    ArchiveMultiVolumeUnsupported,
    ArchiveCorrupt,
}

/// Domain and decoding error taxonomy shared across all RookieView crates.
#[derive(Debug)]
pub enum ImageError {
    /// The file could not be opened or read.
    Io(std::io::Error),
    /// The format is outside the supported image formats.
    Unsupported(String),
    /// The data is empty, truncated, corrupt, or does not match the declared format.
    Decode(String),
    /// The input exceeds the decode limits (file bytes, dimensions, pixels, or memory).
    TooLarge(String),
    /// The decode request was superseded or cancelled before completion.
    Cancelled,
    /// A structured archive failure with a stable error kind and non-secret detail.
    Archive(ArchiveErrorKind, String),
}

impl ImageError {
    /// Construct a standard error indicating the bundled/external RAW decoder library is missing.
    pub fn raw_plugin_missing() -> Self {
        Self::Unsupported("RAW decoder plugin (LibRaw) is missing or unavailable".to_owned())
    }

    /// Construct a standard error indicating the out-of-process RAW decoder host timed out.
    pub fn raw_host_timeout() -> Self {
        Self::Decode("RAW decoder host timed out".to_owned())
    }

    /// Construct a standard error indicating the out-of-process RAW decoder host crashed.
    pub fn raw_host_crashed(detail: impl Into<String>) -> Self {
        let detail = detail.into();
        let trimmed = detail.trim();
        if trimmed.is_empty() {
            Self::Decode("RAW decoder host crashed".to_owned())
        } else {
            Self::Decode(format!("RAW decoder host crashed: {trimmed}"))
        }
    }

    /// Classify this error into a structured [`ImageErrorKind`] without mutating its message.
    pub fn kind(&self) -> ImageErrorKind {
        match self {
            Self::Io(err) => match err.kind() {
                std::io::ErrorKind::NotFound => ImageErrorKind::IoNotFound,
                std::io::ErrorKind::PermissionDenied => ImageErrorKind::IoPermissionDenied,
                _ => ImageErrorKind::IoOther,
            },
            Self::Unsupported(msg) => classify_unsupported_kind(msg),
            Self::Decode(msg) => classify_decode_kind(msg),
            Self::TooLarge(msg) => classify_too_large_kind(msg),
            Self::Cancelled => ImageErrorKind::Cancelled,
            Self::Archive(kind, _) => match kind {
                ArchiveErrorKind::PasswordRequired => ImageErrorKind::ArchivePasswordRequired,
                ArchiveErrorKind::WrongPassword => ImageErrorKind::ArchiveWrongPassword,
                ArchiveErrorKind::EncryptedHeader => ImageErrorKind::ArchiveEncryptedHeader,
                ArchiveErrorKind::NestingLimitExceeded => {
                    ImageErrorKind::ArchiveNestingLimitExceeded
                }
                ArchiveErrorKind::BombOrQuotaExceeded => ImageErrorKind::ArchiveBombOrQuotaExceeded,
                ArchiveErrorKind::UnsafeEntryPath => ImageErrorKind::ArchiveUnsafeEntryPath,
                ArchiveErrorKind::ExternalToolMissing => ImageErrorKind::ArchiveExternalToolMissing,
                ArchiveErrorKind::ExternalToolTooOld => ImageErrorKind::ArchiveExternalToolTooOld,
                ArchiveErrorKind::UnsupportedCompression => {
                    ImageErrorKind::ArchiveUnsupportedCompression
                }
                ArchiveErrorKind::MultiVolumeUnsupported => {
                    ImageErrorKind::ArchiveMultiVolumeUnsupported
                }
                ArchiveErrorKind::Corrupt => ImageErrorKind::ArchiveCorrupt,
            },
        }
    }
}

fn classify_unsupported_kind(msg: &str) -> ImageErrorKind {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("raw")
        && (lower.contains("plugin")
            || lower.contains("libraw")
            || lower.contains("missing")
            || lower.contains("unavailable")
            || lower.contains("not bundled"))
    {
        return ImageErrorKind::RawPluginMissing;
    }
    if lower.contains("heif") || lower.contains("heic") {
        if lower.contains("installed on this system") {
            return ImageErrorKind::HeifWicProbeInstalled;
        }
        if lower.contains("not installed") || lower.contains("missing") {
            return ImageErrorKind::HeifWicExtensionMissing;
        }
        return ImageErrorKind::HeifUnsupportedPlatform;
    }
    if lower.contains("unsupported file extension")
        || lower.contains("unrecognized or unsupported image format")
        || lower.contains("no built-in decoder")
    {
        return ImageErrorKind::UnsupportedFormat;
    }
    if [
        "variant",
        "color mode",
        "compression",
        "depth",
        "channel",
        "psd",
        "psb",
        "pcx",
        "dds",
        "exr",
        "avif",
        "jp2",
        "jxl",
        "subformat",
        "planar",
        "palette",
        "obu",
        "color type",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
    {
        return ImageErrorKind::DecodeUnsupportedVariant;
    }
    ImageErrorKind::UnsupportedFormat
}

fn classify_decode_kind(msg: &str) -> ImageErrorKind {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("raw") && (lower.contains("timed out") || lower.contains("timeout")) {
        return ImageErrorKind::RawHostTimeout;
    }
    if lower.contains("raw")
        && (lower.contains("crashed")
            || lower.contains("terminated")
            || lower.contains("exited")
            || lower.contains("ipc"))
    {
        return ImageErrorKind::RawHostCrashed;
    }
    if lower.contains("empty image data") || lower.trim() == "empty" {
        return ImageErrorKind::DecodeEmpty;
    }
    if lower.contains("format mismatch") || lower.contains("does not match declared format") {
        return ImageErrorKind::DecodeFormatMismatch;
    }
    if lower.contains("unsupported variant") {
        return ImageErrorKind::DecodeUnsupportedVariant;
    }
    ImageErrorKind::DecodeCorrupt
}

fn classify_too_large_kind(msg: &str) -> ImageErrorKind {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("-pixel limit") || lower.contains("pixels exceed") {
        return ImageErrorKind::TooLargePixels;
    }
    if lower.contains("memory")
        || lower.contains("allocate")
        || lower.contains("overflow")
        || lower.contains("budget")
        || lower.contains("alloc")
    {
        return ImageErrorKind::TooLargeMemory;
    }
    if lower.contains("bytes, limit is")
        || lower.contains("-byte limit")
        || (lower.contains("file") && lower.contains("limit"))
    {
        return ImageErrorKind::TooLargeFile;
    }
    if lower.contains("dimension")
        || lower.contains("edge limit")
        || lower.contains("width")
        || lower.contains("height")
    {
        return ImageErrorKind::TooLargeDimensions;
    }
    ImageErrorKind::TooLargeMemory
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::Unsupported(s) => write!(f, "unsupported image: {s}"),
            Self::Decode(s) => write!(f, "decode error: {s}"),
            Self::TooLarge(s) => write!(f, "image too large: {s}"),
            Self::Cancelled => write!(f, "decode cancelled"),
            Self::Archive(kind, detail) => {
                if detail.trim().is_empty() {
                    write!(f, "archive error: {kind:?}")
                } else {
                    write!(f, "archive error ({kind:?}): {detail}")
                }
            }
        }
    }
}

impl std::error::Error for ImageError {}

impl From<std::io::Error> for ImageError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

#[cfg(test)]
mod tests {
    use super::FormatKind;

    #[test]
    fn format_kind_display_names_cover_all_21_variants() {
        let cases = [
            (FormatKind::Png, "PNG"),
            (FormatKind::Jpeg, "JPEG"),
            (FormatKind::Bmp, "BMP"),
            (FormatKind::Webp, "WebP"),
            (FormatKind::Gif, "GIF"),
            (FormatKind::Tiff, "TIFF"),
            (FormatKind::Ico, "ICO"),
            (FormatKind::Tga, "TGA"),
            (FormatKind::Qoi, "QOI"),
            (FormatKind::Pnm, "PNM"),
            (FormatKind::Hdr, "HDR"),
            (FormatKind::Exr, "OpenEXR"),
            (FormatKind::Dds, "DDS"),
            (FormatKind::Jxl, "JPEG XL"),
            (FormatKind::Psd, "PSD"),
            (FormatKind::Svg, "SVG"),
            (FormatKind::Jp2, "JPEG 2000"),
            (FormatKind::Pcx, "PCX"),
            (FormatKind::Avif, "AVIF"),
            (FormatKind::Heif, "HEIF/HEIC"),
            (FormatKind::Raw, "RAW"),
        ];
        assert_eq!(cases.len(), 21);
        for (kind, expected) in cases {
            assert_eq!(kind.display_name(), expected, "display name for {kind:?}");
        }
    }
}
