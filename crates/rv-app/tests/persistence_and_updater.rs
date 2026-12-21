// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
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
use rv_app::persistence::ConfigStore;
use rv_app::platform::resolve_app_paths;
use rv_app::updater::{
    ManifestTransport, UpdateChecker, UreqTransport, verify_ed25519_message, verify_sha256,
};
use rv_core::{
    AppConfig, AppPaths, BookmarkEntry, DeleteMode, EscAction, InputProfile, LanguagePreference,
    NavBoundaryPolicy, ResampleFilterKind, ThemePreference, UpdateChannel, UpdateMode, UpdateState,
};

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

fn sign_b64(bytes: &[u8]) -> String {
    STANDARD.encode(test_signer().pair.sign(bytes).as_ref())
}

fn new_checker(transport: StubTransport) -> UpdateChecker<StubTransport> {
    UpdateChecker::with_public_key_b64(transport, &test_signer().public_b64)
}

struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(prefix: &str) -> io::Result<Self> {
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

    fn path(&self) -> &Path {
        &self.path
    }

    fn app_paths(&self) -> AppPaths {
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

struct StubTransport {
    called: Arc<AtomicBool>,
    manifest: Result<Vec<u8>, String>,
    signature: Result<Vec<u8>, String>,
}

impl StubTransport {
    fn ok(bytes: Vec<u8>) -> (Self, Arc<AtomicBool>) {
        let signature = sign_b64(&bytes).into_bytes();
        Self::with_parts(Ok(bytes), Ok(signature))
    }

    fn ok_with_signature(
        bytes: Vec<u8>,
        signature: Result<Vec<u8>, String>,
    ) -> (Self, Arc<AtomicBool>) {
        Self::with_parts(Ok(bytes), signature)
    }

    fn err(msg: &str) -> (Self, Arc<AtomicBool>) {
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

#[test]
fn portable_flag_overrides_system_dirs() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("portable")?;
    let exe_path = dir.path().join("rookieview.exe");
    fs::write(&exe_path, b"")?;

    let non_portable = resolve_app_paths(&exe_path);
    assert!(!non_portable.is_portable);
    assert_ne!(non_portable.config_dir, dir.path().join("data"));
    #[cfg(target_os = "windows")]
    {
        assert!(non_portable.config_dir.ends_with("RookieView"));
        assert!(non_portable.data_dir.ends_with("RookieView"));
        assert!(
            non_portable
                .cache_dir
                .ends_with(Path::new("RookieView").join("cache"))
        );
    }

    fs::write(dir.path().join("portable.flag"), b"")?;
    let portable = resolve_app_paths(&exe_path);
    let expected_data = dir.path().join("data");
    assert!(portable.is_portable);
    assert_eq!(portable.config_dir, expected_data);
    assert_eq!(portable.cache_dir, expected_data);
    assert_eq!(portable.data_dir, expected_data);
    Ok(())
}

#[test]
fn corrupt_config_json_falls_back_to_default_and_preserves_backup() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("corrupt_config")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;

    let corrupt_payload = "{ not valid json !!!";
    let config_path = paths.config_dir.join("config.json");
    fs::write(&config_path, corrupt_payload)?;

    let store = ConfigStore::new(paths.clone());
    let info = store.load_config_info();
    assert_eq!(info.config, AppConfig::default());
    assert!(
        info.config_existed,
        "corrupt config file still counts as existing"
    );

    let backup_path = paths.config_dir.join("config.json.bak");
    assert!(backup_path.exists(), "corrupt config should be backed up");
    let backup_contents = fs::read_to_string(&backup_path)?;
    assert_eq!(backup_contents, corrupt_payload);
    Ok(())
}

#[test]
fn config_load_info_distinguishes_fresh_install_from_existing_config() -> Result<(), Box<dyn Error>>
{
    let dir = TempTestDir::new("load_info")?;
    let paths = dir.app_paths();
    let store = ConfigStore::new(paths);

    let fresh = store.load_config_info();
    assert!(!fresh.config_existed);
    assert_eq!(fresh.config, AppConfig::default());

    store.save_config(&fresh.config)?;
    let existing = store.load_config_info();
    assert!(existing.config_existed);
    assert_eq!(existing.config, fresh.config);
    Ok(())
}

#[test]
fn config_and_bookmarks_roundtrip_and_corrupt_bookmarks_backup() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("roundtrip")?;
    let paths = dir.app_paths();
    let store = ConfigStore::new(paths.clone());

    let cfg = AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::Wrap,
        resample_filter: ResampleFilterKind::Bicubic,
        gpu_tile_budget_mib: 512,
        prefetch_budget_mib: 128,
        update_mode: UpdateMode::Manual,
        update_manifest_url: "https://mirror.example.com/latest.json".to_owned(),
        photo_folders: vec![PathBuf::from("photos/fav")],
        ..AppConfig::default()
    };
    store.save_config(&cfg)?;
    assert_eq!(store.load_config(), cfg);

    let bookmarks = vec![BookmarkEntry {
        path: PathBuf::from("images/cover.png"),
        label: Some("Cover".to_owned()),
        added_unix_secs: 1_765_900_000,
    }];
    store.save_bookmarks(&bookmarks)?;
    assert_eq!(store.load_bookmarks(), bookmarks);

    let bookmarks_path = paths.data_dir.join("bookmarks.json");
    fs::write(&bookmarks_path, "corrupt-bookmarks")?;
    assert!(store.load_bookmarks().is_empty());
    assert!(paths.data_dir.join("bookmarks.json.bak").exists());
    Ok(())
}

