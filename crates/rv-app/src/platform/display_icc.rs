// SPDX-License-Identifier: GPL-3.0-only
//! Active-monitor ICC profile discovery with fail-closed sRGB fallback.
//!
//! Windows uses the already-locked windows-sys GDI/ColorSystem bindings:
//! GetActiveWindow -> MonitorFromWindow -> GetMonitorInfoW -> CreateDCW -> GetICMProfileW.
//! Non-Windows platforms return Unsupported without linking any extra system library, so
//! callers transparently fall back to sRGB.

use std::path::Path;
#[cfg(any(windows, test))]
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use std::time::{Duration, Instant};

use rv_core::MAX_ICC_PROFILE_BYTES;
use rv_image::color::parse_icc_profile;

/// Availability state of the active monitor's ICC profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MonitorIccState {
    /// A legible, size-capped ICC profile was loaded and parsed.
    Available,
    /// The OS reported no monitor profile path (or no active display was found).
    Missing,
    /// A profile path existed but the file was unreadable, oversized, or malformed ICC.
    Invalid,
    /// The platform exposes no ICC lookup path (Linux/other safe fallback to sRGB).
    #[default]
    Unsupported,
}

impl MonitorIccState {
    /// Stable lowercase label for diagnostics/logging.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Missing => "missing",
            Self::Invalid => "invalid",
            Self::Unsupported => "unsupported",
        }
    }
}

/// Safe snapshot of the active monitor ICC lookup result.
///
/// Raw filesystem paths are never exposed for diagnostics; only the redacted
/// `<redacted>.<ext>` form is retained in `redacted_path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorIccProfile {
    state: MonitorIccState,
    redacted_path: Option<String>,
    description: Option<String>,
    bytes: Option<Arc<[u8]>>,
}

impl Default for MonitorIccProfile {
    fn default() -> Self {
        Self::unavailable(MonitorIccState::Unsupported)
    }
}

impl MonitorIccProfile {
    /// Load and validate an ICC profile from a file (missing/malformed files fail closed).
    #[must_use]
    pub fn load_file(path: &Path) -> Self {
        load_monitor_icc_file(path)
    }

    /// Build an unavailable snapshot with the given state.
    #[must_use]
    pub fn unavailable(state: MonitorIccState) -> Self {
        Self {
            state,
            redacted_path: None,
            description: None,
            bytes: None,
        }
    }

    /// Whether a validated ICC profile is loaded and safe for color transforms.
    #[must_use]
    pub fn available(&self) -> bool {
        self.state == MonitorIccState::Available && self.bytes.is_some()
    }

    /// Availability classification.
    #[must_use]
    pub fn state(&self) -> MonitorIccState {
        self.state
    }

    /// Redacted profile path (`<redacted>.<ext>`), safe to include in diagnostics.
    #[must_use]
    pub fn redacted_path(&self) -> Option<&str> {
        self.redacted_path.as_deref()
    }

    /// Human-readable ICC profile description, if the parsed profile exposes one.
    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Validated ICC profile bytes for sRGB/monitor color transforms.
    #[must_use]
    pub fn bytes(&self) -> Option<&[u8]> {
        self.bytes.as_deref()
    }

    /// Shared validated ICC profile bytes.
    #[must_use]
    pub fn profile_bytes(&self) -> Option<Arc<[u8]>> {
        self.bytes.as_ref().map(Arc::clone)
    }

    /// Stable, path-redacted line appended to diagnostics summary.txt.
    #[must_use]
    pub fn diagnostics_line(&self) -> String {
        let mut line = format!("Monitor ICC: {}", self.state.as_str());
        if let Some(redacted) = &self.redacted_path {
            line.push_str(&format!(" (path {redacted})"));
        }
        if let Some(description) = &self.description {
            line.push_str(&format!(" [{description}]"));
        }
        line
    }
}

/// Redact an ICC profile path for diagnostics using the project-wide convention.
#[must_use]
pub fn redact_icc_path(path: &Path) -> String {
    crate::logging::redact_path_for_log(path, false)
}

