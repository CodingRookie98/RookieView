// SPDX-License-Identifier: GPL-3.0-only
//! Application configuration, key/mouse input presets, and boundary policies.

use std::path::PathBuf;

use crate::color::{ColorManagementMode, HdrOutputMode, ToneMapOperator, canonical_opt_f32_bits};
use crate::document_ref::{ArchiveGroupMode, NaturalSortMode};
use crate::effects::{ImageFilterKind, TransparencyBgMode};
use crate::grouping::GroupingPreference;
use crate::reading::SortOrder;
use crate::slideshow::SlideshowTransition;
use crate::update::{UpdateChannel, UpdateMode};

/// Maximum number of configurable photo-folder slots.
pub const MAX_PHOTO_FOLDERS: usize = 20;

/// Default slideshow interval in seconds persisted for `--slideshow` and Ctrl+1..9 starts.
pub const DEFAULT_SLIDESHOW_INTERVAL_SECS: u8 = 3;

/// Default HTTPS URL for checking published RookieView update manifests.
pub const DEFAULT_UPDATE_MANIFEST_URL: &str =
    "https://github.com/CodingRookie98/RookieView/releases/download/update-manifest/channels.json";

/// Keyboard and mouse interaction preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputProfile {
    /// BandiView-aligned defaults (wheel page flip, Ctrl+wheel zoom, Shift+wheel 1% zoom,
    /// boundary stop with hint, PageUp/Down ±1, Esc exit).
    #[default]
    BandiViewDefault,
    /// Classic v0.0.1-compatible preset (wheel zoom, wrap around, PageUp/Down ±10,
    /// Esc exits fullscreen only).
    ClassicZoom,
}

/// Action performed when pressing the Escape key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EscAction {
    /// Exit the application immediately whether fullscreen or windowed (D-08 default).
    #[default]
    ExitApp,
    /// Exit fullscreen if active; do nothing while windowed.
    ExitFullscreenOnly,
    /// Exit fullscreen first if active, otherwise exit the application.
    ExitFullscreenThenApp,
}

/// Behavior when navigating past the first or last image in a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavBoundaryPolicy {
    /// Stop at the boundary and emit an OSD hint (D-08 default).
    #[default]
    StopWithHint,
    /// Wrap around from last to first and first to last.
    Wrap,
}

/// GPU resampling filter used by `rv-render`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResampleFilterKind {
    Bilinear,
    Bicubic,
    #[default]
    Lanczos3,
}

/// User interface language preference.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LanguagePreference {
    /// Follow the operating system locale, falling back to English (`"en"`).
    #[default]
    Auto,
    /// Explicit BCP-47 locale tag (e.g. `"en"`, `"zh-CN"`).
    Explicit(String),
}

/// User interface color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    /// Follow the operating system dark/light appearance (default).
    #[default]
    System,
    /// Force dark appearance.
    Dark,
    /// Force light appearance.
    Light,
}

/// Behavior when deleting the currently displayed image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeleteMode {
    /// Move the file to the system Recycle Bin / Trash so it can be restored (default).
    #[default]
    RecycleBin,
    /// Remove the file permanently from disk without using the Recycle Bin.
    Permanent,
}

/// Persistent user configuration for RookieView.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub input_profile: InputProfile,
    pub esc_action: EscAction,
    pub nav_boundary: NavBoundaryPolicy,
    pub resample_filter: ResampleFilterKind,
    /// Persisted spatial image filter preference (Soften / Soften+Sharpen).
    pub image_filter: ImageFilterKind,
    /// Persisted ICC color management mode.
    pub color_management_mode: ColorManagementMode,
    /// Persisted HDR to SDR tone-mapping operator.
    pub tone_map_operator: ToneMapOperator,
    /// Persisted HDR output mode preference (`Off`, `Auto`, or `On`).
    pub hdr_output_mode: HdrOutputMode,
    /// Optional manual HDR peak luminance override in cd/m² (`100..=10000`).
    pub hdr_peak_nits_override: Option<u32>,
    /// Optional manual SDR white-level override in cd/m² (`80.0..=1000.0`).
    pub hdr_sdr_white_nits_override: Option<f32>,
    /// Persisted backdrop drawn behind transparent pixels.
    pub transparency_bg_mode: TransparencyBgMode,
    pub gpu_tile_budget_mib: u32,
    pub prefetch_budget_mib: u32,
    pub update_mode: UpdateMode,
    pub update_manifest_url: String,
    pub photo_folders: Vec<PathBuf>,
    pub language: LanguagePreference,
    pub theme: ThemePreference,
    pub update_channel: UpdateChannel,
    pub skipped_version: Option<String>,
    pub last_update_check_unix_secs: u64,
    pub debug_log: bool,
    pub last_seen_version: Option<String>,
    pub update_fail_count: u32,
    pub update_backoff_until_unix_secs: u64,
    pub delete_mode: DeleteMode,
    pub confirm_delete_to_trash: bool,
    /// Whether same-stem RAW+JPEG / PSD+CLIP companion files are grouped in the UI.
    pub group_paired_files: bool,
    /// Which member is preferred as primary in a grouped RAW+JPEG pair.
    pub grouping_preference: GroupingPreference,
    /// Last slideshow interval in seconds (clamped to `1..=9` when starting).
    pub slideshow_interval_secs: u8,
    /// Whether slideshow playback loops back to the first slide after the last slide.
    pub slideshow_repeat: bool,
    /// Whether slideshow playback visits slides in deterministic shuffled order.
    pub slideshow_shuffle: bool,
    /// Visual transition effect applied between slides.
    pub slideshow_transition: SlideshowTransition,
    /// External editor executable used by Ctrl+E; `None` means not configured.
    pub external_editor_path: Option<PathBuf>,
    /// Current directory sort order persisted across sessions.
    pub sort_order: SortOrder,
    /// Natural name collation policy.
    pub natural_sort_mode: NaturalSortMode,
    /// Archive/folder grouping in the document list.
    pub archive_group_mode: ArchiveGroupMode,
    /// Optional external archive tool executable; `None` means auto-detect only.
    pub external_archive_tool_path: Option<PathBuf>,
}