#[test]
fn unknown_config_fields_survive_load_and_save() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("unknown_fields")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    let raw = r##"{
        "update_mode": "check_only",
        "update_auto_check": true,
        "future_setting": {"enabled": true, "level": 3},
        "another_future_key": [1, 2, 3]
    }"##;
    fs::write(&config_path, raw)?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    store.save_config(&loaded)?;

    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(
        saved["future_setting"]["enabled"],
        serde_json::Value::Bool(true)
    );
    assert_eq!(saved["future_setting"]["level"], serde_json::Value::from(3));
    assert_eq!(saved["another_future_key"][2], serde_json::Value::from(3));
    assert_eq!(
        saved["update_mode"],
        serde_json::Value::String("check_only".to_owned())
    );
    assert_eq!(saved["update_auto_check"], serde_json::Value::Bool(true));
    Ok(())
}

#[test]
fn legacy_config_without_delete_fields_migrates_to_safe_delete_defaults()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_delete_defaults")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r#"{"update_mode":"check_only","update_auto_check":true,"future_setting":7}"#,
    )?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    assert_eq!(loaded.delete_mode, DeleteMode::RecycleBin);
    assert!(
        loaded.confirm_delete_to_trash,
        "legacy configs must keep the Recycle Bin confirmation enabled"
    );

    store.save_config(&loaded)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["delete_mode"], "recycle_bin");
    assert_eq!(saved["confirm_delete_to_trash"], true);
    assert_eq!(saved["future_setting"], 7);
    Ok(())
}

#[test]
fn delete_config_fields_roundtrip_as_snake_case_json() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("delete_roundtrip")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    let store = ConfigStore::new(paths);
    let cfg = AppConfig {
        delete_mode: DeleteMode::Permanent,
        confirm_delete_to_trash: false,
        ..AppConfig::default()
    };
    store.save_config(&cfg)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["delete_mode"], "permanent");
    assert_eq!(saved["confirm_delete_to_trash"], false);
    assert_eq!(store.load_config(), cfg);
    Ok(())
}

#[test]
fn legacy_config_without_group_paired_files_defaults_off_and_roundtrips()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_group_paired")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r#"{"update_mode":"check_only","update_auto_check":true,"future_setting":true}"#,
    )?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    assert!(
        !loaded.group_paired_files,
        "legacy configs must keep paired-file grouping disabled"
    );

    store.save_config(&loaded)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["group_paired_files"], false);
    assert_eq!(saved["future_setting"], true);

    let enabled = AppConfig {
        group_paired_files: true,
        ..AppConfig::default()
    };
    store.save_config(&enabled)?;
    let saved_enabled: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_enabled["group_paired_files"], true);
    assert_eq!(store.load_config(), enabled);
    Ok(())
}

