// SPDX-License-Identifier: GPL-3.0-only
//! Release update manifest DTOs, update check state, and platform path layout.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Downloadable release artifact entry inside [`UpdateManifest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateAsset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// Static `latest.json` v1 update manifest fetched over HTTPS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateManifest {
    pub schema_version: u32,
    pub version: String,
    pub published_at: String,
    pub release_notes_url: String,
    pub min_supported_version: Option<String>,
    pub assets: BTreeMap<String, UpdateAsset>,
}

/// Release update subscription channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateChannel {
    /// Stable releases only (default).
    #[default]
    Stable,
    /// Include preview / pre-release builds alongside stable releases.
    Preview,
}

/// Summary of an available newer release surfaced to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub channel: UpdateChannel,
    pub release_notes_url: String,
    pub assets: BTreeMap<String, UpdateAsset>,
}

/// Current state of the non-blocking update checker.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Unavailable(String),
}

/// Resolved directories for configuration, cache, user data, and logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub is_portable: bool,
}
