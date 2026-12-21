// SPDX-License-Identifier: GPL-3.0-only
//! Windows WIC HEIF/HEVC runtime capability probe and HEIF-honest decoder wrapper.

use std::path::Path;
use std::sync::Arc;

use rv_core::{DecodedImage, FormatKind, ImageDecoder, ImageError};

/// COM class ID for the OS `Microsoft HEIF Decoder` WIC codec.
pub const MICROSOFT_HEIF_DECODER_CLSID: &str = "{E9A4A80A-44FE-4DE4-8971-7150B10A5199}";

/// Registry path under `HKEY_CLASSES_ROOT` for the OS HEIF decoder class.
pub const MICROSOFT_HEIF_DECODER_KEY: &str = "CLSID\\{E9A4A80A-44FE-4DE4-8971-7150B10A5199}";

/// Result of probing the operating system for a HEIF/HEVC decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeifRuntimeAvailability {
    /// The OS `Microsoft HEIF Decoder` COM class is registered.
    SystemExtensionInstalled,
    /// The COM class is not registered; the Microsoft HEIF/HEVC extensions are missing.
    ExtensionMissing,
    /// Non-Windows builds have no WIC runtime probe.
    UnsupportedPlatform,
}

impl HeifRuntimeAvailability {
    /// Honest, readable hint returned when a HEIF/HEIC image is opened.
    pub fn unsupported_message(self) -> &'static str {
        match self {
            Self::SystemExtensionInstalled => {
                "Microsoft HEIF decoder extension is installed on this system, but RookieView \
                 v0.2.0 only probes Windows WIC availability and does not decode HEIC pixels \
                 in-process yet; no bundled HEVC decoder is included"
            }
            Self::ExtensionMissing => {
                "Microsoft HEIF/HEVC extensions are not installed; even if installed from the \
                 Microsoft Store, RookieView v0.2.0 only probes Windows WIC availability and \
                 does not decode HEIC pixels in-process yet (no bundled HEVC decoder)"
            }
            Self::UnsupportedPlatform => {
                "HEIF/HEIC decoding is not built in on this platform; RookieView v0.2.0 only \
                 probes Windows WIC availability and does not decode HEIC pixels in-process yet \
                 (no bundled HEVC decoder)"
            }
        }
    }
}

/// Probe the operating system for the Microsoft HEIF decoder COM class.
#[cfg(target_os = "windows")]
pub fn probe_heif_availability() -> HeifRuntimeAvailability {
    use windows_sys::Win32::System::Registry::HKEY_CLASSES_ROOT;
    if registry_key_exists(HKEY_CLASSES_ROOT, MICROSOFT_HEIF_DECODER_KEY) {
        HeifRuntimeAvailability::SystemExtensionInstalled
    } else {
        HeifRuntimeAvailability::ExtensionMissing
    }
}

/// Non-Windows builds compile a safe stub with no WIC runtime probe.
#[cfg(not(target_os = "windows"))]
pub fn probe_heif_availability() -> HeifRuntimeAvailability {
    HeifRuntimeAvailability::UnsupportedPlatform
}

#[cfg(target_os = "windows")]
fn registry_key_exists(root: windows_sys::Win32::System::Registry::HKEY, subkey: &str) -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{KEY_READ, RegCloseKey, RegOpenKeyExW};
    let subkey_wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
    // SAFETY: `subkey_wide` is NUL-terminated and valid for this call; `key` is a valid
    // out-pointer that is closed below when the open succeeds.
    let status = unsafe { RegOpenKeyExW(root, subkey_wide.as_ptr(), 0, KEY_READ, &mut key) };
    if status != ERROR_SUCCESS {
        return false;
    }
    // SAFETY: `key` was opened successfully by `RegOpenKeyExW` and is not used afterwards.
    let _ = unsafe { RegCloseKey(key) };
    true
}

/// Lightweight [`ImageDecoder`] wrapper that gives HEIF/HEIC an honest readable hint.
pub struct WicHeifDecoder {
    inner: Arc<dyn ImageDecoder>,
    availability: HeifRuntimeAvailability,
}

impl WicHeifDecoder {
    /// Probe the OS once and wrap `inner`.
    pub fn new(inner: Arc<dyn ImageDecoder>) -> Self {
        Self::with_availability(inner, probe_heif_availability())
    }