#[test]
fn updater_rejects_non_https_url() {
    let (transport, called) = StubTransport::ok(b"{}".to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_manifest_url: "http://example.com/latest.json".to_owned(),
        ..AppConfig::default()
    };

    let outcome = checker.check("0.0.1", &cfg, true);
    assert!(matches!(outcome.state, UpdateState::Unavailable(_)));
    assert!(outcome.failed);
    assert!(
        !called.load(Ordering::SeqCst),
        "non-https URL must be rejected before calling transport"
    );

    let direct_err = UreqTransport.fetch_manifest_bytes(
        "http://example.com/latest.json",
        64 * 1024,
        Duration::from_secs(5),
    );
    assert!(direct_err.is_err());
}

#[test]
fn updater_detects_newer_semver_and_verifies_sha256() {
    let manifest_json = r##"{
        "schema_version": 1,
        "version": "0.2.0",
        "published_at": "2026-12-31T00:00:00Z",
        "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0",
        "min_supported_version": "0.0.1",
        "assets": {
            "windows-x64-installer": {
                "url": "https://github.com/RookieView/RookieView/releases/download/v0.2.0/RookieView-v0.2.0-win-x64-setup.exe",
                "sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                "size": 12345678
            }
        }
    }"##;

    let (transport, called) = StubTransport::ok(manifest_json.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig::default();

    let outcome = checker.check("0.1.0", &cfg, true);
    assert!(called.load(Ordering::SeqCst));
    match outcome.state {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0");
            let Some(asset) = info.assets.get("windows-x64-installer") else {
                panic!("installer asset missing");
            };
            assert!(verify_sha256(b"abc", &asset.sha256));
            assert!(verify_sha256(b"abc", &asset.sha256.to_ascii_uppercase()));
            assert!(!verify_sha256(b"abcd", &asset.sha256));
            assert!(!verify_sha256(b"abc", "not-a-sha256"));
        }
        other => panic!("expected Available, got {other:?}"),
    }

    assert_eq!(
        checker.check("0.2.0", &cfg, true).state,
        UpdateState::UpToDate
    );
    assert_eq!(
        checker.check("0.3.0", &cfg, true).state,
        UpdateState::UpToDate
    );
}

#[test]
fn updater_handles_timeout_and_oversized_manifest_without_panic() {
    let cfg = AppConfig::default();

    let (timeout_transport, _) = StubTransport::err("operation timed out");
    let timeout_checker = new_checker(timeout_transport);
    assert!(matches!(
        timeout_checker.check("0.1.0", &cfg, true).state,
        UpdateState::Unavailable(_)
    ));

    let (oversized_transport, _) = StubTransport::ok(vec![b' '; 64 * 1024 + 1]);
    let oversized_checker = new_checker(oversized_transport);
    assert!(matches!(
        oversized_checker.check("0.1.0", &cfg, true).state,
        UpdateState::Unavailable(_)
    ));

    let (bad_json_transport, _) = StubTransport::ok(b"{corrupt".to_vec());
    let bad_json_checker = new_checker(bad_json_transport);
    assert!(matches!(
        bad_json_checker.check("0.1.0", &cfg, true).state,
        UpdateState::Unavailable(_)
    ));

    let bad_schema = br##"{"schema_version":99,"version":"0.2.0"}"##.to_vec();
    let (bad_schema_transport, _) = StubTransport::ok(bad_schema);
    let bad_schema_checker = new_checker(bad_schema_transport);
    assert!(matches!(
        bad_schema_checker.check("0.1.0", &cfg, true).state,
        UpdateState::Unavailable(_)
    ));
}

