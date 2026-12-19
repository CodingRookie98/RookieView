// SPDX-License-Identifier: GPL-3.0-only
//! Streaming update asset downloader with manual per-hop HTTPS allow-list redirect checks,
//! progress reporting, cancellation, exact size verification, and SHA-256 verification.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rv_core::UpdateAsset;
use sha2::{Digest, Sha256};
use url::Url;

use super::client::{decode_hex_32, is_allowed_update_host};

/// Default whole-request timeout for asset downloads.
pub const DEFAULT_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// Hard upper bound for downloadable update assets (512 MiB).
pub const MAX_UPDATE_ASSET_BYTES: u64 = 512 * 1024 * 1024;
/// Default maximum redirect hops for asset downloads.
pub const MAX_DOWNLOAD_REDIRECTS: usize = 8;
const READ_CHUNK_BYTES: usize = 64 * 1024;

/// Failure taxonomy for verified update downloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    InvalidUrl(String),
    HostNotAllowed(String),
    InvalidAsset(String),
    TooManyRedirects,
    HttpStatus(u16),
    Transport(String),
    SizeMismatch { expected: u64, actual: u64 },
    Sha256Mismatch,
    TooLarge,
    Cancelled,
    Io(String),
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(msg) => write!(f, "invalid update asset URL: {msg}"),
            Self::HostNotAllowed(host) => {
                write!(f, "update asset host is not allow-listed: {host}")
            }
            Self::InvalidAsset(msg) => write!(f, "invalid update asset metadata: {msg}"),
            Self::TooManyRedirects => write!(f, "update asset download exceeded redirect limit"),
            Self::HttpStatus(status) => write!(f, "update asset request failed with HTTP {status}"),
            Self::Transport(msg) => write!(f, "update asset transport error: {msg}"),
            Self::SizeMismatch { expected, actual } => {
                write!(
                    f,
                    "update asset size mismatch: expected {expected} bytes, got {actual}"
                )
            }
            Self::Sha256Mismatch => write!(f, "update asset SHA-256 verification failed"),
            Self::TooLarge => write!(f, "update asset exceeded expected size"),
            Self::Cancelled => write!(f, "update asset download cancelled"),
            Self::Io(msg) => write!(f, "update asset I/O error: {msg}"),
        }
    }
}

impl std::error::Error for DownloadError {}

/// Single-hop HTTP response returned by a [`DownloadTransport`].
pub struct AssetHttpResponse {
    pub status: u16,
    pub location: Option<String>,
    pub content_length: Option<u64>,
    pub body: Box<dyn Read + Send>,
}

/// Transport seam that performs a single HTTPS GET without following redirects.
pub trait DownloadTransport: Send + Sync {
    /// Opens `url` and returns the status, headers, and streaming body.
    fn open(&self, url: &str, timeout: Duration) -> Result<AssetHttpResponse, String>;
}

/// Synchronous `ureq` transport with automatic redirect-following disabled.
#[derive(Debug, Default, Clone, Copy)]
pub struct UreqDownloadTransport;

impl DownloadTransport for UreqDownloadTransport {
    fn open(&self, url: &str, timeout: Duration) -> Result<AssetHttpResponse, String> {
        let tls_config = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(timeout))
            .tls_config(tls_config)
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let response = agent.get(url).call().map_err(|err| err.to_string())?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let content_length = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|raw| raw.trim().parse::<u64>().ok());
        let body: Box<dyn Read + Send> = Box::new(response.into_body().into_reader());
        Ok(AssetHttpResponse {
            status,
            location,
            content_length,
            body,
        })
    }
}

/// Options controlling update asset download validation.
#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub timeout: Duration,
    pub max_redirects: usize,
    /// Extra allowed hosts (normally the configured manifest's own host).
    pub extra_allowed_hosts: Vec<String>,
    pub max_bytes: u64,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_DOWNLOAD_TIMEOUT,
            max_redirects: MAX_DOWNLOAD_REDIRECTS,
            extra_allowed_hosts: Vec::new(),
            max_bytes: MAX_UPDATE_ASSET_BYTES,
        }
    }
}