    /// Wrap `inner` with an explicit availability (used by tests and the composition root).
    pub fn with_availability(
        inner: Arc<dyn ImageDecoder>,
        availability: HeifRuntimeAvailability,
    ) -> Self {
        Self {
            inner,
            availability,
        }
    }

    /// The probed runtime availability.
    pub fn availability(&self) -> HeifRuntimeAvailability {
        self.availability
    }

    fn heif_unsupported(&self) -> ImageError {
        ImageError::Unsupported(self.availability.unsupported_message().to_owned())
    }
}

fn looks_like_heif_ftyp(bytes: &[u8]) -> bool {
    const HEIF_BRANDS: [&[u8; 4]; 12] = [
        b"heic", b"heix", b"hevc", b"hevx", b"heif", b"hif1", b"mif1", b"msf1", b"heim", b"heis",
        b"hevm", b"hevs",
    ];
    if bytes.len() < 12 || bytes.get(4..8) != Some(b"ftyp".as_slice()) {
        return false;
    }
    let Some(size_raw) = bytes.get(0..4).and_then(|s| <[u8; 4]>::try_from(s).ok()) else {
        return false;
    };
    let size = u32::from_be_bytes(size_raw) as usize;
    let end = if size == 0 {
        bytes.len()
    } else {
        size.min(bytes.len())
    };
    let major = &bytes[8..12];
    if major == b"avif" || major == b"avis" {
        return false;
    }
    let mut has_heif = HEIF_BRANDS.iter().any(|b| b.as_slice() == major);
    let mut offset = 16usize;
    while offset + 4 <= end {
        let brand = &bytes[offset..offset + 4];
        if brand == b"avif" || brand == b"avis" {
            return false;
        }
        has_heif |= HEIF_BRANDS.iter().any(|b| b.as_slice() == brand);
        offset += 4;
    }
    has_heif
}

impl ImageDecoder for WicHeifDecoder {
    fn decode_path(&self, path: &Path) -> Result<DecodedImage, ImageError> {
        if FormatKind::from_path(path) == Some(FormatKind::Heif) {
            return Err(self.heif_unsupported());
        }
        self.inner.decode_path(path)
    }