#[test]
fn updater_does_not_call_transport_when_auto_check_disabled() {
    let (transport, called) = StubTransport::ok(
        br##"{"schema_version":1,"version":"9.9.9","published_at":"","release_notes_url":"","assets":{}}"##
            .to_vec(),
    );
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_mode: UpdateMode::Manual,
        ..AppConfig::default()
    };

    let auto = checker.check("0.1.0", &cfg, false);
    assert_eq!(auto.state, UpdateState::Idle);
    assert!(!auto.attempted);
    assert!(
        !called.load(Ordering::SeqCst),
        "auto check disabled must not call transport"
    );

    let manual = checker.check("0.1.0", &cfg, true);
    assert!(matches!(manual.state, UpdateState::Available(_)));
    assert!(
        called.load(Ordering::SeqCst),
        "manual check must still call transport"
    );
}

const SAMPLE_V2_MANIFEST: &str = r##"{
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

#[test]
fn updater_v2_stable_channel_ignores_preview_and_selects_stable() {
    let (transport, _) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Stable,
        ..AppConfig::default()
    };

    assert_eq!(
        checker.check_at("0.1.0", &cfg, false, 1_000_000).state,
        UpdateState::UpToDate
    );

    match checker.check_at("0.0.9", &cfg, false, 1_000_000).state {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.1.0");
            assert_eq!(info.channel, UpdateChannel::Stable);
            assert!(info.assets.contains_key("windows-x64-installer"));
        }
        other => panic!("expected Available(Stable 0.1.0), got {other:?}"),
    }
}

#[test]
fn updater_v2_preview_channel_picks_higher_of_stable_and_preview() {
    let (transport, _) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        ..AppConfig::default()
    };

    match checker.check_at("0.1.0", &cfg, false, 1_000_000).state {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0-preview.1");
            assert_eq!(info.channel, UpdateChannel::Preview);
            assert!(info.assets.contains_key("windows-x64-portable"));
        }
        other => panic!("expected Available(Preview 0.2.0-preview.1), got {other:?}"),
    }

    let stable_newer_v2 = r##"{
        "schema_version": 2,
        "generated_at": "2026-12-25T00:00:00Z",
        "channels": {
            "stable": {
                "version": "0.2.0",
                "published_at": "2026-12-25T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0",
                "assets": {}
            },
            "preview": {
                "version": "0.2.0-preview.1",
                "published_at": "2026-12-20T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0-preview.1",
                "assets": {}
            }
        }
    }"##;
    let (transport2, _) = StubTransport::ok(stable_newer_v2.as_bytes().to_vec());
    let checker2 = new_checker(transport2);
    match checker2
        .check_at("0.2.0-preview.1", &cfg, false, 1_000_000)
        .state
    {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0");
            assert_eq!(info.channel, UpdateChannel::Stable);
        }
        other => panic!("expected Available(Stable 0.2.0), got {other:?}"),
    }

    let preview_null_v2 = r##"{
        "schema_version": 2,
        "generated_at": "2026-12-25T00:00:00Z",
        "channels": {
            "stable": {
                "version": "0.2.0",
                "published_at": "2026-12-25T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0",
                "assets": {}
            },
            "preview": null
        }
    }"##;
    let (transport3, _) = StubTransport::ok(preview_null_v2.as_bytes().to_vec());
    let checker3 = new_checker(transport3);
    match checker3.check_at("0.1.0", &cfg, false, 1_000_000).state {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0");
            assert_eq!(info.channel, UpdateChannel::Stable);
        }
        other => panic!("expected Available(Stable 0.2.0), got {other:?}"),
    }
}

#[test]
fn updater_preview_never_downgrades_to_older_stable() {
    let manifest_v2 = r##"{
        "schema_version": 2,
        "generated_at": "2026-12-20T00:00:00Z",
        "channels": {
            "stable": {
                "version": "0.1.0",
                "published_at": "2026-12-18T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.1.0",
                "assets": {}
            },
            "preview": null
        }
    }"##;
    let (transport, _) = StubTransport::ok(manifest_v2.as_bytes().to_vec());
    let checker = new_checker(transport);

    let preview_cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        ..AppConfig::default()
    };
    assert_eq!(
        checker
            .check_at("0.2.0-preview.1", &preview_cfg, true, 1_000_000)
            .state,
        UpdateState::UpToDate
    );

    let stable_cfg = AppConfig {
        update_channel: UpdateChannel::Stable,
        ..AppConfig::default()
    };
    assert_eq!(
        checker
            .check_at("0.2.0-preview.1", &stable_cfg, true, 1_000_000)
            .state,
        UpdateState::UpToDate
    );
}

