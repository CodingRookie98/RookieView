// SPDX-License-Identifier: GPL-3.0-only

use rv_core::{AppConfig, UpdateChannel, UpdateState};

use super::support::{SAMPLE_V2_MANIFEST, StubTransport, new_checker};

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
