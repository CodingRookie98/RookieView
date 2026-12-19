// SPDX-License-Identifier: GPL-3.0-only
//! Synchronous HTTPS update manifest fetcher, SemVer comparison, and SHA-256 verification.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rv_core::{AppConfig, UpdateAsset, UpdateChannel, UpdateInfo, UpdateState};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Maximum permitted manifest payload size (64 KiB).
pub const DEFAULT_MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// Total HTTP request + body read timeout for update checks.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

const SCHEMA_VERSION_V1: u32 = 1;
const SCHEMA_VERSION_V2: u32 = 2;
const AUTO_CHECK_COOLDOWN_SECS: u64 = 86_400;

/// Transport abstraction for fetching raw update manifest bytes over HTTPS.
pub trait ManifestTransport: Send + Sync {
    /// Fetches the manifest body from `url`, enforcing `max_bytes` and `timeout`.
    fn fetch_manifest_bytes(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, String>;
}

/// Synchronous `ureq` transport using `rustls` with the platform certificate verifier.
#[derive(Debug, Default, Clone, Copy)]
pub struct UreqTransport;

impl ManifestTransport for UreqTransport {
    fn fetch_manifest_bytes(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") {
            return Err("update manifest URL must use https://".to_owned());
        }

        let tls_config = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();

        let config = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(timeout))
            .tls_config(tls_config)
            .build();

        let agent = ureq::Agent::new_with_config(config);
        let response = agent.get(url).call().map_err(|err| err.to_string())?;

        let read_cap = (max_bytes as u64).saturating_add(1);
        let mut reader = response
            .into_body()
            .into_with_config()
            .limit(read_cap)
            .reader()
            .take(read_cap);

        let mut buf = Vec::new();
        reader
            .read_to_end(&mut buf)
            .map_err(|err| err.to_string())?;

        if buf.len() > max_bytes {
            return Err(format!(
                "update manifest exceeds maximum size of {max_bytes} bytes"
            ));
        }

        Ok(buf)
    }
}

/// Validates and compares `latest.json` manifests against the running version.
#[derive(Debug, Clone)]
pub struct UpdateChecker<T> {
    transport: T,
    max_manifest_bytes: usize,
    timeout: Duration,
}

impl<T: ManifestTransport> UpdateChecker<T> {
    /// Creates an [`UpdateChecker`] with the default 64 KiB cap and 5s timeout.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            max_manifest_bytes: DEFAULT_MAX_MANIFEST_BYTES,
            timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }

    /// Creates an [`UpdateChecker`] with custom manifest size and timeout limits.
    pub fn with_limits(transport: T, max_manifest_bytes: usize, timeout: Duration) -> Self {
        Self {
            transport,
            max_manifest_bytes,
            timeout,
        }
    }

    /// Checks whether a newer release is available using the current system clock.
    ///
    /// Never panics. Returns [`UpdateState::Idle`] immediately without network I/O
    /// when `!manual && !cfg.update_auto_check`, or when `!manual` is within the
    /// 24-hour auto-check cooldown window.
    pub fn check(&self, current_version: &str, cfg: &AppConfig, manual: bool) -> UpdateState {
        let now_unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.check_at(current_version, cfg, manual, now_unix_secs)
    }

    /// Checks whether a newer release is available at the supplied Unix timestamp (`now_unix_secs`).
    ///
    /// Never panics. Enforces auto-check toggle, 24h cooldown (`86_400`s), HTTPS-only URLs,
    /// response size cap, Schema v1/v2 parsing, non-downgrade SemVer comparison, and
    /// `skipped_version` suppression for non-manual checks.
    pub fn check_at(
        &self,
        current_version: &str,
        cfg: &AppConfig,
        manual: bool,
        now_unix_secs: u64,
    ) -> UpdateState {
        if !manual && !cfg.update_auto_check {
            return UpdateState::Idle;
        }
        if !manual
            && cfg.last_update_check_unix_secs > 0
            && now_unix_secs.saturating_sub(cfg.last_update_check_unix_secs)
                < AUTO_CHECK_COOLDOWN_SECS
        {
            return UpdateState::Idle;
        }

        let url = cfg.update_manifest_url.trim();
        if !url.starts_with("https://") {
            return UpdateState::Unavailable("update manifest URL must use https://".to_owned());
        }

        let bytes =
            match self
                .transport
                .fetch_manifest_bytes(url, self.max_manifest_bytes, self.timeout)
            {
                Ok(bytes) => bytes,
                Err(err) => return UpdateState::Unavailable(err),
            };

        if bytes.len() > self.max_manifest_bytes {
            return UpdateState::Unavailable(format!(
                "update manifest exceeds maximum size of {} bytes",
                self.max_manifest_bytes
            ));
        }

        evaluate_manifest_bytes(&bytes, current_version, cfg, manual)
    }
}

