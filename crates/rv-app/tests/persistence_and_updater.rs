// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rv_app::persistence::ConfigStore;
use rv_app::platform::resolve_app_paths;
use rv_app::updater::{ManifestTransport, UpdateChecker, UreqTransport, verify_sha256};
use rv_core::{
    AppConfig, AppPaths, BookmarkEntry, EscAction, InputProfile, LanguagePreference,
    NavBoundaryPolicy, ResampleFilterKind, ThemePreference, UpdateChannel, UpdateState,
};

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
    response: Result<Vec<u8>, String>,
}

impl StubTransport {
    fn ok(bytes: Vec<u8>) -> (Self, Arc<AtomicBool>) {
        let called = Arc::new(AtomicBool::new(false));
        (
            Self {
                called: Arc::clone(&called),
                response: Ok(bytes),
            },
            called,
        )
    }

    fn err(msg: &str) -> (Self, Arc<AtomicBool>) {
        let called = Arc::new(AtomicBool::new(false));
        (
            Self {
                called: Arc::clone(&called),
                response: Err(msg.to_owned()),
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
        self.response.clone()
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
    let loaded = store.load_config();
    assert_eq!(loaded, AppConfig::default());

    let backup_path = paths.config_dir.join("config.json.bak");
    assert!(backup_path.exists(), "corrupt config should be backed up");
    let backup_contents = fs::read_to_string(&backup_path)?;
    assert_eq!(backup_contents, corrupt_payload);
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
        update_auto_check: false,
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
fn updater_rejects_non_https_url() {
    let (transport, called) = StubTransport::ok(b"{}".to_vec());
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig {
        update_manifest_url: "http://example.com/latest.json".to_owned(),
        ..AppConfig::default()
    };

    let state = checker.check("0.0.1", &cfg, true);
    assert!(matches!(state, UpdateState::Unavailable(_)));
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
    let manifest_json = r#"{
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
    }"#;

    let (transport, called) = StubTransport::ok(manifest_json.as_bytes().to_vec());
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig::default();

    let state = checker.check("0.1.0", &cfg, true);
    assert!(called.load(Ordering::SeqCst));
    match state {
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

    assert_eq!(checker.check("0.2.0", &cfg, true), UpdateState::UpToDate);
    assert_eq!(checker.check("0.3.0", &cfg, true), UpdateState::UpToDate);
}

#[test]
fn updater_handles_timeout_and_oversized_manifest_without_panic() {
    let cfg = AppConfig::default();

    let (timeout_transport, _) = StubTransport::err("operation timed out");
    let timeout_checker = UpdateChecker::new(timeout_transport);
    assert!(matches!(
        timeout_checker.check("0.1.0", &cfg, true),
        UpdateState::Unavailable(_)
    ));

    let (oversized_transport, _) = StubTransport::ok(vec![b' '; 64 * 1024 + 1]);
    let oversized_checker = UpdateChecker::new(oversized_transport);
    assert!(matches!(
        oversized_checker.check("0.1.0", &cfg, true),
        UpdateState::Unavailable(_)
    ));

    let (bad_json_transport, _) = StubTransport::ok(b"{corrupt".to_vec());
    let bad_json_checker = UpdateChecker::new(bad_json_transport);
    assert!(matches!(
        bad_json_checker.check("0.1.0", &cfg, true),
        UpdateState::Unavailable(_)
    ));

    let bad_schema = br#"{"schema_version":99,"version":"0.2.0"}"#.to_vec();
    let (bad_schema_transport, _) = StubTransport::ok(bad_schema);
    let bad_schema_checker = UpdateChecker::new(bad_schema_transport);
    assert!(matches!(
        bad_schema_checker.check("0.1.0", &cfg, true),
        UpdateState::Unavailable(_)
    ));
}

#[test]
fn updater_does_not_call_transport_when_auto_check_disabled() {
    let (transport, called) = StubTransport::ok(
        br#"{"schema_version":1,"version":"9.9.9","published_at":"","release_notes_url":"","assets":{}}"#
            .to_vec(),
    );
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig {
        update_auto_check: false,
        ..AppConfig::default()
    };

    let auto_state = checker.check("0.1.0", &cfg, false);
    assert_eq!(auto_state, UpdateState::Idle);
    assert!(
        !called.load(Ordering::SeqCst),
        "auto check disabled must not call transport"
    );

    let manual_state = checker.check("0.1.0", &cfg, true);
    assert!(matches!(manual_state, UpdateState::Available(_)));
    assert!(
        called.load(Ordering::SeqCst),
        "manual check must still call transport"
    );
}

const SAMPLE_V2_MANIFEST: &str = r#"{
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
}"#;

#[test]
fn updater_v2_stable_channel_ignores_preview_and_selects_stable() {
    let (transport, _) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Stable,
        ..AppConfig::default()
    };

    // On 0.1.0, Stable channel ignores 0.2.0-preview.1.
    assert_eq!(
        checker.check_at("0.1.0", &cfg, false, 1_000_000),
        UpdateState::UpToDate
    );

    // On 0.0.9, Stable channel picks 0.1.0 with Stable badge.
    match checker.check_at("0.0.9", &cfg, false, 1_000_000) {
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
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        ..AppConfig::default()
    };

    match checker.check_at("0.1.0", &cfg, false, 1_000_000) {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0-preview.1");
            assert_eq!(info.channel, UpdateChannel::Preview);
            assert!(info.assets.contains_key("windows-x64-portable"));
        }
        other => panic!("expected Available(Preview 0.2.0-preview.1), got {other:?}"),
    }

    // When Stable 0.2.0 > Preview 0.2.0-preview.1 in SemVer, Preview channel picks Stable 0.2.0.
    let stable_newer_v2 = r#"{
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
    }"#;
    let (transport2, _) = StubTransport::ok(stable_newer_v2.as_bytes().to_vec());
    let checker2 = UpdateChecker::new(transport2);
    match checker2.check_at("0.2.0-preview.1", &cfg, false, 1_000_000) {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0");
            assert_eq!(info.channel, UpdateChannel::Stable);
        }
        other => panic!("expected Available(Stable 0.2.0), got {other:?}"),
    }

    // Preview == null falls back to Stable if Stable > local.
    let preview_null_v2 = r#"{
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
    }"#;
    let (transport3, _) = StubTransport::ok(preview_null_v2.as_bytes().to_vec());
    let checker3 = UpdateChecker::new(transport3);
    match checker3.check_at("0.1.0", &cfg, false, 1_000_000) {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0");
            assert_eq!(info.channel, UpdateChannel::Stable);
        }
        other => panic!("expected Available(Stable 0.2.0), got {other:?}"),
    }
}