    fn decode_bytes(
        &self,
        bytes: &[u8],
        declared: Option<FormatKind>,
    ) -> Result<DecodedImage, ImageError> {
        if declared == Some(FormatKind::Heif) || (declared.is_none() && looks_like_heif_ftyp(bytes))
        {
            return Err(self.heif_unsupported());
        }
        self.inner.decode_bytes(bytes, declared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct SpyDecoder {
        path_calls: AtomicUsize,
        bytes_calls: AtomicUsize,
    }

    impl ImageDecoder for SpyDecoder {
        fn decode_path(&self, _path: &Path) -> Result<DecodedImage, ImageError> {
            self.path_calls.fetch_add(1, Ordering::SeqCst);
            Ok(DecodedImage {
                width: 1,
                height: 1,
                rgba8: vec![1, 2, 3, 4],
                format: FormatKind::Png,
            })
        }

        fn decode_bytes(
            &self,
            _bytes: &[u8],
            declared: Option<FormatKind>,
        ) -> Result<DecodedImage, ImageError> {
            self.bytes_calls.fetch_add(1, Ordering::SeqCst);
            Ok(DecodedImage {
                width: 1,
                height: 1,
                rgba8: vec![1, 2, 3, 4],
                format: declared.unwrap_or(FormatKind::Png),
            })
        }
    }

    fn assert_unsupported_message(
        result: Result<DecodedImage, ImageError>,
        expected: &[&str],
    ) -> String {
        match result {
            Err(ImageError::Unsupported(message)) => {
                let lower = message.to_ascii_lowercase();
                for needle in expected {
                    assert!(
                        lower.contains(&needle.to_ascii_lowercase()),
                        "expected `{needle}` in `{message}`"
                    );
                }
                message
            }
            other => panic!("expected Unsupported error, got {other:?}"),
        }
    }

    #[test]
    fn missing_extension_hint_asks_for_microsoft_heif_and_hevc_extensions() {
        let inner = Arc::new(SpyDecoder::default());
        let decoder = WicHeifDecoder::with_availability(
            inner.clone() as Arc<dyn ImageDecoder>,
            HeifRuntimeAvailability::ExtensionMissing,
        );
        for name in ["photo.heic", "photo.HEIF", "photo.hif"] {
            let message = assert_unsupported_message(
                decoder.decode_path(Path::new(name)),
                &[
                    "microsoft",
                    "heif",
                    "hevc",
                    "only probes",
                    "does not decode",
                ],
            );
            assert!(message.contains("not installed"), "{message}");
        }
        assert_unsupported_message(
            decoder.decode_bytes(b"ftypheic", Some(FormatKind::Heif)),
            &["microsoft", "heif", "hevc", "does not decode"],
        );
        // Sniffed raw HEIF ftyp bytes also surface the probed hint without calling inner.
        let heif_ftyp = b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00mif1heic";
        assert_unsupported_message(
            decoder.decode_bytes(heif_ftyp, None),
            &["microsoft", "heif", "hevc", "only probes"],
        );
        assert_eq!(inner.path_calls.load(Ordering::SeqCst), 0);
        assert_eq!(inner.bytes_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn installed_extension_hint_reports_wic_probe_only_without_fake_decoding() {
        let inner = Arc::new(SpyDecoder::default());
        let decoder = WicHeifDecoder::with_availability(
            inner.clone() as Arc<dyn ImageDecoder>,
            HeifRuntimeAvailability::SystemExtensionInstalled,
        );
        let message = assert_unsupported_message(
            decoder.decode_path(Path::new("photo.heic")),
            &["wic", "probe", "not decode", "no bundled hevc"],
        );
        assert!(message.contains("installed"), "{message}");
        assert_unsupported_message(
            decoder.decode_bytes(b"ftypheic", Some(FormatKind::Heif)),
            &["wic", "probe"],
        );
        assert_eq!(inner.path_calls.load(Ordering::SeqCst), 0);
        assert_eq!(inner.bytes_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn non_heif_decode_requests_pass_through_to_inner_decoder() {
        let inner = Arc::new(SpyDecoder::default());
        let decoder = WicHeifDecoder::with_availability(
            inner.clone() as Arc<dyn ImageDecoder>,
            HeifRuntimeAvailability::ExtensionMissing,
        );
        let decoded = decoder
            .decode_path(Path::new("photo.png"))
            .expect("png passes through");
        assert_eq!(decoded.format, FormatKind::Png);
        let decoded = decoder
            .decode_bytes(b"png-bytes", Some(FormatKind::Png))
            .expect("declared png bytes pass through");
        assert_eq!(decoded.format, FormatKind::Png);
        let sniffed = decoder
            .decode_bytes(b"png-bytes", None)
            .expect("sniffed bytes pass through");
        assert_eq!(sniffed.format, FormatKind::Png);
        assert_eq!(inner.path_calls.load(Ordering::SeqCst), 1);
        assert_eq!(inner.bytes_calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn unsupported_platform_hint_is_readable_and_not_bundled() {
        let message = HeifRuntimeAvailability::UnsupportedPlatform.unsupported_message();
        let lower = message.to_ascii_lowercase();
        assert!(lower.contains("not built in"), "{message}");
        assert!(lower.contains("no bundled hevc"), "{message}");
    }

    #[test]
    fn probe_clsid_constant_matches_microsoft_heif_decoder_class() {
        assert_eq!(
            MICROSOFT_HEIF_DECODER_CLSID,
            "{E9A4A80A-44FE-4DE4-8971-7150B10A5199}"
        );
        assert_eq!(
            MICROSOFT_HEIF_DECODER_KEY,
            "CLSID\\{E9A4A80A-44FE-4DE4-8971-7150B10A5199}"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn registry_probe_detects_missing_clsid_key() {
        assert!(!registry_key_exists(
            windows_sys::Win32::System::Registry::HKEY_CLASSES_ROOT,
            "CLSID\\{00000000-0000-0000-0000-000000000000}"
        ));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_runtime_probe_returns_defined_availability() {
        let availability = probe_heif_availability();
        assert!(matches!(
            availability,
            HeifRuntimeAvailability::SystemExtensionInstalled
                | HeifRuntimeAvailability::ExtensionMissing
        ));
        let decoder = WicHeifDecoder::new(Arc::new(rv_image::DefaultDecoder));
        assert!(matches!(
            decoder.availability(),
            HeifRuntimeAvailability::SystemExtensionInstalled
                | HeifRuntimeAvailability::ExtensionMissing
        ));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn non_windows_probe_reports_unsupported_platform() {
        assert_eq!(
            probe_heif_availability(),
            HeifRuntimeAvailability::UnsupportedPlatform
        );
    }
}
