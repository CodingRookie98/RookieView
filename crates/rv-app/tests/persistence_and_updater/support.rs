// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use rv_app::updater::{ManifestTransport, UpdateChecker};
use rv_core::AppPaths;

struct TestSigner {
    pair: Ed25519KeyPair,
    public_b64: String,
}

fn test_signer() -> &'static TestSigner {
    static SIGNER: OnceLock<TestSigner> = OnceLock::new();
    SIGNER.get_or_init(|| {
        let rng = SystemRandom::new();
        let pkcs8 = match Ed25519KeyPair::generate_pkcs8(&rng) {
            Ok(doc) => doc,
            Err(err) => panic!("generate keypair failed: {err:?}"),
        };
        let pair = match Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()) {
            Ok(pair) => pair,
            Err(err) => panic!("parse keypair failed: {err:?}"),
        };
        let public_b64 = STANDARD.encode(pair.public_key().as_ref());
        TestSigner { pair, public_b64 }
    })
}

pub(super) fn sign_b64(bytes: &[u8]) -> String {
    STANDARD.encode(test_signer().pair.sign(bytes).as_ref())
}

pub(super) fn new_checker(transport: StubTransport) -> UpdateChecker<StubTransport> {
    UpdateChecker::with_public_key_b64(transport, &test_signer().public_b64)
}

pub(super) struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    pub(super) fn new(prefix: &str) -> io::Result<Self> {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "rv_app_test_{prefix}_{}_{}_{}",
            std::process::id(),
            nanos,
            id
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn app_paths(&self) -> AppPaths {
        let root = self.path();
        AppPaths {
            config_dir: root.join("config"),
            cache_dir: root.join("cache"),
            data_dir: root.join("data"),
            logs_dir: root.join("logs"),
            is_portable: false,
        }
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) struct StubTransport {
    called: Arc<AtomicBool>,
    manifest: Result<Vec<u8>, String>,
    signature: Result<Vec<u8>, String>,
}

impl StubTransport {
    pub(super) fn ok(bytes: Vec<u8>) -> (Self, Arc<AtomicBool>) {
        let signature = sign_b64(&bytes).into_bytes();
        Self::with_parts(Ok(bytes), Ok(signature))
    }

    pub(super) fn ok_with_signature(
        bytes: Vec<u8>,
        signature: Result<Vec<u8>, String>,
    ) -> (Self, Arc<AtomicBool>) {
        Self::with_parts(Ok(bytes), signature)
    }

    pub(super) fn err(msg: &str) -> (Self, Arc<AtomicBool>) {
        Self::with_parts(Err(msg.to_owned()), Err(msg.to_owned()))
    }

    fn with_parts(
        manifest: Result<Vec<u8>, String>,
        signature: Result<Vec<u8>, String>,
    ) -> (Self, Arc<AtomicBool>) {
        let called = Arc::new(AtomicBool::new(false));
        (
            Self {
                called: Arc::clone(&called),
                manifest,
                signature,
            },
            called,
        )
    }
}

impl ManifestTransport for StubTransport {
    fn fetch_manifest_bytes(
        &self,
        _url: &str,
        _max_bytes: usize,
        _timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        self.called.store(true, Ordering::SeqCst);
        self.manifest.clone()
    }

    fn fetch_signature_bytes(
        &self,
        _url: &str,
        _max_bytes: usize,
        _timeout: Duration,
    ) -> Result<Vec<u8>, String> {
        self.called.store(true, Ordering::SeqCst);
        self.signature.clone()
    }
}

pub(super) const SAMPLE_V2_MANIFEST: &str = r##"{
    "schema_version": 2,
    "generated_at": "2026-12-20T00:00:00Z",
    "channels": {
        "stable": {
            "version": "0.1.0",
            "published_at": "2026-12-18T00:00:00Z",
            "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.1.0",
            "min_supported_version": "0.0.1",
            "assets": {
                "windows-x64-installer": {
                    "url": "https://github.com/RookieView/RookieView/releases/download/v0.1.0/RookieView-v0.1.0-win-x64-setup.exe",
                    "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "size": 1024
                }
            }
        },
        "preview": {
            "version": "0.2.0-preview.1",
            "published_at": "2026-12-20T00:00:00Z",
            "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0-preview.1",
            "min_supported_version": "0.1.0",
            "assets": {
                "windows-x64-portable": {
                    "url": "https://github.com/RookieView/RookieView/releases/download/v0.2.0-preview.1/RookieView-v0.2.0-preview.1-win-x64.zip",
                    "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "size": 2048
                }
            }
        }
    }
}"##;
