// SPDX-License-Identifier: GPL-3.0-only
//! Synchronous HTTPS update manifest fetcher with Ed25519 Fail-Closed verification,
//! SemVer comparison, bilingual notes parsing, failure backoff, and SHA-256 helpers.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rv_core::{
    AppConfig, LocalizedReleaseNotes, UpdateAsset, UpdateChannel, UpdateCheckOutcome, UpdateInfo,
    UpdateNotes, UpdateState, update_backoff_secs_for_failure,
};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use url::Url;

use super::signing::{decode_public_key_b64, production_public_key, verify_ed25519_message};

/// Maximum permitted manifest payload size (64 KiB).
pub const DEFAULT_MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// Maximum permitted detached signature payload size (4 KiB).
pub const DEFAULT_MAX_SIGNATURE_BYTES: usize = 4 * 1024;
/// Total HTTP request + body read timeout for update checks.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum redirect hops followed manually for update manifest/signature fetches.
pub const MAX_MANIFEST_REDIRECTS: usize = 5;
/// GitHub-controlled hosts allowed for update checks and downloads.
pub const GITHUB_UPDATE_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const SCHEMA_VERSION_V1: u32 = 1;
const SCHEMA_VERSION_V2: u32 = 2;
const AUTO_CHECK_COOLDOWN_SECS: u64 = 86_400;

/// Transport abstraction for fetching raw update manifest/signature bytes over HTTPS.
pub trait ManifestTransport: Send + Sync {
    /// Fetches the manifest body from `url`, enforcing `max_bytes` and `timeout`.
    fn fetch_manifest_bytes(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, String>;

    /// Fetches the detached signature body from `url`, enforcing `max_bytes` and `timeout`.
    fn fetch_signature_bytes(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, String>;
}

/// Returns `true` when `host` is a GitHub update host or listed in `extra_hosts`.
pub fn is_allowed_update_host(host: &str, extra_hosts: &[String]) -> bool {
    let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    GITHUB_UPDATE_HOSTS
        .iter()
        .any(|allowed| *allowed == normalized)
        || extra_hosts.iter().any(|extra| {
            extra
                .trim()
                .trim_end_matches('.')
                .eq_ignore_ascii_case(&normalized)
        })
}

/// Validates that `raw` is an HTTPS URL without embedded credentials whose host is allow-listed.
pub fn validate_update_url(raw: &str, extra_hosts: &[String]) -> Result<Url, String> {
    let url = Url::parse(raw.trim()).map_err(|err| format!("invalid update URL: {err}"))?;
    if url.scheme() != "https" {
        return Err("update URL must use https://".to_owned());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("update URL must not contain credentials".to_owned());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "update URL must include a host".to_owned())?;
    if !is_allowed_update_host(host, extra_hosts) {
        return Err(format!("update host is not allow-listed: {host}"));
    }
    Ok(url)
}

/// Extracts the manifest host so custom manifests are restricted to their own host plus GitHub.
pub fn manifest_extra_hosts(manifest_url: &str) -> Vec<String> {
    Url::parse(manifest_url.trim())
        .ok()
        .and_then(|url| url.host_str().map(|host| host.to_ascii_lowercase()))
        .into_iter()
        .collect()
}

/// Builds the detached signature URL by appending `.sig` to the manifest path
/// while preserving any query string and dropping URL fragments.
pub fn signature_url_for_manifest(raw: &str) -> Result<Url, String> {
    let mut url =
        Url::parse(raw.trim()).map_err(|err| format!("invalid update manifest URL: {err}"))?;
    let signed_path = format!("{}.sig", url.path());
    url.set_path(&signed_path);
    url.set_fragment(None);
    Ok(url)
}

fn build_ureq_agent(timeout: Duration) -> ureq::Agent {
    let tls_config = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .tls_config(tls_config)
        .build();
    ureq::Agent::new_with_config(config)
}

fn fetch_capped_https(
    raw_url: &str,
    max_bytes: usize,
    timeout: Duration,
    extra_hosts: &[String],
) -> Result<Vec<u8>, String> {
    let agent = build_ureq_agent(timeout);
    let mut current = validate_update_url(raw_url, extra_hosts)?;
    for _hop in 0..=MAX_MANIFEST_REDIRECTS {
        let response = agent
            .get(current.as_str())
            .call()
            .map_err(|err| err.to_string())?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| format!("update redirect HTTP {status} is missing Location"))?;
            let next = current
                .join(location)
                .map_err(|err| format!("invalid update redirect target: {err}"))?;
            current = validate_update_url(next.as_str(), extra_hosts)?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("update request failed with HTTP {status}"));
        }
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
                "update response exceeds maximum size of {max_bytes} bytes"
            ));
        }
        return Ok(buf);
    }
    Err("update request exceeded maximum redirect hops".to_owned())
}