#[test]
fn updater_v1_manifest_remains_compatible_for_both_channels() {
    let v1_json = r##"{
        "schema_version": 1,
        "version": "0.2.0",
        "published_at": "2026-12-31T00:00:00Z",
        "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0",
        "assets": {}
    }"##;
    let (transport, _) = StubTransport::ok(v1_json.as_bytes().to_vec());
    let checker = new_checker(transport);

    for channel in [UpdateChannel::Stable, UpdateChannel::Preview] {
        let cfg = AppConfig {
            update_channel: channel,
            ..AppConfig::default()
        };
        match checker.check_at("0.1.0", &cfg, false, 1_000_000).state {
            UpdateState::Available(info) => {
                assert_eq!(info.version, "0.2.0");
                assert_eq!(info.channel, UpdateChannel::Stable);
            }
            other => panic!("expected Available(Stable 0.2.0) for {channel:?}, got {other:?}"),
        }
    }
}

#[test]
fn updater_24h_cooldown_skips_network_unless_manual() {
    let (transport, called) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_mode: UpdateMode::CheckOnly,
        update_channel: UpdateChannel::Preview,
        last_update_check_unix_secs: 1_000_000,
        ..AppConfig::default()
    };

    let throttled = checker.check_at("0.1.0", &cfg, false, 1_086_399);
    assert_eq!(throttled.state, UpdateState::Idle);
    assert!(!throttled.attempted);
    assert_eq!(throttled.next_check_at_unix_secs, 1_086_400);
    assert!(
        !called.load(Ordering::SeqCst),
        "24h cooldown must not invoke transport on auto check"
    );

    let manual = checker.check_at("0.1.0", &cfg, true, 1_000_060);
    assert!(matches!(manual.state, UpdateState::Available(_)));
    assert!(
        called.load(Ordering::SeqCst),
        "manual check must bypass 24h cooldown"
    );

    called.store(false, Ordering::SeqCst);
    let after_cooldown = checker.check_at("0.1.0", &cfg, false, 1_086_400);
    assert!(matches!(after_cooldown.state, UpdateState::Available(_)));
    assert!(called.load(Ordering::SeqCst));
}

#[test]
fn updater_skipped_version_suppresses_auto_check_until_newer_release() {
    let (transport, _) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        skipped_version: Some("0.2.0-preview.1".to_owned()),
        ..AppConfig::default()
    };

    assert_eq!(
        checker.check_at("0.1.0", &cfg, false, 2_000_000).state,
        UpdateState::UpToDate
    );

    match checker.check_at("0.1.0", &cfg, true, 2_000_000).state {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0-preview.1");
            assert_eq!(info.channel, UpdateChannel::Preview);
        }
        other => panic!("expected manual check to surface skipped version, got {other:?}"),
    }

    let newer_preview_v2 = r##"{
        "schema_version": 2,
        "generated_at": "2026-12-22T00:00:00Z",
        "channels": {
            "stable": {
                "version": "0.1.0",
                "published_at": "2026-12-18T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.1.0",
                "assets": {}
            },
            "preview": {
                "version": "0.2.0-preview.2",
                "published_at": "2026-12-22T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0-preview.2",
                "assets": {}
            }
        }
    }"##;
    let (transport2, _) = StubTransport::ok(newer_preview_v2.as_bytes().to_vec());
    let checker2 = new_checker(transport2);
    match checker2.check_at("0.1.0", &cfg, false, 2_000_000).state {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0-preview.2");
            assert_eq!(info.channel, UpdateChannel::Preview);
        }
        other => {
            panic!("expected newer release to notify despite skipped older version, got {other:?}")
        }
    }
}