#[test]
fn updater_preview_never_downgrades_to_older_stable() {
    let manifest_v2 = r#"{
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
    }"#;
    let (transport, _) = StubTransport::ok(manifest_v2.as_bytes().to_vec());
    let checker = UpdateChecker::new(transport);

    let preview_cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        ..AppConfig::default()
    };
    assert_eq!(
        checker.check_at("0.2.0-preview.1", &preview_cfg, true, 1_000_000),
        UpdateState::UpToDate
    );

    let stable_cfg = AppConfig {
        update_channel: UpdateChannel::Stable,
        ..AppConfig::default()
    };
    assert_eq!(
        checker.check_at("0.2.0-preview.1", &stable_cfg, true, 1_000_000),
        UpdateState::UpToDate
    );
}

#[test]
fn updater_v1_manifest_remains_compatible_for_both_channels() {
    let v1_json = r#"{
        "schema_version": 1,
        "version": "0.2.0",
        "published_at": "2026-12-31T00:00:00Z",
        "release_notes_url": "https://github.com/RookieView/RookieView/releases/tag/v0.2.0",
        "assets": {}
    }"#;
    let (transport, _) = StubTransport::ok(v1_json.as_bytes().to_vec());
    let checker = UpdateChecker::new(transport);

    for channel in [UpdateChannel::Stable, UpdateChannel::Preview] {
        let cfg = AppConfig {
            update_channel: channel,
            ..AppConfig::default()
        };
        match checker.check_at("0.1.0", &cfg, false, 1_000_000) {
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
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig {
        update_auto_check: true,
        update_channel: UpdateChannel::Preview,
        last_update_check_unix_secs: 1_000_000,
        ..AppConfig::default()
    };

    // Within 24h (86_399s elapsed): auto-check returns Idle with zero network calls.
    let throttled = checker.check_at("0.1.0", &cfg, false, 1_086_399);
    assert_eq!(throttled, UpdateState::Idle);
    assert!(
        !called.load(Ordering::SeqCst),
        "24h cooldown must not invoke transport on auto check"
    );

    // Manual check within 24h bypasses cooldown and calls transport.
    let manual_state = checker.check_at("0.1.0", &cfg, true, 1_000_060);
    assert!(matches!(manual_state, UpdateState::Available(_)));
    assert!(
        called.load(Ordering::SeqCst),
        "manual check must bypass 24h cooldown"
    );

    // Exactly 86_400s elapsed: auto-check is allowed again.
    called.store(false, Ordering::SeqCst);
    let after_cooldown = checker.check_at("0.1.0", &cfg, false, 1_086_400);
    assert!(matches!(after_cooldown, UpdateState::Available(_)));
    assert!(called.load(Ordering::SeqCst));
}

#[test]
fn updater_skipped_version_suppresses_auto_check_until_newer_release() {
    let (transport, _) = StubTransport::ok(SAMPLE_V2_MANIFEST.as_bytes().to_vec());
    let checker = UpdateChecker::new(transport);
    let cfg = AppConfig {
        update_channel: UpdateChannel::Preview,
        skipped_version: Some("0.2.0-preview.1".to_owned()),
        ..AppConfig::default()
    };

    // Auto-check suppresses the skipped candidate as UpToDate.
    assert_eq!(
        checker.check_at("0.1.0", &cfg, false, 2_000_000),
        UpdateState::UpToDate
    );

    // Manual check still surfaces the skipped candidate.
    match checker.check_at("0.1.0", &cfg, true, 2_000_000) {
        UpdateState::Available(info) => {
            assert_eq!(info.version, "0.2.0-preview.1");
            assert_eq!(info.channel, UpdateChannel::Preview);
        }
        other => panic!("expected manual check to surface skipped version, got {other:?}"),
    }

    // A newer release (0.2.0-preview.2) still notifies during auto-check.
    let newer_preview_v2 = r#"{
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
    }"#;
    let (transport2, _) = StubTransport::ok(newer_preview_v2.as_bytes().to_vec());
    let checker2 = UpdateChecker::new(transport2);
    match checker2.check_at("0.1.0", &cfg, false, 2_000_000) {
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
fn legacy_config_json_upgrades_smoothly_and_new_fields_roundtrip() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_upgrade")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");

    // Legacy v0.0.1 config.json missing v0.1.0 fields.
    let legacy_json = r#"{
        "input_profile": "classic_zoom",
        "esc_action": "exit_fullscreen_only",
        "nav_boundary": "wrap",
        "resample_filter": "bilinear",
        "gpu_tile_budget_mib": 384,
        "prefetch_budget_mib": 96,
        "update_auto_check": false,
        "update_manifest_url": "https://example.com/latest.json",
        "photo_folders": ["photos/a"]
    }"#;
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
    assert!(!loaded.update_auto_check);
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

    // Roundtrip with Explicit language, Dark theme, Preview channel, skipped_version, timestamp, debug_log.
    let custom = AppConfig {
        language: LanguagePreference::Explicit("zh-CN".to_owned()),
        theme: ThemePreference::Dark,
        update_channel: UpdateChannel::Preview,
        skipped_version: Some("0.2.0-preview.1".to_owned()),
        last_update_check_unix_secs: 1_766_000_000,
        debug_log: true,
        ..AppConfig::default()
    };
    store.save_config(&custom)?;
    assert_eq!(store.load_config(), custom);

    // Roundtrip with LanguagePreference::Auto and Light theme.
    let auto_cfg = AppConfig {
        language: LanguagePreference::Auto,
        theme: ThemePreference::Light,
        ..custom
    };
    store.save_config(&auto_cfg)?;
    assert_eq!(store.load_config(), auto_cfg);

    // Explicit object-tagged compatibility form {"explicit": "en"} and theme aliases deserialize cleanly.
    fs::write(
        &config_path,
        r#"{"language":{"explicit":"en"},"theme":"auto","update_channel":"preview"}"#,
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