/// Synchronous `ureq` transport using `rustls` with the platform certificate verifier.
///
/// Redirects are followed manually with per-hop HTTPS + host allow-list validation.
#[derive(Debug, Default, Clone, Copy)]
pub struct UreqTransport;

impl ManifestTransport for UreqTransport {
    fn fetch_manifest_bytes(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        let extra_hosts = manifest_extra_hosts(url);
        fetch_capped_https(url, max_bytes, timeout, &extra_hosts)
    }

    fn fetch_signature_bytes(
        &self,
        url: &str,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        let extra_hosts = manifest_extra_hosts(url);
        fetch_capped_https(url, max_bytes, timeout, &extra_hosts)
    }
}

/// Validates and compares `channels.json` / `latest.json` manifests against the running version.
#[derive(Debug, Clone)]
pub struct UpdateChecker<T> {
    transport: T,
    public_key: [u8; 32],
    public_key_error: Option<String>,
    max_manifest_bytes: usize,
    max_signature_bytes: usize,
    timeout: Duration,
}

impl<T: ManifestTransport> UpdateChecker<T> {
    /// Creates an [`UpdateChecker`] pinned to the compiled-in production public key.
    pub fn new(transport: T) -> Self {
        let (public_key, public_key_error) = match production_public_key() {
            Ok(key) => (key, None),
            Err(err) => ([0u8; 32], Some(err)),
        };
        Self {
            transport,
            public_key,
            public_key_error,
            max_manifest_bytes: DEFAULT_MAX_MANIFEST_BYTES,
            max_signature_bytes: DEFAULT_MAX_SIGNATURE_BYTES,
            timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }

    /// Creates an [`UpdateChecker`] pinned to an explicit raw 32-byte Base64 public key.
    ///
    /// Production code normally uses [`UpdateChecker::new`] with the compiled-in key; this
    /// constructor exists for explicit test/debug injection and stays fail-closed on bad keys.
    pub fn with_public_key_b64(transport: T, public_key_b64: &str) -> Self {
        let (public_key, public_key_error) = match decode_public_key_b64(public_key_b64) {
            Ok(key) => (key, None),
            Err(err) => ([0u8; 32], Some(err)),
        };
        Self {
            transport,
            public_key,
            public_key_error,
            max_manifest_bytes: DEFAULT_MAX_MANIFEST_BYTES,
            max_signature_bytes: DEFAULT_MAX_SIGNATURE_BYTES,
            timeout: DEFAULT_REQUEST_TIMEOUT,
        }
    }

    /// Creates an [`UpdateChecker`] with custom manifest size and timeout limits.
    pub fn with_limits(transport: T, max_manifest_bytes: usize, timeout: Duration) -> Self {
        let mut checker = Self::new(transport);
        checker.max_manifest_bytes = max_manifest_bytes;
        checker.timeout = timeout;
        checker
    }

    /// Convenience accessor for the manifest size cap.
    pub fn max_manifest_bytes(&self) -> usize {
        self.max_manifest_bytes
    }

    /// Checks whether a newer release is available using the current system clock.
    pub fn check(
        &self,
        current_version: &str,
        cfg: &AppConfig,
        manual: bool,
    ) -> UpdateCheckOutcome {
        let now_unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        self.check_at(current_version, cfg, manual, now_unix_secs)
    }

    /// Checks at the supplied Unix timestamp, returning the state plus persistence projections.
    ///
    /// Automatic checks honor [`rv_core::UpdateMode`], the 24h cooldown, and the persisted
    /// failure backoff (`1h -> 6h -> 24h`). Manual checks bypass both and clear failures on
    /// success. Manifest signatures are always verified before parsing (Fail-Closed).
    pub fn check_at(
        &self,
        current_version: &str,
        cfg: &AppConfig,
        manual: bool,
        now_unix_secs: u64,
    ) -> UpdateCheckOutcome {
        if !manual {
            if !cfg.update_mode.auto_check() {
                return idle_outcome(now_unix_secs, 0, cfg);
            }
            let has_failure_backoff =
                cfg.update_fail_count > 0 && cfg.update_backoff_until_unix_secs > 0;
            if has_failure_backoff {
                if cfg.update_backoff_until_unix_secs > now_unix_secs {
                    return idle_outcome(now_unix_secs, cfg.update_backoff_until_unix_secs, cfg);
                }
            } else if cfg.last_update_check_unix_secs > 0
                && now_unix_secs.saturating_sub(cfg.last_update_check_unix_secs)
                    < AUTO_CHECK_COOLDOWN_SECS
            {
                let next = cfg
                    .last_update_check_unix_secs
                    .saturating_add(AUTO_CHECK_COOLDOWN_SECS);
                return idle_outcome(now_unix_secs, next, cfg);
            }
        }

        if let Some(err) = &self.public_key_error {
            return failure_outcome(
                format!("update signing public key is invalid: {err}"),
                now_unix_secs,
                cfg,
            );
        }

        let raw_url = cfg.update_manifest_url.trim();
        let extra_hosts = manifest_extra_hosts(raw_url);
        if let Err(err) = validate_update_url(raw_url, &extra_hosts) {
            return failure_outcome(err, now_unix_secs, cfg);
        }

        let bytes = match self.transport.fetch_manifest_bytes(
            raw_url,
            self.max_manifest_bytes,
            self.timeout,
        ) {
            Ok(bytes) => bytes,
            Err(err) => return failure_outcome(err, now_unix_secs, cfg),
        };
        if bytes.len() > self.max_manifest_bytes {
            return failure_outcome(
                format!(
                    "update manifest exceeds maximum size of {} bytes",
                    self.max_manifest_bytes
                ),
                now_unix_secs,
                cfg,
            );
        }

        let signature_url = match signature_url_for_manifest(raw_url) {
            Ok(url) => url,
            Err(err) => return failure_outcome(err, now_unix_secs, cfg),
        };
        if let Err(err) = validate_update_url(signature_url.as_str(), &extra_hosts) {
            return failure_outcome(
                format!("update signature URL rejected: {err}"),
                now_unix_secs,
                cfg,
            );
        }
        let signature_bytes = match self.transport.fetch_signature_bytes(
            signature_url.as_str(),
            self.max_signature_bytes,
            self.timeout,
        ) {
            Ok(bytes) => bytes,
            Err(err) => {
                return failure_outcome(
                    format!("update manifest signature unavailable: {err}"),
                    now_unix_secs,
                    cfg,
                );
            }
        };
        if signature_bytes.len() > self.max_signature_bytes {
            return failure_outcome(
                "update manifest signature exceeds maximum size".to_owned(),
                now_unix_secs,
                cfg,
            );
        }
        let signature_text = match std::str::from_utf8(&signature_bytes) {
            Ok(text) => text,
            Err(_) => {
                return failure_outcome(
                    "update manifest signature is not valid UTF-8".to_owned(),
                    now_unix_secs,
                    cfg,
                );
            }
        };
        if let Err(err) = verify_ed25519_message(&bytes, signature_text, &self.public_key) {
            return failure_outcome(
                format!("update manifest signature rejected: {err}"),
                now_unix_secs,
                cfg,
            );
        }

        match evaluate_manifest_bytes(&bytes, current_version, cfg, manual) {
            Ok(state) => success_outcome(state, now_unix_secs),
            Err(err) => failure_outcome(err, now_unix_secs, cfg),
        }
    }
}

fn idle_outcome(now_unix_secs: u64, next_check: u64, cfg: &AppConfig) -> UpdateCheckOutcome {
    UpdateCheckOutcome {
        state: UpdateState::Idle,
        attempted: false,
        checked_at_unix_secs: now_unix_secs,
        next_check_at_unix_secs: next_check,
        failed: false,
        next_fail_count: cfg.update_fail_count,
        next_backoff_until_unix_secs: cfg.update_backoff_until_unix_secs,
    }
}

fn failure_outcome(message: String, now_unix_secs: u64, cfg: &AppConfig) -> UpdateCheckOutcome {
    let fail_count = cfg.update_fail_count.saturating_add(1);
    let backoff = update_backoff_secs_for_failure(fail_count);
    let until = now_unix_secs.saturating_add(backoff);
    UpdateCheckOutcome {
        state: UpdateState::Unavailable(message),
        attempted: true,
        checked_at_unix_secs: now_unix_secs,
        next_check_at_unix_secs: until,
        failed: true,
        next_fail_count: fail_count,
        next_backoff_until_unix_secs: until,
    }
}

fn success_outcome(state: UpdateState, now_unix_secs: u64) -> UpdateCheckOutcome {
    UpdateCheckOutcome {
        state,
        attempted: true,
        checked_at_unix_secs: now_unix_secs,
        next_check_at_unix_secs: now_unix_secs.saturating_add(AUTO_CHECK_COOLDOWN_SECS),
        failed: false,
        next_fail_count: 0,
        next_backoff_until_unix_secs: 0,
    }
}

fn evaluate_manifest_bytes(
    bytes: &[u8],
    current_version: &str,
    cfg: &AppConfig,
    manual: bool,
) -> Result<UpdateState, String> {
    let probe: SchemaVersionProbe = serde_json::from_slice(bytes)
        .map_err(|err| format!("invalid update manifest JSON: {err}"))?;

    let candidate = match probe.schema_version {
        SCHEMA_VERSION_V1 => Some(select_v1_candidate(bytes)?),
        SCHEMA_VERSION_V2 => select_v2_candidate(bytes, cfg.update_channel)?,
        other => {
            return Err(format!(
                "unsupported update manifest schema_version: {other}"
            ));
        }
    };

    let local_version = Version::parse(current_version.trim())
        .map_err(|err| format!("invalid current semver: {err}"))?;

    let Some(best) = candidate else {
        return Ok(UpdateState::UpToDate);
    };

    if best.semver <= local_version {
        return Ok(UpdateState::UpToDate);
    }

    if !manual && cfg.skipped_version.as_deref() == Some(best.version.as_str()) {
        return Ok(UpdateState::UpToDate);
    }

    Ok(UpdateState::Available(UpdateInfo {
        version: best.version,
        channel: best.channel,
        release_notes_url: best.release_notes_url,
        assets: best.assets,
        notes: best.notes,
    }))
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

pub(crate) fn decode_hex_32(hex: &str) -> Option<[u8; 32]> {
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

#[derive(Debug, Clone, Default, Deserialize)]
struct LocalizedNotesDto {
    #[serde(default)]
    added: Vec<String>,
    #[serde(default)]
    changed: Vec<String>,
    #[serde(default)]
    fixed: Vec<String>,
}

impl LocalizedNotesDto {
    fn into_domain(self) -> LocalizedReleaseNotes {
        fn clean(entries: Vec<String>) -> Vec<String> {
            entries
                .into_iter()
                .map(|entry| entry.trim().to_owned())
                .filter(|entry| !entry.is_empty())
                .collect()
        }
        LocalizedReleaseNotes {
            added: clean(self.added),
            changed: clean(self.changed),
            fixed: clean(self.fixed),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct UpdateNotesDto {
    #[serde(default)]
    version: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    en: Option<LocalizedNotesDto>,
    #[serde(rename = "zh-CN", default)]
    zh_cn: Option<LocalizedNotesDto>,
}

impl UpdateNotesDto {
    fn into_domain(self, expected_version: &str) -> Result<UpdateNotes, String> {
        let version = self.version.trim().to_owned();
        if version != expected_version {
            return Err("update manifest notes version does not match channel version".to_owned());
        }
        let en = self.en.unwrap_or_default().into_domain();
        let zh_cn = self.zh_cn.unwrap_or_default().into_domain();
        if en.is_empty() || zh_cn.is_empty() {
            return Err(
                "update manifest notes must include non-empty en and zh-CN entries".to_owned(),
            );
        }
        Ok(UpdateNotes {
            version,
            published_at: self.published_at.trim().to_owned(),
            en,
            zh_cn,
        })
    }
}

#[derive(Debug, Deserialize)]
struct ChannelEntryDto {
    version: String,
    #[serde(default)]
    release_notes_url: String,
    #[serde(default)]
    assets: BTreeMap<String, UpdateAssetDto>,
    #[serde(default)]
    notes: Option<UpdateNotesDto>,
}

struct ChannelCandidate {
    channel: UpdateChannel,
    version: String,
    semver: Version,
    release_notes_url: String,
    assets: BTreeMap<String, UpdateAsset>,
    notes: Option<UpdateNotes>,
}

impl ChannelEntryDto {
    fn into_candidate(self, channel: UpdateChannel) -> Result<ChannelCandidate, String> {
        let trimmed_version = self.version.trim().to_owned();
        let semver = Version::parse(&trimmed_version)
            .map_err(|err| format!("invalid manifest semver: {err}"))?;
        let notes = match self.notes {
            Some(dto) => Some(dto.into_domain(&trimmed_version)?),
            None => None,
        };
        let assets = self
            .assets
            .into_iter()
            .map(|(key, value)| (key, value.into_domain()))
            .collect();
        Ok(ChannelCandidate {
            channel,
            version: trimmed_version,
            semver,
            release_notes_url: self.release_notes_url,
            assets,
            notes,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_url_appends_sig_to_path_and_preserves_query_drops_fragment() {
        let plain = signature_url_for_manifest(
            "https://github.com/CodingRookie98/RookieView/releases/download/update-manifest/channels.json",
        )
        .ok()
        .map(|url| url.to_string());
        assert_eq!(
            plain.as_deref(),
            Some(
                "https://github.com/CodingRookie98/RookieView/releases/download/update-manifest/channels.json.sig"
            )
        );
        let query =
            signature_url_for_manifest("https://mirror.example.com/channels.json?token=abc#frag")
                .ok()
                .map(|url| url.to_string());
        assert_eq!(
            query.as_deref(),
            Some("https://mirror.example.com/channels.json.sig?token=abc")
        );
        assert!(signature_url_for_manifest("not a url").is_err());
    }
}