#[test]
fn signed_manifest_with_bilingual_notes_yields_localized_notes_and_absent_notes_degrade() {
    let manifest = r##"{
        "schema_version": 2,
        "generated_at": "2026-12-19T00:00:00Z",
        "channels": {
            "stable": {
                "version": "0.2.0",
                "published_at": "2026-12-19T00:00:00Z",
                "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0",
                "assets": {},
                "notes": {
                    "version": "0.2.0",
                    "published_at": "2026-12-19T00:00:00Z",
                    "en": {"added": ["Settings"], "changed": ["Updater"], "fixed": []},
                    "zh-CN": {"added": ["设置中心"], "changed": ["更新器"], "fixed": []}
                }
            }
        }
    }"##;
    let (transport, _) = StubTransport::ok(manifest.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig::default();
    match checker.check_at("0.1.2", &cfg, true, 1_000).state {
        UpdateState::Available(info) => {
            let notes = info.notes.expect("notes should parse");
            assert_eq!(notes.localized("zh-CN").added, vec!["设置中心".to_owned()]);
            assert_eq!(notes.localized("en").changed, vec!["Updater".to_owned()]);
            assert_eq!(notes.localized("fr").added, vec!["Settings".to_owned()]);
        }
        other => panic!("expected Available with notes, got {other:?}"),
    }

    let (transport, _) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = new_checker(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        ..AppConfig::default()
    };
    match checker.check_at("0.0.1", &cfg, true, 1_000).state {
        UpdateState::Available(info) => assert!(info.notes.is_none()),
        other => panic!("expected Available without notes, got {other:?}"),
    }

    let bad_notes = manifest.replace(
        r##"{"added": ["设置中心"], "changed": ["更新器"], "fixed": []}"##,
        r##"{"added": [], "changed": [], "fixed": []}"##,
    );
    let (transport, _) = StubTransport::ok(bad_notes.into_bytes());
    let checker = new_checker(transport);
    assert!(matches!(
        checker
            .check_at("0.1.2", &AppConfig::default(), true, 1_000)
            .state,
        UpdateState::Unavailable(_)
    ));
}

#[test]
fn updater_fails_closed_on_missing_tampered_or_wrong_key_signatures() {
    let manifest = SAMPLE_V2_MANIFEST.as_bytes().to_vec();
    let cfg = AppConfig::default();

    let (transport, _) = StubTransport::err("offline");
    let checker = new_checker(transport);
    assert!(matches!(
        checker.check_at("0.0.1", &cfg, true, 1_000).state,
        UpdateState::Unavailable(_)
    ));

    let (transport, _) =
        StubTransport::ok_with_signature(manifest.clone(), Err("HTTP 404".to_owned()));
    let checker = new_checker(transport);
    let outcome = checker.check_at("0.0.1", &cfg, true, 1_000);
    assert!(matches!(outcome.state, UpdateState::Unavailable(_)));
    assert!(outcome.failed);

    let good_sig = sign_b64(&manifest);
    let mut tampered = manifest.clone();
    if let Some(pos) = tampered.iter().position(|b| *b == b'0') {
        tampered[pos] = b'9';
    }
    let (transport, _) = StubTransport::ok_with_signature(tampered, Ok(good_sig.into_bytes()));
    let checker = new_checker(transport);
    assert!(matches!(
        checker.check_at("0.0.1", &cfg, true, 1_000).state,
        UpdateState::Unavailable(_)
    ));

    let rng = SystemRandom::new();
    let pkcs8 = match Ed25519KeyPair::generate_pkcs8(&rng) {
        Ok(doc) => doc,
        Err(err) => panic!("keygen failed: {err:?}"),
    };
    let other = match Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()) {
        Ok(pair) => pair,
        Err(err) => panic!("pair failed: {err:?}"),
    };
    let other_sig = STANDARD.encode(other.sign(&manifest).as_ref());
    let (transport, _) = StubTransport::ok_with_signature(manifest, Ok(other_sig.into_bytes()));
    let checker = new_checker(transport);
    let outcome = checker.check_at("0.0.1", &cfg, true, 1_000);
    assert!(matches!(outcome.state, UpdateState::Unavailable(_)));
    assert!(outcome.failed);

    let prod_transport = StubTransport::ok_with_signature(
        SAMPLE_V2_MANIFEST.as_bytes().to_vec(),
        Ok(sign_b64(SAMPLE_V2_MANIFEST.as_bytes()).into_bytes()),
    )
    .0;
    let prod_checker =
        UpdateChecker::with_limits(prod_transport, 64 * 1024, Duration::from_secs(5));
    assert!(matches!(
        prod_checker.check_at("0.0.1", &cfg, true, 1_000).state,
        UpdateState::Unavailable(_)
    ));
    let key = rv_core::UPDATE_SIGNING_PUBLIC_KEY_B64;
    assert!(rv_app::updater::decode_public_key_b64(key).is_ok());
    assert!(verify_ed25519_message(b"x", &STANDARD.encode([0u8; 64]), &[9u8; 32]).is_err());
}

