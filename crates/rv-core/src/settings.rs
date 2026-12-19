// SPDX-License-Identifier: GPL-3.0-only
//! Application configuration, key/mouse input presets, and boundary policies.

use std::path::PathBuf;

use crate::update::UpdateChannel;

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

/// Persistent user configuration for RookieView.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub input_profile: InputProfile,
    pub esc_action: EscAction,
    pub nav_boundary: NavBoundaryPolicy,
    pub resample_filter: ResampleFilterKind,
    pub gpu_tile_budget_mib: u32,
    pub prefetch_budget_mib: u32,
    pub update_auto_check: bool,
    pub update_manifest_url: String,
    pub photo_folders: Vec<PathBuf>,
    pub language: LanguagePreference,
    pub theme: ThemePreference,
    pub update_channel: UpdateChannel,
    pub skipped_version: Option<String>,
    pub last_update_check_unix_secs: u64,
    pub debug_log: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            input_profile: InputProfile::default(),
            esc_action: EscAction::default(),
            nav_boundary: NavBoundaryPolicy::default(),
            resample_filter: ResampleFilterKind::default(),
            gpu_tile_budget_mib: 256,
            prefetch_budget_mib: 192,
            update_auto_check: true,
            update_manifest_url: DEFAULT_UPDATE_MANIFEST_URL.to_owned(),
            photo_folders: Vec::new(),
            language: LanguagePreference::default(),
            theme: ThemePreference::default(),
            update_channel: UpdateChannel::default(),
            skipped_version: None,
            last_update_check_unix_secs: 0,
            debug_log: false,
        }
    }
}