fn evaluate_manifest_bytes(
    bytes: &[u8],
    current_version: &str,
    cfg: &AppConfig,
    manual: bool,
) -> UpdateState {
    let probe: SchemaVersionProbe = match serde_json::from_slice(bytes) {
        Ok(probe) => probe,
        Err(err) => {
            return UpdateState::Unavailable(format!("invalid update manifest JSON: {err}"));
        }
    };

    let candidate = match probe.schema_version {
        SCHEMA_VERSION_V1 => match select_v1_candidate(bytes) {
            Ok(cand) => Some(cand),
            Err(err) => return UpdateState::Unavailable(err),
        },
        SCHEMA_VERSION_V2 => match select_v2_candidate(bytes, cfg.update_channel) {
            Ok(cand) => cand,
            Err(err) => return UpdateState::Unavailable(err),
        },
        other => {
            return UpdateState::Unavailable(format!(
                "unsupported update manifest schema_version: {other}"
            ));
        }
    };

    let local_version = match Version::parse(current_version.trim()) {
        Ok(ver) => ver,
        Err(err) => {
            return UpdateState::Unavailable(format!("invalid current semver: {err}"));
        }
    };

    let Some(best) = candidate else {
        return UpdateState::UpToDate;
    };

    if best.semver <= local_version {
        return UpdateState::UpToDate;
    }

    if !manual && cfg.skipped_version.as_deref() == Some(best.version.as_str()) {
        return UpdateState::UpToDate;
    }

    UpdateState::Available(UpdateInfo {
        version: best.version,
        channel: best.channel,
        release_notes_url: best.release_notes_url,
        assets: best.assets,
    })
}

fn select_v1_candidate(bytes: &[u8]) -> Result<ChannelCandidate, String> {
    let dto: UpdateManifestV1Dto = serde_json::from_slice(bytes)
        .map_err(|err| format!("invalid update manifest JSON: {err}"))?;
    dto.entry.into_candidate(UpdateChannel::Stable)
}

fn select_v2_candidate(
    bytes: &[u8],
    subscribed: UpdateChannel,
) -> Result<Option<ChannelCandidate>, String> {
    let dto: UpdateManifestV2Dto = serde_json::from_slice(bytes)
        .map_err(|err| format!("invalid update manifest JSON: {err}"))?;

    if dto.channels.stable.is_none() && dto.channels.preview.is_none() {
        return Err("update manifest contains no channels".to_owned());
    }

    let mut candidates = Vec::new();
    if let Some(stable) = dto.channels.stable {
        candidates.push(stable.into_candidate(UpdateChannel::Stable)?);
    }
    if subscribed == UpdateChannel::Preview
        && let Some(preview) = dto.channels.preview
    {
        candidates.push(preview.into_candidate(UpdateChannel::Preview)?);
    }

    let mut best: Option<ChannelCandidate> = None;
    for candidate in candidates {
        let is_newer = match &best {
            None => true,
            Some(current) => candidate.semver > current.semver,
        };
        if is_newer {
            best = Some(candidate);
        }
    }

    Ok(best)
}

/// Computes the SHA-256 digest of `bytes` and checks case-insensitive equality
/// against a 64-character hexadecimal string `expected_hex`.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let Some(expected) = decode_hex_32(expected_hex.trim()) else {
        return false;
    };
    let actual = Sha256::digest(bytes);
    actual.as_slice() == expected.as_slice()
}

fn decode_hex_32(hex: &str) -> Option<[u8; 32]> {
    let raw = hex.as_bytes();
    if raw.len() != 64 {
        return None;
    }

    let mut out = [0u8; 32];
    let (pairs, _) = raw.as_chunks::<2>();
    for (idx, &[hi_ch, lo_ch]) in pairs.iter().enumerate() {
        let hi = hex_nibble(hi_ch)?;
        let lo = hex_nibble(lo_ch)?;
        out[idx] = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
struct SchemaVersionProbe {
    schema_version: u32,
}

#[derive(Debug, Deserialize)]
struct UpdateAssetDto {
    url: String,
    sha256: String,
    size: u64,
}

impl UpdateAssetDto {
    fn into_domain(self) -> UpdateAsset {
        UpdateAsset {
            url: self.url,
            sha256: self.sha256,
            size: self.size,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ChannelEntryDto {
    version: String,
    #[serde(default)]
    release_notes_url: String,
    #[serde(default)]
    assets: BTreeMap<String, UpdateAssetDto>,
}

struct ChannelCandidate {
    channel: UpdateChannel,
    version: String,
    semver: Version,
    release_notes_url: String,
    assets: BTreeMap<String, UpdateAsset>,
}

impl ChannelEntryDto {
    fn into_candidate(self, channel: UpdateChannel) -> Result<ChannelCandidate, String> {
        let trimmed_version = self.version.trim().to_owned();
        let semver = Version::parse(&trimmed_version)
            .map_err(|err| format!("invalid manifest semver: {err}"))?;
        let assets = self
            .assets
            .into_iter()
            .map(|(k, v)| (k, v.into_domain()))
            .collect();
        Ok(ChannelCandidate {
            channel,
            version: trimmed_version,
            semver,
            release_notes_url: self.release_notes_url,
            assets,
        })
    }
}

#[derive(Debug, Deserialize)]
struct UpdateManifestV1Dto {
    #[serde(flatten)]
    entry: ChannelEntryDto,
}

#[derive(Debug, Deserialize)]
struct ChannelsDto {
    #[serde(default)]
    stable: Option<ChannelEntryDto>,
    #[serde(default)]
    preview: Option<ChannelEntryDto>,
}

#[derive(Debug, Deserialize)]
struct UpdateManifestV2Dto {
    channels: ChannelsDto,
}