#[test]
fn updater_backoff_escalates_1h_6h_24h_and_manual_success_resets() {
    let (transport, called) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = new_checker(transport);
    let mut cfg = AppConfig {
        update_mode: UpdateMode::CheckOnly,
        ..AppConfig::default()
    };

    let (failing_transport, _) = StubTransport::err("offline");
    let failing_checker = new_checker(failing_transport);
    let now = 10_000u64;
    let first = failing_checker.check_at("0.1.2", &cfg, false, now);
    assert!(first.failed && first.attempted);
    assert_eq!(first.next_fail_count, 1);
    assert_eq!(first.next_backoff_until_unix_secs, now + 3_600);
    cfg.update_fail_count = first.next_fail_count;
    cfg.update_backoff_until_unix_secs = first.next_backoff_until_unix_secs;
    cfg.last_update_check_unix_secs = first.checked_at_unix_secs;

    let skipped = checker.check_at("0.1.2", &cfg, false, now + 100);
    assert_eq!(skipped.state, UpdateState::Idle);
    assert!(!skipped.attempted);
    assert!(!called.load(Ordering::SeqCst));
    assert_eq!(skipped.next_check_at_unix_secs, now + 3_600);

    let second = failing_checker.check_at("0.1.2", &cfg, false, now + 3_600);
    assert_eq!(second.next_fail_count, 2);
    assert_eq!(second.next_backoff_until_unix_secs, now + 3_600 + 21_600);
    cfg.update_fail_count = second.next_fail_count;
    cfg.update_backoff_until_unix_secs = second.next_backoff_until_unix_secs;
    cfg.last_update_check_unix_secs = second.checked_at_unix_secs;

    let third = failing_checker.check_at("0.1.2", &cfg, false, now + 3_600 + 21_600);
    assert_eq!(third.next_fail_count, 3);
    assert_eq!(
        third.next_backoff_until_unix_secs,
        now + 3_600 + 21_600 + 86_400
    );
    cfg.update_fail_count = third.next_fail_count;
    cfg.update_backoff_until_unix_secs = third.next_backoff_until_unix_secs;
    cfg.last_update_check_unix_secs = third.checked_at_unix_secs;

    let fourth = failing_checker.check_at("0.1.2", &cfg, false, now + 3_600 + 21_600 + 86_400);
    assert_eq!(fourth.next_fail_count, 4);
    assert_eq!(
        fourth.next_backoff_until_unix_secs,
        now + 3_600 + 21_600 + 86_400 + 86_400,
        "backoff caps at 24 hours"
    );

    let manual = checker.check_at("0.0.1", &cfg, true, now + 3_700);
    assert!(manual.attempted);
    assert!(!manual.failed);
    assert_eq!(manual.next_fail_count, 0);
    assert_eq!(manual.next_backoff_until_unix_secs, 0);
    assert!(matches!(manual.state, UpdateState::Available(_)));
}