/// Validates an asset/destination URL: HTTPS, no credentials, allow-listed host.
pub fn validate_download_url(
    raw: &str,
    extra_allowed_hosts: &[String],
) -> Result<Url, DownloadError> {
    let url = Url::parse(raw.trim()).map_err(|err| DownloadError::InvalidUrl(err.to_string()))?;
    if url.scheme() != "https" {
        return Err(DownloadError::InvalidUrl(
            "https scheme required".to_owned(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(DownloadError::InvalidUrl(
            "credentials are not allowed in URLs".to_owned(),
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| DownloadError::InvalidUrl("missing host".to_owned()))?;
    if !is_allowed_update_host(host, extra_allowed_hosts) {
        return Err(DownloadError::HostNotAllowed(host.to_owned()));
    }
    Ok(url)
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn discard_part(part_path: &Path, error: DownloadError, file: File) -> DownloadError {
    drop(file);
    let _ = fs::remove_file(part_path);
    error
}

/// Downloads `asset` to `destination`, streaming progress and validating every redirect hop,
/// exact byte size, and SHA-256 before atomically moving the verified file into place.
///
/// A partial `.part` file is never left behind on failure or cancellation.
pub fn download_and_verify<T: DownloadTransport + ?Sized>(
    transport: &T,
    asset: &UpdateAsset,
    destination: &Path,
    options: &DownloadOptions,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, DownloadError> {
    let Some(expected_hash) = decode_hex_32(asset.sha256.trim()) else {
        return Err(DownloadError::InvalidAsset(
            "sha256 must be 64 hex characters".to_owned(),
        ));
    };
    if asset.size == 0 {
        return Err(DownloadError::InvalidAsset(
            "asset size must be positive".to_owned(),
        ));
    }
    if asset.size > options.max_bytes {
        return Err(DownloadError::TooLarge);
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(DownloadError::Cancelled);
    }

    let mut current = validate_download_url(&asset.url, &options.extra_allowed_hosts)?;
    let mut redirects = 0usize;
    let response = loop {
        let response = transport
            .open(current.as_str(), options.timeout)
            .map_err(DownloadError::Transport)?;
        match response.status {
            301 | 302 | 303 | 307 | 308 => {
                let location = response.location.ok_or_else(|| {
                    DownloadError::Transport("redirect response missing Location".to_owned())
                })?;
                if redirects >= options.max_redirects {
                    return Err(DownloadError::TooManyRedirects);
                }
                redirects += 1;
                let next = current
                    .join(&location)
                    .map_err(|err| DownloadError::InvalidUrl(err.to_string()))?;
                current = validate_download_url(next.as_str(), &options.extra_allowed_hosts)?;
            }
            200..=299 => break response,
            status => return Err(DownloadError::HttpStatus(status)),
        }
    };

    if let Some(length) = response.content_length
        && length != asset.size
    {
        return Err(DownloadError::SizeMismatch {
            expected: asset.size,
            actual: length,
        });
    }

    if let Some(parent) = destination.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| DownloadError::Io(err.to_string()))?;
    }
    let part_path = append_suffix(destination, ".part");
    let mut file = File::create(&part_path).map_err(|err| DownloadError::Io(err.to_string()))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut buffer = [0u8; READ_CHUNK_BYTES];
    let mut body = response.body;
    progress(0, asset.size);

    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(discard_part(&part_path, DownloadError::Cancelled, file));
        }
        let read = match body.read(&mut buffer) {
            Ok(read) => read,
            Err(err) => {
                return Err(discard_part(
                    &part_path,
                    DownloadError::Io(err.to_string()),
                    file,
                ));
            }
        };
        if read == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(read as u64);
        if downloaded > asset.size {
            return Err(discard_part(&part_path, DownloadError::TooLarge, file));
        }
        hasher.update(&buffer[..read]);
        if let Err(err) = file.write_all(&buffer[..read]) {
            return Err(discard_part(
                &part_path,
                DownloadError::Io(err.to_string()),
                file,
            ));
        }
        progress(downloaded, asset.size);
    }

    if let Err(err) = file.flush().and_then(|_| file.sync_all()) {
        return Err(discard_part(
            &part_path,
            DownloadError::Io(err.to_string()),
            file,
        ));
    }
    drop(file);

    if downloaded != asset.size {
        let _ = fs::remove_file(&part_path);
        return Err(DownloadError::SizeMismatch {
            expected: asset.size,
            actual: downloaded,
        });
    }
    let digest = hasher.finalize();
    if digest.as_slice() != expected_hash.as_slice() {
        let _ = fs::remove_file(&part_path);
        return Err(DownloadError::Sha256Mismatch);
    }
    if destination.exists() {
        fs::remove_file(destination).map_err(|err| DownloadError::Io(err.to_string()))?;
    }
    fs::rename(&part_path, destination).map_err(|err| {
        let _ = fs::remove_file(&part_path);
        DownloadError::Io(err.to_string())
    })?;
    Ok(destination.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::Cursor;
    use std::sync::Mutex;

    struct MockTransport {
        routes: Mutex<std::collections::HashMap<String, VecDeque<MockReply>>>,
        opened: Mutex<Vec<String>>,
    }

    enum MockReply {
        Redirect(u16, String),
        Ok {
            body: Vec<u8>,
            content_length: Option<u64>,
        },
        Status(u16),
    }

    impl MockTransport {
        fn new() -> Self {
            Self {
                routes: Mutex::new(std::collections::HashMap::new()),
                opened: Mutex::new(Vec::new()),
            }
        }

        fn route(&self, url: &str, reply: MockReply) {
            if let Ok(mut routes) = self.routes.lock() {
                routes.entry(url.to_owned()).or_default().push_back(reply);
            }
        }

        fn opened(&self) -> Vec<String> {
            self.opened
                .lock()
                .map(|guard| guard.clone())
                .unwrap_or_default()
        }
    }

    impl DownloadTransport for MockTransport {
        fn open(&self, url: &str, _timeout: Duration) -> Result<AssetHttpResponse, String> {
            if let Ok(mut opened) = self.opened.lock() {
                opened.push(url.to_owned());
            }
            let mut routes = self.routes.lock().map_err(|_| "poisoned".to_owned())?;
            let queue = routes
                .get_mut(url)
                .ok_or_else(|| format!("unexpected URL: {url}"))?;
            let reply = queue
                .pop_front()
                .ok_or_else(|| "route exhausted".to_owned())?;
            match reply {
                MockReply::Redirect(status, location) => Ok(AssetHttpResponse {
                    status,
                    location: Some(location),
                    content_length: None,
                    body: Box::new(Cursor::new(Vec::new())),
                }),
                MockReply::Ok {
                    body,
                    content_length,
                } => {
                    let len = content_length.unwrap_or(body.len() as u64);
                    Ok(AssetHttpResponse {
                        status: 200,
                        location: None,
                        content_length: Some(len),
                        body: Box::new(Cursor::new(body)),
                    })
                }
                MockReply::Status(status) => Ok(AssetHttpResponse {
                    status,
                    location: None,
                    content_length: None,
                    body: Box::new(Cursor::new(Vec::new())),
                }),
            }
        }
    }

    fn sha256_hex(data: &[u8]) -> String {
        let digest = Sha256::digest(data);
        let mut out = String::with_capacity(64);
        for byte in digest {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    }

    fn asset(url: &str, body: &[u8]) -> UpdateAsset {
        UpdateAsset {
            url: url.to_owned(),
            sha256: sha256_hex(body),
            size: body.len() as u64,
        }
    }

    fn temp_dest(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("rv-dl-{label}-{}-{nanos}", std::process::id()))
            .join("asset.bin")
    }

    #[test]
    fn download_streams_progress_verifies_and_moves_into_place() {
        let body = vec![42u8; 150_000];
        let url = "https://github.com/CodingRookie98/RookieView/releases/download/v0.1.2/a.exe";
        let dest = temp_dest("ok");
        let mock = MockTransport::new();
        mock.route(
            url,
            MockReply::Ok {
                body: body.clone(),
                content_length: None,
            },
        );
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        let mut progress = |downloaded: u64, total: u64| events.push((downloaded, total));
        let result = download_and_verify(
            &mock,
            &asset(url, &body),
            &dest,
            &DownloadOptions::default(),
            &cancel,
            &mut progress,
        );
        assert_eq!(result, Ok(dest.clone()));
        match fs::read(&dest) {
            Ok(bytes) => assert_eq!(bytes, body),
            Err(err) => panic!("failed to read downloaded file: {err}"),
        }
        assert!(!append_suffix(&dest, ".part").exists());
        assert_eq!(events.first().copied(), Some((0, 150_000)));
        assert_eq!(events.last().copied(), Some((150_000, 150_000)));
        assert!(events.windows(2).all(|w| w[0].0 <= w[1].0));
        let _ = fs::remove_dir_all(dest.parent().unwrap_or(Path::new(".")));
    }

    #[test]
    fn redirects_to_allowlisted_hosts_are_followed_per_hop() {
        let body = b"verified".to_vec();
        let start = "https://github.com/CodingRookie98/RookieView/releases/download/v0.1.2/a.exe";
        let cdn = "https://objects.githubusercontent.com/signed/asset";
        let final_url = "https://release-assets.githubusercontent.com/final/asset";
        let dest = temp_dest("redirect");
        let mock = MockTransport::new();
        mock.route(start, MockReply::Redirect(302, cdn.to_owned()));
        mock.route(cdn, MockReply::Redirect(307, final_url.to_owned()));
        mock.route(
            final_url,
            MockReply::Ok {
                body: body.clone(),
                content_length: None,
            },
        );
        let result = download_and_verify(
            &mock,
            &asset(start, &body),
            &dest,
            &DownloadOptions::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        assert_eq!(result, Ok(dest.clone()));
        assert_eq!(
            mock.opened(),
            vec![start.to_owned(), cdn.to_owned(), final_url.to_owned()]
        );
        let _ = fs::remove_dir_all(dest.parent().unwrap_or(Path::new(".")));
    }

    #[test]
    fn redirect_to_foreign_host_or_http_downgrade_is_rejected_before_request() {
        let body = b"payload".to_vec();
        let start = "https://github.com/a/b.exe";
        for (label, location) in [
            ("host", "https://evil.example.com/a.exe"),
            ("http", "http://objects.githubusercontent.com/a.exe"),
            ("creds", "https://user:pass@github.com/a.exe"),
        ] {
            let dest = temp_dest(label);
            let mock = MockTransport::new();
            mock.route(start, MockReply::Redirect(302, location.to_owned()));
            let err = download_and_verify(
                &mock,
                &asset(start, &body),
                &dest,
                &DownloadOptions::default(),
                &AtomicBool::new(false),
                &mut |_, _| {},
            )
            .unwrap_err();
            assert!(matches!(
                err,
                DownloadError::HostNotAllowed(_) | DownloadError::InvalidUrl(_)
            ));
            assert_eq!(mock.opened(), vec![start.to_owned()]);
            assert!(!dest.exists());
        }
    }

    #[test]
    fn redirect_loops_are_bounded() {
        let body = b"x".to_vec();
        let start = "https://github.com/loop";
        let mock = MockTransport::new();
        for _ in 0..10 {
            mock.route(start, MockReply::Redirect(302, start.to_owned()));
        }
        let options = DownloadOptions {
            max_redirects: 3,
            ..DownloadOptions::default()
        };
        let err = download_and_verify(
            &mock,
            &asset(start, &body),
            &temp_dest("loop"),
            &options,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, DownloadError::TooManyRedirects);
        assert_eq!(mock.opened().len(), 4);
    }

    #[test]
    fn size_and_hash_failures_leave_no_destination_or_partial_file() {
        let start = "https://github.com/asset";
        let good = b"hello world".to_vec();
        let dest = temp_dest("mismatch");

        let mock = MockTransport::new();
        mock.route(
            start,
            MockReply::Ok {
                body: b"short".to_vec(),
                content_length: None,
            },
        );
        let err = download_and_verify(
            &mock,
            &asset(start, &good),
            &dest,
            &DownloadOptions::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(matches!(err, DownloadError::SizeMismatch { .. }));
        assert!(!dest.exists());
        assert!(!append_suffix(&dest, ".part").exists());

        let mock = MockTransport::new();
        mock.route(
            start,
            MockReply::Ok {
                body: b"hello worlX".to_vec(),
                content_length: None,
            },
        );
        let err = download_and_verify(
            &mock,
            &asset(start, &good),
            &dest,
            &DownloadOptions::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, DownloadError::Sha256Mismatch);
        assert!(!dest.exists());
        assert!(!append_suffix(&dest, ".part").exists());

        let mock = MockTransport::new();
        mock.route(
            start,
            MockReply::Ok {
                body: good.clone(),
                content_length: Some(999),
            },
        );
        let err = download_and_verify(
            &mock,
            &asset(start, &good),
            &dest,
            &DownloadOptions::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(matches!(err, DownloadError::SizeMismatch { .. }));
        assert!(!dest.exists());
    }

    #[test]
    fn oversized_body_and_http_errors_are_rejected() {
        let start = "https://github.com/asset";
        let good = b"abc".to_vec();
        let dest = temp_dest("oversize");

        let mock = MockTransport::new();
        mock.route(
            start,
            MockReply::Ok {
                body: b"abcd".to_vec(),
                content_length: Some(3),
            },
        );
        let err = download_and_verify(
            &mock,
            &asset(start, &good),
            &dest,
            &DownloadOptions::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, DownloadError::TooLarge);
        assert!(!dest.exists());

        let mock = MockTransport::new();
        mock.route(start, MockReply::Status(404));
        let err = download_and_verify(
            &mock,
            &asset(start, &good),
            &dest,
            &DownloadOptions::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, DownloadError::HttpStatus(404));
    }

    #[test]
    fn cancellation_before_and_during_stream_removes_partial_files() {
        let start = "https://github.com/asset";
        let body = vec![7u8; 200_000];
        let dest = temp_dest("cancel");
        let mock = MockTransport::new();
        mock.route(
            start,
            MockReply::Ok {
                body: body.clone(),
                content_length: None,
            },
        );
        let cancel = AtomicBool::new(true);
        let err = download_and_verify(
            &mock,
            &asset(start, &body),
            &dest,
            &DownloadOptions::default(),
            &cancel,
            &mut |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err, DownloadError::Cancelled);
        assert!(mock.opened().is_empty());

        let mock = MockTransport::new();
        mock.route(
            start,
            MockReply::Ok {
                body: body.clone(),
                content_length: None,
            },
        );
        let cancel = AtomicBool::new(false);
        let mut progress = |downloaded: u64, _total: u64| {
            if downloaded > 0 {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        let err = download_and_verify(
            &mock,
            &asset(start, &body),
            &dest,
            &DownloadOptions::default(),
            &cancel,
            &mut progress,
        )
        .unwrap_err();
        assert_eq!(err, DownloadError::Cancelled);
        assert!(!dest.exists());
        assert!(!append_suffix(&dest, ".part").exists());
    }

    #[test]
    fn url_validation_requires_https_and_allowlisted_hosts() {
        assert!(validate_download_url("http://github.com/a", &[]).is_err());
        assert!(matches!(
            validate_download_url("https://evil.example/a", &[]),
            Err(DownloadError::HostNotAllowed(_))
        ));
        assert!(matches!(
            validate_download_url("https://user@github.com/a", &[]),
            Err(DownloadError::InvalidUrl(_))
        ));
        assert!(validate_download_url("https://github.com/a", &[]).is_ok());
        assert!(validate_download_url("https://objects.githubusercontent.com/a", &[]).is_ok());
        let extra = vec!["downloads.example.internal".to_owned()];
        assert!(validate_download_url("https://downloads.example.internal/a", &extra).is_ok());
        assert!(validate_download_url("https://sub.downloads.example.internal/a", &extra).is_err());
    }
}