/// Load and validate an ICC profile from a filesystem path with the 4 MiB ICC cap.
///
/// Missing, oversized, unreadable, or malformed files return an unavailable snapshot
/// (never an error containing the raw path), allowing callers to fall back to sRGB.
#[must_use]
pub fn load_monitor_icc_file(path: &Path) -> MonitorIccProfile {
    let redacted_path = Some(redact_icc_path(path));
    let metadata = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(_) => {
            return MonitorIccProfile {
                state: MonitorIccState::Missing,
                redacted_path,
                description: None,
                bytes: None,
            };
        }
    };
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_ICC_PROFILE_BYTES as u64 {
        return MonitorIccProfile {
            state: MonitorIccState::Invalid,
            redacted_path,
            description: None,
            bytes: None,
        };
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => {
            return MonitorIccProfile {
                state: MonitorIccState::Invalid,
                redacted_path,
                description: None,
                bytes: None,
            };
        }
    };
    validate_monitor_icc_bytes(bytes, redacted_path)
}

fn validate_monitor_icc_bytes(bytes: Vec<u8>, redacted_path: Option<String>) -> MonitorIccProfile {
    if bytes.len() > MAX_ICC_PROFILE_BYTES {
        return MonitorIccProfile {
            state: MonitorIccState::Invalid,
            redacted_path,
            description: None,
            bytes: None,
        };
    }
    match parse_icc_profile(&bytes) {
        Ok(guarded) => {
            let description = guarded.description().map(str::to_owned);
            MonitorIccProfile {
                state: MonitorIccState::Available,
                redacted_path,
                description,
                bytes: Some(Arc::from(bytes)),
            }
        }
        Err(_) => MonitorIccProfile {
            state: MonitorIccState::Invalid,
            redacted_path,
            description: None,
            bytes: None,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(windows, test))]
pub(crate) enum MonitorIccPathQuery {
    #[cfg(windows)]
    Found(PathBuf),
    Missing,
}

#[cfg(windows)]
fn query_active_monitor_icc_path() -> MonitorIccPathQuery {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
        MONITORINFOEXW, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::ColorSystem::GetICMProfileW;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    const DISPLAY_DRIVER: [u16; 8] = [
        b'D' as u16,
        b'I' as u16,
        b'S' as u16,
        b'P' as u16,
        b'L' as u16,
        b'A' as u16,
        b'Y' as u16,
        0,
    ];

    // SAFETY: All pointers passed to Win32 are valid for the duration of each call; GDI
    // handles are checked for null and the created DC is released with DeleteDC below.
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        let flags = if hwnd.is_null() {
            MONITOR_DEFAULTTOPRIMARY
        } else {
            MONITOR_DEFAULTTONEAREST
        };
        let monitor = MonitorFromWindow(hwnd, flags);
        if monitor.is_null() {
            return MonitorIccPathQuery::Missing;
        }
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) == 0 {
            return MonitorIccPathQuery::Missing;
        }
        let hdc = CreateDCW(
            DISPLAY_DRIVER.as_ptr(),
            info.szDevice.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
        );
        if hdc.is_null() {
            return MonitorIccPathQuery::Missing;
        }
        let result = (|| {
            let mut char_count: u32 = 0;
            let _ = GetICMProfileW(hdc, &mut char_count, std::ptr::null_mut());
            if char_count == 0 {
                return MonitorIccPathQuery::Missing;
            }
            for _ in 0..2 {
                let capacity = char_count.saturating_add(2);
                let mut buffer = vec![0u16; capacity as usize];
                let mut written = capacity;
                if GetICMProfileW(hdc, &mut written, buffer.as_mut_ptr()) != 0 {
                    let usable = written.min(capacity) as usize;
                    let end = buffer[..usable]
                        .iter()
                        .position(|&unit| unit == 0)
                        .unwrap_or(usable);
                    if end == 0 {
                        return MonitorIccPathQuery::Missing;
                    }
                    let wide = std::ffi::OsString::from_wide(&buffer[..end]);
                    return MonitorIccPathQuery::Found(PathBuf::from(wide));
                }
                if written <= char_count {
                    break;
                }
                char_count = written;
            }
            MonitorIccPathQuery::Missing
        })();
        let _ = DeleteDC(hdc);
        result
    }
}

/// Probe the active monitor's ICC profile through the OS.
#[must_use]
#[cfg(windows)]
pub fn probe_active_monitor_icc() -> MonitorIccProfile {
    probe_with(query_active_monitor_icc_path)
}

/// Probe the active monitor's ICC profile through the OS.
/// Non-Windows platforms have no active-monitor ICC integration and fail safely to sRGB.
#[must_use]
#[cfg(not(windows))]
pub fn probe_active_monitor_icc() -> MonitorIccProfile {
    MonitorIccProfile::unavailable(MonitorIccState::Unsupported)
}

