// SPDX-License-Identifier: GPL-3.0-only
//! Release update manifest DTOs, release notes, update automation state, and platform paths.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Production Ed25519 update-signing public key (raw 32-byte key, standard Base64).
///
/// This key is compiled into the client and used to verify `channels.json.sig`
/// (ADR-0009 §2.4). The matching private key lives only in the GitHub Actions
/// secret `RV_UPDATE_SIGNING_KEY`.
pub const UPDATE_SIGNING_PUBLIC_KEY_B64: &str = "fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM=";

/// Production Ed25519 update-signing public key as lowercase raw 32-byte hex.
pub const UPDATE_SIGNING_PUBLIC_KEY_HEX: &str =
    "7d6a3420cb8a40261c1a971f1a021148e8823cea9ef576e686c936ff3515d123";

/// Backoff schedule applied after consecutive automatic update-check failures:
/// 1 hour → 6 hours → 24 hours (capped at 24 hours).
pub const UPDATE_FAILURE_BACKOFF_SECS: [u64; 3] = [3_600, 21_600, 86_400];

/// Returns the backoff duration, in seconds, after `fail_count` consecutive failures.
///
/// A zero failure count maps to zero backoff. Counts of 1, 2, and 3+ map to
/// 1 hour, 6 hours, and 24 hours respectively.
pub const fn update_backoff_secs_for_failure(fail_count: u32) -> u64 {
    if fail_count == 0 {
        return 0;
    }
    let idx = (fail_count - 1) as usize;
    UPDATE_FAILURE_BACKOFF_SECS[if idx >= UPDATE_FAILURE_BACKOFF_SECS.len() {
        UPDATE_FAILURE_BACKOFF_SECS.len() - 1
    } else {
        idx
    }]
}

/// Release update automation mode (ADR-0009 §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UpdateMode {
    /// Only manual update checks; no background checks or downloads.
    Manual,
    /// Background check every 24h; user downloads and applies manually (default).
    #[default]
    CheckOnly,
    /// Background check and verified download; user applies manually.
    AutoDownload,
    /// Background check, verified download, and apply on exit when no UAC is required.
    AutoApplyOnExit,
}

impl UpdateMode {
    /// Monotonic rank used by the 3-level linked checkbox UI (0..=3).
    pub const fn rank(self) -> u8 {
        match self {
            Self::Manual => 0,
            Self::CheckOnly => 1,
            Self::AutoDownload => 2,
            Self::AutoApplyOnExit => 3,
        }
    }

    /// Converts a rank to a mode, clamping out-of-range values to the nearest mode.
    pub const fn from_rank(rank: u8) -> Self {
        match rank {
            0 => Self::Manual,
            1 => Self::CheckOnly,
            2 => Self::AutoDownload,
            _ => Self::AutoApplyOnExit,
        }
    }

    /// Whether background update checks are enabled.
    pub const fn auto_check(self) -> bool {
        !matches!(self, Self::Manual)
    }

    /// Whether verified update downloads may start automatically.
    pub const fn auto_download(self) -> bool {
        matches!(self, Self::AutoDownload | Self::AutoApplyOnExit)
    }

    /// Whether pending updates may be applied automatically on exit.
    pub const fn auto_apply_on_exit(self) -> bool {
        matches!(self, Self::AutoApplyOnExit)
    }

    /// Migrates the legacy `update_auto_check: bool` field.
    pub const fn from_auto_check(legacy: bool) -> Self {
        if legacy {
            Self::CheckOnly
        } else {
            Self::Manual
        }
    }

    /// Legacy projection written alongside `update_mode` for older readers.
    pub const fn compatible_auto_check(self) -> bool {
        self.auto_check()
    }
}

/// Release notes entries for one locale, grouped by conventional change category.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LocalizedReleaseNotes {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub fixed: Vec<String>,
}

impl LocalizedReleaseNotes {
    /// Returns `true` when all three categories are empty.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.fixed.is_empty()
    }
}

/// Bilingual release notes embedded from `release-notes/vX.Y.Z.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateNotes {
    pub version: String,
    pub published_at: String,
    pub en: LocalizedReleaseNotes,
    pub zh_cn: LocalizedReleaseNotes,
}

impl UpdateNotes {
    /// Returns `true` when both locales are empty.
    pub fn is_empty(&self) -> bool {
        self.en.is_empty() && self.zh_cn.is_empty()
    }

    /// Picks Simplified Chinese for `zh*` locale tags and English otherwise.
    pub fn localized(&self, locale: &str) -> &LocalizedReleaseNotes {
        let normalized = locale.trim().to_ascii_lowercase();
        if normalized == "zh" || normalized == "zh-cn" || normalized.starts_with("zh-") {
            &self.zh_cn
        } else {
            &self.en
        }
    }
}