#[test]
fn legacy_config_json_upgrades_smoothly_and_new_fields_roundtrip() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_upgrade")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");

    let legacy_json = r##"{
        "input_profile": "classic_zoom",
        "esc_action": "exit_fullscreen_only",
        "nav_boundary": "wrap",
        "resample_filter": "bilinear",
        "gpu_tile_budget_mib": 384,
        "prefetch_budget_mib": 96,
        "update_auto_check": false,
        "update_manifest_url": "https://example.com/latest.json",
        "photo_folders": ["photos/a"]
    }"##;
    fs::write(&config_path, legacy_json)?;

    let store = ConfigStore::new(paths.clone());
    let loaded = store.load_config();
    assert!(
        !paths.config_dir.join("config.json.bak").exists(),
        "legacy config must deserialize without triggering corrupt backup"
    );
    assert_eq!(loaded.input_profile, InputProfile::ClassicZoom);
    assert_eq!(loaded.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(loaded.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(loaded.resample_filter, ResampleFilterKind::Bilinear);
    assert_eq!(loaded.gpu_tile_budget_mib, 384);
    assert_eq!(loaded.prefetch_budget_mib, 96);
    assert_eq!(loaded.update_mode, UpdateMode::Manual);
    assert_eq!(
        loaded.update_manifest_url,
        "https://example.com/latest.json"
    );
    assert_eq!(loaded.photo_folders, vec![PathBuf::from("photos/a")]);
    assert_eq!(loaded.language, LanguagePreference::Auto);
    assert_eq!(loaded.theme, ThemePreference::System);
    assert_eq!(loaded.update_channel, UpdateChannel::Stable);
    assert_eq!(loaded.skipped_version, None);
    assert_eq!(loaded.last_update_check_unix_secs, 0);
    assert!(!loaded.debug_log);
    assert_eq!(loaded.last_seen_version, None);
    assert_eq!(loaded.update_fail_count, 0);
    assert_eq!(loaded.update_backoff_until_unix_secs, 0);

    fs::write(&config_path, r##"{"update_auto_check": true}"##)?;
    assert_eq!(store.load_config().update_mode, UpdateMode::CheckOnly);
    fs::write(
        &config_path,
        r##"{"update_auto_check": false, "update_mode": "auto_download"}"##,
    )?;
    assert_eq!(store.load_config().update_mode, UpdateMode::AutoDownload);
    fs::write(&config_path, r##"{"update_mode": "auto_apply_on_exit"}"##)?;
    assert_eq!(store.load_config().update_mode, UpdateMode::AutoApplyOnExit);

    for mode in [
        UpdateMode::Manual,
        UpdateMode::CheckOnly,
        UpdateMode::AutoDownload,
        UpdateMode::AutoApplyOnExit,
    ] {
        let custom = AppConfig {
            language: LanguagePreference::Explicit("zh-CN".to_owned()),
            theme: ThemePreference::Dark,
            update_channel: UpdateChannel::Preview,
            skipped_version: Some("0.2.0-preview.1".to_owned()),
            last_update_check_unix_secs: 1_766_000_000,
            debug_log: true,
            update_mode: mode,
            last_seen_version: Some("0.1.1".to_owned()),
            update_fail_count: 2,
            update_backoff_until_unix_secs: 1_766_021_600,
            ..AppConfig::default()
        };
        store.save_config(&custom)?;
        assert_eq!(store.load_config(), custom);
        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
        assert!(saved.get("update_mode").is_some());
        assert!(saved.get("update_auto_check").is_some());
    }

    let custom = AppConfig {
        language: LanguagePreference::Auto,
        theme: ThemePreference::Light,
        ..AppConfig::default()
    };
    store.save_config(&custom)?;
    assert_eq!(store.load_config(), custom);

    fs::write(
        &config_path,
        r##"{"language":{"explicit":"en"},"theme":"auto","update_channel":"preview"}"##,
    )?;
    let tagged = store.load_config();
    assert_eq!(
        tagged.language,
        LanguagePreference::Explicit("en".to_owned())
    );
    assert_eq!(tagged.theme, ThemePreference::System);
    assert_eq!(tagged.update_channel, UpdateChannel::Preview);

    Ok(())
}