#[cfg(any(windows, test))]
fn probe_with(query: impl FnOnce() -> MonitorIccPathQuery) -> MonitorIccProfile {
    match query() {
        #[cfg(windows)]
        MonitorIccPathQuery::Found(path) => load_monitor_icc_file(&path),
        MonitorIccPathQuery::Missing => MonitorIccProfile::unavailable(MonitorIccState::Missing),
    }
}

#[cfg(windows)]
pub struct MonitorIccCache {
    inner: Mutex<MonitorIccCacheState>,
    refresh_interval: Duration,
    query: Arc<dyn Fn() -> MonitorIccPathQuery + Send + Sync>,
}

/// Non-Windows fallback: no OS monitor ICC lookup or cache state is needed.
#[cfg(not(windows))]
#[derive(Default)]
pub struct MonitorIccCache {
    _private: (),
}

#[cfg(windows)]
#[derive(Debug, Default)]
struct MonitorIccCacheState {
    last_query: Option<Instant>,
    profile: Option<MonitorIccProfile>,
}

#[cfg(windows)]
impl Default for MonitorIccCache {
    fn default() -> Self {
        Self {
            inner: Mutex::new(MonitorIccCacheState::default()),
            refresh_interval: Duration::from_secs(2),
            query: Arc::new(query_active_monitor_icc_path),
        }
    }
}

impl MonitorIccCache {
    /// Create a new empty monitor-ICC cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(all(test, windows))]
    pub(crate) fn with_query(
        query: Arc<dyn Fn() -> MonitorIccPathQuery + Send + Sync>,
        refresh_interval: Duration,
    ) -> Self {
        Self {
            inner: Mutex::new(MonitorIccCacheState::default()),
            refresh_interval,
            query,
        }
    }

    /// Refresh from the OS and return the current profile snapshot.
    #[must_use]
    pub fn current(&self) -> MonitorIccProfile {
        self.current_for_platform()
    }

    #[cfg(windows)]
    fn current_for_platform(&self) -> MonitorIccProfile {
        let now = Instant::now();
        {
            let guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(last_query) = guard.last_query
                && now.duration_since(last_query) < self.refresh_interval
                && let Some(profile) = guard.profile.as_ref()
            {
                return profile.clone();
            }
        }
        let path_query = (self.query)();
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match path_query {
            MonitorIccPathQuery::Found(path) => {
                let profile = load_monitor_icc_file(&path);
                guard.profile = Some(profile.clone());
                guard.last_query = Some(now);
                profile
            }
            MonitorIccPathQuery::Missing => {
                let profile = MonitorIccProfile::unavailable(MonitorIccState::Missing);
                guard.profile = Some(profile.clone());
                guard.last_query = Some(now);
                profile
            }
        }
    }

