// SPDX-License-Identifier: GPL-3.0-only
//! Debug-only (`test-update-override` feature) update-check injection for H1-H3 QA.
//!
//! The release binary compiles this module out completely; the compile-time guard in
//! `main.rs` plus the byte-scan release gate forbid ever enabling it in release builds.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use rv_app::updater::{ManifestTransport, UpdateChecker, UreqTransport};
use rv_core::{AppConfig, UpdateCheckOutcome};

struct LocalFileManifestTransport {
    manifest_path: PathBuf,
}

impl LocalFileManifestTransport {
    fn new(manifest_path: PathBuf) -> Self {
        Self { manifest_path }
    }

    fn signature_path(&self) -> PathBuf {
        let mut raw = self.manifest_path.as_os_str().to_os_string();
        raw.push(".sig");
        PathBuf::from(raw)
    }
}

fn read_capped(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        format!(
            "local update file metadata failed {}: {error}",
            path.display()
        )
    })?;
    if metadata.len() > u64::try_from(max_bytes).unwrap_or(u64::MAX) {
        return Err(format!(
            "local update file {} exceeds maximum size of {max_bytes} bytes",
            path.display()
        ));
    }
    let file = File::open(path)
        .map_err(|error| format!("local update file open failed {}: {error}", path.display()))?;
    let mut reader = file.take(u64::try_from(max_bytes.saturating_add(1)).unwrap_or(u64::MAX));
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(0));
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| format!("local update file read failed {}: {error}", path.display()))?;
    if bytes.len() > max_bytes {
        return Err(format!(
            "local update file {} exceeds maximum size of {max_bytes} bytes",
            path.display()
        ));
    }
    Ok(bytes)
}

impl ManifestTransport for LocalFileManifestTransport {
    fn fetch_manifest_bytes(
        &self,
        _url: &str,
        max_bytes: usize,
        _timeout: std::time::Duration,
    ) -> Result<Vec<u8>, String> {
        read_capped(&self.manifest_path, max_bytes)
    }

    fn fetch_signature_bytes(
        &self,
        _url: &str,
        max_bytes: usize,
        _timeout: std::time::Duration,
    ) -> Result<Vec<u8>, String> {
        read_capped(&self.signature_path(), max_bytes)
    }
}

fn check_with_transport<T: ManifestTransport>(
    transport: T,
    current_version: &str,
    cfg: &AppConfig,
    manual: bool,
) -> UpdateCheckOutcome {
    match std::env::var_os("RV_TEST_UPDATE_PUBLIC_KEY_B64") {
        Some(key) => {
            let key = key.to_string_lossy();
            UpdateChecker::with_public_key_b64(transport, key.as_ref()).check(
                current_version,
                cfg,
                manual,
            )
        }
        None => UpdateChecker::new(transport).check(current_version, cfg, manual),
    }
}

pub(crate) fn check_update(
    current_version: &str,
    cfg: &AppConfig,
    manual: bool,
) -> UpdateCheckOutcome {
    match std::env::var_os("RV_TEST_UPDATE_MANIFEST_FILE") {
        Some(path) => check_with_transport(
            LocalFileManifestTransport::new(PathBuf::from(path)),
            current_version,
            cfg,
            manual,
        ),
        None => check_with_transport(UreqTransport, current_version, cfg, manual),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn local_transport_reads_manifest_and_sibling_signature_with_cap() {
        let dir = std::env::temp_dir().join(format!(
            "rv-app-updater-override-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("create temp dir: {error}"));
        let manifest = dir.join("channels.json");
        let signature = dir.join("channels.json.sig");
        std::fs::write(&manifest, b"manifest-bytes")
            .unwrap_or_else(|error| panic!("write manifest: {error}"));
        std::fs::write(&signature, b"signature-bytes")
            .unwrap_or_else(|error| panic!("write signature: {error}"));
        let transport = LocalFileManifestTransport::new(manifest);
        assert_eq!(transport.signature_path(), signature);
        assert_eq!(
            transport
                .fetch_manifest_bytes(
                    "https://example.invalid/channels.json",
                    64,
                    Duration::from_secs(1)
                )
                .unwrap_or_else(|error| panic!("manifest: {error}")),
            b"manifest-bytes"
        );
        assert_eq!(
            transport
                .fetch_signature_bytes(
                    "https://example.invalid/channels.json.sig",
                    64,
                    Duration::from_secs(1)
                )
                .unwrap_or_else(|error| panic!("signature: {error}")),
            b"signature-bytes"
        );
        assert!(
            transport
                .fetch_manifest_bytes(
                    "https://example.invalid/channels.json",
                    4,
                    Duration::from_secs(1)
                )
                .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