impl PartialEq for AppConfig {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            input_profile,
            esc_action,
            nav_boundary,
            resample_filter,
            image_filter,
            color_management_mode,
            tone_map_operator,
            hdr_output_mode,
            hdr_peak_nits_override,
            hdr_sdr_white_nits_override,
            transparency_bg_mode,
            gpu_tile_budget_mib,
            prefetch_budget_mib,
            update_mode,
            update_manifest_url,
            photo_folders,
            language,
            theme,
            update_channel,
            skipped_version,
            last_update_check_unix_secs,
            debug_log,
            last_seen_version,
            update_fail_count,
            update_backoff_until_unix_secs,
            delete_mode,
            confirm_delete_to_trash,
            group_paired_files,
            grouping_preference,
            slideshow_interval_secs,
            slideshow_repeat,
            slideshow_shuffle,
            slideshow_transition,
            external_editor_path,
            sort_order,
            natural_sort_mode,
            archive_group_mode,
            external_archive_tool_path,
        } = self;
        *input_profile == other.input_profile
            && *esc_action == other.esc_action
            && *nav_boundary == other.nav_boundary
            && *resample_filter == other.resample_filter
            && *image_filter == other.image_filter
            && *color_management_mode == other.color_management_mode
            && *tone_map_operator == other.tone_map_operator
            && *hdr_output_mode == other.hdr_output_mode
            && *hdr_peak_nits_override == other.hdr_peak_nits_override
            && canonical_opt_f32_bits(*hdr_sdr_white_nits_override)
                == canonical_opt_f32_bits(other.hdr_sdr_white_nits_override)
            && *transparency_bg_mode == other.transparency_bg_mode
            && *gpu_tile_budget_mib == other.gpu_tile_budget_mib
            && *prefetch_budget_mib == other.prefetch_budget_mib
            && *update_mode == other.update_mode
            && *update_manifest_url == other.update_manifest_url
            && *photo_folders == other.photo_folders
            && *language == other.language
            && *theme == other.theme
            && *update_channel == other.update_channel
            && *skipped_version == other.skipped_version
            && *last_update_check_unix_secs == other.last_update_check_unix_secs
            && *debug_log == other.debug_log
            && *last_seen_version == other.last_seen_version
            && *update_fail_count == other.update_fail_count
            && *update_backoff_until_unix_secs == other.update_backoff_until_unix_secs
            && *delete_mode == other.delete_mode
            && *confirm_delete_to_trash == other.confirm_delete_to_trash
            && *group_paired_files == other.group_paired_files
            && *grouping_preference == other.grouping_preference
            && *slideshow_interval_secs == other.slideshow_interval_secs
            && *slideshow_repeat == other.slideshow_repeat
            && *slideshow_shuffle == other.slideshow_shuffle
            && *slideshow_transition == other.slideshow_transition
            && *external_editor_path == other.external_editor_path
            && *sort_order == other.sort_order
            && *natural_sort_mode == other.natural_sort_mode
            && *archive_group_mode == other.archive_group_mode
            && *external_archive_tool_path == other.external_archive_tool_path
    }
}

impl Eq for AppConfig {}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            input_profile: InputProfile::default(),
            esc_action: EscAction::default(),
            nav_boundary: NavBoundaryPolicy::default(),
            resample_filter: ResampleFilterKind::default(),
            image_filter: ImageFilterKind::default(),
            color_management_mode: ColorManagementMode::default(),
            tone_map_operator: ToneMapOperator::default(),
            hdr_output_mode: HdrOutputMode::default(),
            hdr_peak_nits_override: None,
            hdr_sdr_white_nits_override: None,
            transparency_bg_mode: TransparencyBgMode::default(),
            gpu_tile_budget_mib: 256,
            prefetch_budget_mib: 192,
            update_mode: UpdateMode::default(),
            update_manifest_url: DEFAULT_UPDATE_MANIFEST_URL.to_owned(),
            photo_folders: Vec::new(),
            language: LanguagePreference::default(),
            theme: ThemePreference::default(),
            update_channel: UpdateChannel::default(),
            skipped_version: None,
            last_update_check_unix_secs: 0,
            debug_log: false,
            last_seen_version: None,
            update_fail_count: 0,
            update_backoff_until_unix_secs: 0,
            delete_mode: DeleteMode::default(),
            confirm_delete_to_trash: true,
            group_paired_files: false,
            grouping_preference: GroupingPreference::default(),
            slideshow_interval_secs: DEFAULT_SLIDESHOW_INTERVAL_SECS,
            slideshow_repeat: false,
            slideshow_shuffle: false,
            slideshow_transition: SlideshowTransition::default(),
            external_editor_path: None,
            sort_order: SortOrder::default(),
            natural_sort_mode: NaturalSortMode::default(),
            archive_group_mode: ArchiveGroupMode::default(),
            external_archive_tool_path: None,
        }
    }
}

/// Normalizes photo-folder entries: drops empty paths, de-duplicates preserving order,
/// and caps the result at [`MAX_PHOTO_FOLDERS`].
pub fn normalize_photo_folders(folders: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for folder in folders {
        if out.len() >= MAX_PHOTO_FOLDERS {
            break;
        }
        if folder.as_os_str().is_empty() || out.iter().any(|existing| existing == &folder) {
            continue;
        }
        out.push(folder);
    }
    out
}