    #[cfg(not(windows))]
    fn current_for_platform(&self) -> MonitorIccProfile {
        MonitorIccProfile::unavailable(MonitorIccState::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(label: &str, extension: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        std::env::temp_dir().join(format!(
            "rv-display-icc-{label}-{}-{nanos}.{extension}",
            std::process::id()
        ))
    }

    #[test]
    fn valid_profile_file_loads_and_redacts_parent_directories() {
        let profile = moxcms::ColorProfile::new_display_p3()
            .encode()
            .unwrap_or_else(|error| panic!("encode P3 fixture: {error}"));
        let directory = std::env::temp_dir().join("RV_SECRET_CALIBRATION_DIR");
        let path = directory.join("private_display_profile.icm");
        std::fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("mkdir: {error}"));
        std::fs::write(&path, &profile).unwrap_or_else(|error| panic!("write icc: {error}"));

        let info = load_monitor_icc_file(&path);
        assert_eq!(info.state(), MonitorIccState::Available);
        assert!(info.available());
        assert_eq!(info.bytes(), Some(profile.as_slice()));
        assert_eq!(info.description(), Some("Display P3"));
        assert_eq!(info.redacted_path(), Some("<redacted>.icm"));
        let line = info.diagnostics_line();
        assert!(line.contains("available"), "{line}");
        assert!(!line.contains("RV_SECRET_CALIBRATION_DIR"), "{line}");
        assert!(!line.contains("private_display_profile"), "{line}");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn missing_invalid_oversized_and_directory_paths_fail_closed_without_leaking_path() {
        let secret_dir = std::env::temp_dir().join("RV_SECRET_ICC_PARENT");
        let missing = secret_dir.join("missing_monitor.icc");
        let info = load_monitor_icc_file(&missing);
        assert_eq!(info.state(), MonitorIccState::Missing);
        assert!(!info.available());
        assert!(info.bytes().is_none());
        assert_eq!(info.redacted_path(), Some("<redacted>.icc"));
        assert!(!info.diagnostics_line().contains("RV_SECRET_ICC_PARENT"));

        let malformed_path = temp_path("malformed", "icc");
        std::fs::write(&malformed_path, b"definitely not an ICC profile")
            .unwrap_or_else(|error| panic!("write malformed: {error}"));
        let info = load_monitor_icc_file(&malformed_path);
        assert_eq!(info.state(), MonitorIccState::Invalid);
        assert!(!info.available());
        assert!(info.bytes().is_none());
        assert!(!info.diagnostics_line().contains("definitely"));
        let _ = std::fs::remove_file(&malformed_path);

        let oversized_path = temp_path("oversized", "icc");
        let oversized = vec![0u8; MAX_ICC_PROFILE_BYTES + 1];
        std::fs::write(&oversized_path, oversized)
            .unwrap_or_else(|error| panic!("write oversized: {error}"));
        let info = load_monitor_icc_file(&oversized_path);
        assert_eq!(info.state(), MonitorIccState::Invalid);
        assert!(!info.available());
        let _ = std::fs::remove_file(&oversized_path);

        let directory = std::env::temp_dir().join("RV_SECRET_ICC_DIRECTORY");
        std::fs::create_dir_all(&directory).unwrap_or_else(|error| panic!("mkdir: {error}"));
        let info = load_monitor_icc_file(&directory);
        assert_eq!(info.state(), MonitorIccState::Invalid);
        assert!(!info.available());
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn probe_paths_map_missing_and_unsupported_to_unavailable_profiles() {
        assert_eq!(
            probe_with(|| MonitorIccPathQuery::Missing).state(),
            MonitorIccState::Missing
        );
        assert!(!MonitorIccProfile::unavailable(MonitorIccState::Unsupported).available());
        assert!(!MonitorIccProfile::default().available());
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_probe_degrades_to_unsupported_without_panicking() {
        let info = probe_active_monitor_icc();
        assert_eq!(info.state(), MonitorIccState::Unsupported);
        assert!(!info.available());
        assert!(info.bytes().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_active_monitor_probe_uses_get_icm_profile_and_degrades_safely() {
        let info = probe_active_monitor_icc();
        match info.state() {
            MonitorIccState::Available => {
                let bytes = info.bytes().unwrap_or(&[]);
                assert!(!bytes.is_empty());
                assert!(parse_icc_profile(bytes).is_ok());
                assert!(
                    info.diagnostics_line()
                        .starts_with("Monitor ICC: available")
                );
            }
            MonitorIccState::Missing | MonitorIccState::Invalid => {
                assert!(!info.available());
            }
            MonitorIccState::Unsupported => {
                panic!("Windows should invoke GetICMProfileW and return Available/Missing/Invalid");
            }
        }
        let cache = MonitorIccCache::new();
        let first = cache.current();
        let second = cache.current();
        assert_eq!(first, second);
        eprintln!("[display_icc] active probe: {}", info.diagnostics_line());
    }
    #[test]
    #[cfg(windows)]
    fn cache_ttl_avoids_requerying_icc_and_refreshes_periodically() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let bytes = moxcms::ColorProfile::new_display_p3()
            .encode()
            .unwrap_or_else(|error| panic!("encode P3 fixture: {error}"));
        let path = temp_path("ttl_cache", "icc");
        std::fs::write(&path, &bytes).unwrap_or_else(|error| panic!("write icc: {error}"));
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_query = Arc::clone(&calls);
        let path_for_query = path.clone();
        let cache = MonitorIccCache::with_query(
            Arc::new(move || {
                calls_for_query.fetch_add(1, Ordering::SeqCst);
                MonitorIccPathQuery::Found(path_for_query.clone())
            }),
            Duration::from_millis(40),
        );
        let first = cache.current();
        let second = cache.current();
        assert!(first.available());
        assert_eq!(first, second);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "TTL hit must not re-query OS"
        );
        std::thread::sleep(Duration::from_millis(70));
        let third = cache.current();
        assert_eq!(third, first);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "expired TTL must refresh once"
        );
        let _ = std::fs::remove_file(&path);
    }
}
