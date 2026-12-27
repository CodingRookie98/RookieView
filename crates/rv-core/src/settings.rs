// SPDX-License-Identifier: GPL-3.0-only
//! Application configuration, key/mouse input presets, and boundary policies.

use std::path::PathBuf;

use crate::color::{ColorManagementMode, ToneMapOperator};
use crate::effects::ImageFilterKind;
use crate::grouping::GroupingPreference;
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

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