/// Progress snapshot of an in-flight update asset download.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateDownloadProgress {
    pub version: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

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
    pub notes: Option<UpdateNotes>,
}

/// Current state of the non-blocking update checker, downloader, and applier.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading(UpdateDownloadProgress),
    ReadyToInstall(UpdateInfo),
    Unavailable(String),
    Failed(String),
}

/// Result of one update-check attempt, including cooldown/backoff projections for persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateCheckOutcome {
    pub state: UpdateState,
    /// Whether a network attempt was actually made (false when skipped by mode/cooldown/backoff).
    pub attempted: bool,
    pub checked_at_unix_secs: u64,
    pub next_check_at_unix_secs: u64,
    pub failed: bool,
    /// Consecutive-failure count to persist after this attempt.
    pub next_fail_count: u32,
    /// Unix timestamp before which automatic checks must wait (0 when none).
    pub next_backoff_until_unix_secs: u64,
}

/// How the post-upgrade What's New notice should be presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WhatsNewPresentation {
    #[default]
    None,
    Modal,
    Banner,
}

/// Decides whether a post-upgrade What's New notice is due.
///
/// A fresh install (`config_existed == false` with no `last_seen_version`) never shows
/// What's New. Existing configs with no recorded version (the v0.1.1 → v0.1.2 upgrade)
/// or with a different `last_seen_version` do.
pub fn should_show_whats_new(
    current_version: &str,
    last_seen_version: Option<&str>,
    config_existed: bool,
) -> bool {
    match last_seen_version {
        Some(seen) => !seen.trim().is_empty() && version_is_newer(current_version, seen.trim()),
        None => config_existed,
    }
}

/// Returns `true` when `current` is a strictly newer SemVer release than `seen`.
///
/// Uses a small std-only SemVer subset parser (major.minor.patch + optional pre-release)
/// because `rv-core` stays dependency-free. Falls back to string inequality when either
/// value is not SemVer-shaped.
pub fn version_is_newer(current: &str, seen: &str) -> bool {
    match compare_release_versions(current, seen) {
        Some(std::cmp::Ordering::Greater) => true,
        Some(_) => false,
        None => current.trim() != seen.trim(),
    }
}

fn compare_release_versions(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    fn parse(version: &str) -> Option<([u64; 3], Option<&str>)> {
        let trimmed = version.trim().trim_start_matches('v');
        let (core, pre) = match trimmed.split_once('-') {
            Some((core, pre)) => (core, Some(pre.split('+').next().unwrap_or(pre))),
            None => (trimmed, None),
        };
        let core = core.split('+').next()?;
        let mut numbers = [0u64; 3];
        let mut count = 0usize;
        for part in core.split('.') {
            if count >= 3 || part.is_empty() {
                return None;
            }
            numbers[count] = part.parse::<u64>().ok()?;
            count += 1;
        }
        if count != 3 {
            return None;
        }
        Some((numbers, pre))
    }

    let (a_numbers, a_pre) = parse(a)?;
    let (b_numbers, b_pre) = parse(b)?;
    match a_numbers.cmp(&b_numbers) {
        std::cmp::Ordering::Equal => match (a_pre, b_pre) {
            (None, None) => Some(std::cmp::Ordering::Equal),
            (None, Some(_)) => Some(std::cmp::Ordering::Greater),
            (Some(_), None) => Some(std::cmp::Ordering::Less),
            (Some(a_pre), Some(b_pre)) => {
                let a_ids: Vec<&str> = a_pre.split('.').collect();
                let b_ids: Vec<&str> = b_pre.split('.').collect();
                for (a_id, b_id) in a_ids.iter().zip(b_ids.iter()) {
                    let ordering = match (a_id.parse::<u64>(), b_id.parse::<u64>()) {
                        (Ok(an), Ok(bn)) => an.cmp(&bn),
                        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                        (Err(_), Err(_)) => a_id.cmp(b_id),
                    };
                    if ordering != std::cmp::Ordering::Equal {
                        return Some(ordering);
                    }
                }
                Some(a_ids.len().cmp(&b_ids.len()))
            }
        },
        ordering => Some(ordering),
    }
}

/// Chooses the presentation for the post-upgrade What's New notice.
///
/// `--post-update` or an empty-screen launch opens the modal; launching with an image
/// argument shows only a non-blocking banner so the opened photo is never covered.
pub fn decide_whats_new_presentation(
    current_version: &str,
    last_seen_version: Option<&str>,
    config_existed: bool,
    post_update_flag: bool,
    has_image_argument: bool,
) -> WhatsNewPresentation {
    if !should_show_whats_new(current_version, last_seen_version, config_existed) {
        return WhatsNewPresentation::None;
    }
    if post_update_flag || !has_image_argument {
        WhatsNewPresentation::Modal
    } else {
        WhatsNewPresentation::Banner
    }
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
