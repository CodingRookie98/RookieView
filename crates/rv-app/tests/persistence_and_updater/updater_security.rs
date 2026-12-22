// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::Ordering;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::rand::SystemRandom;
use ring::signature::Ed25519KeyPair;
use rv_app::updater::{
    ManifestTransport, UpdateChecker, UreqTransport, verify_ed25519_message, verify_sha256,
};
use rv_core::{AppConfig, UpdateChannel, UpdateMode, UpdateState};

use super::support::{SAMPLE_V2_MANIFEST, StubTransport, new_checker, sign_b64};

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
