// SPDX-License-Identifier: GPL-3.0-only
//! v0.1.2 domain contract tests: update modes, backoff, bilingual notes, public key, and commands.

use std::path::PathBuf;

use rv_core::{
    AppConfig, Command, Effect, UPDATE_SIGNING_PUBLIC_KEY_B64, UPDATE_SIGNING_PUBLIC_KEY_HEX,
    UpdateChannel, UpdateCheckOutcome, UpdateDownloadProgress, UpdateInfo, UpdateMode, UpdateNotes,
    UpdateState, ViewerSession, WhatsNewPresentation, decide_whats_new_presentation,
    normalize_photo_folders, should_show_whats_new, update_backoff_secs_for_failure,
    version_is_newer,
};

fn decode_base64_standard(input: &str) -> Vec<u8> {
    let mut values = Vec::new();
    for ch in input.bytes() {
        let value = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => panic!("unexpected base64 character"),
        };
        values.push(value);
    }
    let mut out = Vec::with_capacity(values.len() * 3 / 4);
    for chunk in values.chunks(4) {
        out.push((chunk[0] << 2) | (chunk[1] >> 4));
        if chunk.len() > 2 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() > 3 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    out
}

fn decode_hex(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    assert_eq!(bytes.len() % 2, 0);
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs
        .iter()
        .map(|pair| {
            let hi = match (pair[0] as char).to_digit(16) {
                Some(v) => v as u8,
                None => panic!("invalid hex digit"),
            };
            let lo = match (pair[1] as char).to_digit(16) {
                Some(v) => v as u8,
                None => panic!("invalid hex digit"),
            };
            (hi << 4) | lo
        })
        .collect()
}

#[test]
fn update_signing_public_key_decodes_to_exact_32_bytes_in_both_encodings() {
    let from_b64 = decode_base64_standard(UPDATE_SIGNING_PUBLIC_KEY_B64);
    let from_hex = decode_hex(UPDATE_SIGNING_PUBLIC_KEY_HEX);
    assert_eq!(from_b64.len(), 32);
    assert_eq!(from_hex.len(), 32);
    assert_eq!(from_b64, from_hex);
    assert_eq!(
        UPDATE_SIGNING_PUBLIC_KEY_B64,
        "fWo0IMuKQCYcGpcfGgIRSOiCPOqe9Xbmhsk2/zUV0SM="
    );
}

#[test]
fn update_mode_rank_and_legacy_mapping_are_consistent() {
    assert_eq!(UpdateMode::default(), UpdateMode::CheckOnly);
    let modes = [
        UpdateMode::Manual,
        UpdateMode::CheckOnly,
        UpdateMode::AutoDownload,
        UpdateMode::AutoApplyOnExit,
    ];
    for (rank, mode) in modes.iter().enumerate() {
        assert_eq!(mode.rank(), rank as u8);
        assert_eq!(UpdateMode::from_rank(rank as u8), *mode);
    }
    assert_eq!(UpdateMode::from_rank(250), UpdateMode::AutoApplyOnExit);

    assert_eq!(UpdateMode::from_auto_check(false), UpdateMode::Manual);
    assert_eq!(UpdateMode::from_auto_check(true), UpdateMode::CheckOnly);
    assert!(!UpdateMode::Manual.auto_check());
    assert!(UpdateMode::CheckOnly.auto_check());
    assert!(!UpdateMode::CheckOnly.auto_download());
    assert!(UpdateMode::AutoDownload.auto_download());
    assert!(!UpdateMode::AutoDownload.auto_apply_on_exit());
    assert!(UpdateMode::AutoApplyOnExit.auto_apply_on_exit());
    assert!(UpdateMode::AutoApplyOnExit.compatible_auto_check());
    assert!(!UpdateMode::Manual.compatible_auto_check());
}

#[test]
fn failure_backoff_grows_one_hour_six_hours_then_caps_at_24_hours() {
    assert_eq!(update_backoff_secs_for_failure(0), 0);
    assert_eq!(update_backoff_secs_for_failure(1), 3_600);
    assert_eq!(update_backoff_secs_for_failure(2), 21_600);
    assert_eq!(update_backoff_secs_for_failure(3), 86_400);
    assert_eq!(update_backoff_secs_for_failure(4), 86_400);
    assert_eq!(update_backoff_secs_for_failure(u32::MAX), 86_400);
}

#[test]
fn release_notes_select_locale_and_fall_back_to_english() {
    let notes = UpdateNotes {
        version: "0.1.2".to_owned(),
        published_at: "2026-12-19T00:00:00Z".to_owned(),
        en: rv_core::LocalizedReleaseNotes {
            added: vec!["Settings".to_owned()],
            changed: vec![],
            fixed: vec!["Move fallback".to_owned()],
        },
        zh_cn: rv_core::LocalizedReleaseNotes {
            added: vec!["设置中心".to_owned()],
            changed: vec![],
            fixed: vec!["移动回退".to_owned()],
        },
    };
    assert!(!notes.is_empty());
    assert_eq!(notes.localized("zh-CN").added, vec!["设置中心".to_owned()]);
    assert_eq!(notes.localized("zh").added, vec!["设置中心".to_owned()]);
    assert_eq!(notes.localized("en").added, vec!["Settings".to_owned()]);
    assert_eq!(notes.localized("fr").added, vec!["Settings".to_owned()]);
    assert!(UpdateNotes::default().is_empty());
    assert!(rv_core::LocalizedReleaseNotes::default().is_empty());
}

#[test]
fn photo_folder_normalization_caps_at_20_and_deduplicates_preserving_order() {
    let folders: Vec<PathBuf> = (0..25).map(|i| PathBuf::from(format!("dir-{i}"))).collect();
    let normalized = normalize_photo_folders(folders);
    assert_eq!(normalized.len(), 20);
    assert_eq!(normalized[0], PathBuf::from("dir-0"));
    assert_eq!(normalized[19], PathBuf::from("dir-19"));

    let with_dupes = vec![
        PathBuf::from(""),
        PathBuf::from("a"),
        PathBuf::from("b"),
        PathBuf::from("a"),
        PathBuf::from("c"),
    ];
    assert_eq!(
        normalize_photo_folders(with_dupes),
        vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")]
    );
}

#[test]
fn whats_new_decision_distinguishes_fresh_install_upgrade_modal_and_banner() {
    assert!(!should_show_whats_new("0.1.2", None, false));
    assert_eq!(
        decide_whats_new_presentation("0.1.2", None, false, false, false),
        WhatsNewPresentation::None
    );
    assert!(should_show_whats_new("0.1.2", None, true));
    assert_eq!(
        decide_whats_new_presentation("0.1.2", None, true, false, false),
        WhatsNewPresentation::Modal
    );
    assert_eq!(
        decide_whats_new_presentation("0.1.2", None, true, false, true),
        WhatsNewPresentation::Banner
    );
    assert_eq!(
        decide_whats_new_presentation("0.1.2", None, true, true, true),
        WhatsNewPresentation::Modal
    );
    assert_eq!(
        decide_whats_new_presentation("0.1.2", Some("0.1.2"), true, true, false),
        WhatsNewPresentation::None
    );
    assert_eq!(
        decide_whats_new_presentation("0.1.2", Some("0.1.1"), true, false, true),
        WhatsNewPresentation::Banner
    );
}

#[test]
fn settings_commands_update_config_and_emit_persist_effects() {
    let mut session = ViewerSession::with_config(AppConfig::default());

    assert_eq!(
        session.dispatch(Command::SetUpdateMode(UpdateMode::AutoDownload)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.update_mode,
        UpdateMode::AutoDownload
    );
    assert_eq!(
        session.dispatch(Command::SetInputProfile(rv_core::InputProfile::ClassicZoom)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.input_profile,
        rv_core::InputProfile::ClassicZoom
    );
    assert_eq!(
        session.dispatch(Command::SetEscAction(
            rv_core::EscAction::ExitFullscreenOnly
        )),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.esc_action,
        rv_core::EscAction::ExitFullscreenOnly
    );
    assert_eq!(
        session.dispatch(Command::SetNavBoundary(rv_core::NavBoundaryPolicy::Wrap)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.nav_boundary,
        rv_core::NavBoundaryPolicy::Wrap
    );
    assert_eq!(
        session.dispatch(Command::SetDebugLog(true)),
        vec![Effect::PersistConfig]
    );
    assert!(session.snapshot().config.debug_log);
    assert_eq!(
        session.dispatch(Command::SetCacheBudgets {
            gpu_tile_budget_mib: 512,
            prefetch_budget_mib: 128,
        }),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.snapshot().config.gpu_tile_budget_mib, 512);
    assert_eq!(session.snapshot().config.prefetch_budget_mib, 128);

    assert_eq!(
        session.dispatch(Command::SetPhotoFolders(vec![
            PathBuf::from("a"),
            PathBuf::from("a"),
            PathBuf::from("b"),
        ])),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.photo_folders,
        &[PathBuf::from("a"), PathBuf::from("b")]
    );
    assert_eq!(
        session.dispatch(Command::AddPhotoFolder(PathBuf::from("a"))),
        Vec::<Effect>::new()
    );
    assert_eq!(
        session.dispatch(Command::AddPhotoFolder(PathBuf::from("c"))),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.dispatch(Command::RemovePhotoFolder(99)),
        Vec::<Effect>::new()
    );
    assert_eq!(
        session.dispatch(Command::RemovePhotoFolder(1)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.photo_folders,
        &[PathBuf::from("a"), PathBuf::from("c")]
    );

    assert_eq!(
        session.dispatch(Command::SetUpdateManifestUrl(
            "  https://example.invalid/channels.json  ".to_owned()
        )),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().config.update_manifest_url,
        "https://example.invalid/channels.json"
    );
    assert_eq!(
        session.dispatch(Command::StartUpdateDownload),
        vec![Effect::StartUpdateDownload]
    );
    assert_eq!(
        session.dispatch(Command::CancelUpdateDownload),
        vec![Effect::CancelUpdateDownload]
    );
    assert_eq!(
        session.dispatch(Command::ApplyUpdateAndRestart),
        vec![Effect::ApplyUpdateAndRestart]
    );
    assert_eq!(
        session.dispatch(Command::RestartApp),
        vec![Effect::RestartApp]
    );
    assert_eq!(
        session.dispatch(Command::DismissWhatsNew),
        Vec::<Effect>::new()
    );
    assert!(session.snapshot().update.whats_new_dismissed);
}

#[test]
fn update_state_and_outcome_carry_download_and_ready_payloads() {
    let info = UpdateInfo {
        version: "0.2.0".to_owned(),
        channel: UpdateChannel::Stable,
        release_notes_url: "https://example.invalid/releases/tag/v0.2.0".to_owned(),
        assets: Default::default(),
        notes: None,
    };
    let downloading = UpdateState::Downloading(UpdateDownloadProgress {
        version: "0.2.0".to_owned(),
        downloaded_bytes: 10,
        total_bytes: 100,
    });
    assert!(matches!(downloading, UpdateState::Downloading(p) if p.total_bytes == 100));
    assert!(matches!(
        UpdateState::ReadyToInstall(info),
        UpdateState::ReadyToInstall(i) if i.version == "0.2.0"
    ));
    assert!(matches!(
        UpdateState::Failed("boom".to_owned()),
        UpdateState::Failed(_)
    ));
    let outcome = UpdateCheckOutcome {
        state: UpdateState::Failed("network".to_owned()),
        attempted: true,
        checked_at_unix_secs: 1_000,
        next_check_at_unix_secs: 4_600,
        failed: true,
        next_fail_count: 1,
        next_backoff_until_unix_secs: 4_600,
    };
    assert!(outcome.failed);
    assert!(outcome.attempted);
    assert_eq!(outcome.next_fail_count, 1);
    assert_eq!(
        outcome.next_check_at_unix_secs - outcome.checked_at_unix_secs,
        3_600
    );
}

#[test]
fn whats_new_semver_gate_does_not_show_on_same_or_older_or_downgrade() {
    assert!(version_is_newer("0.1.2", "0.1.1"));
    assert!(version_is_newer("0.2.0", "0.1.9"));
    assert!(version_is_newer("0.2.0", "0.2.0-preview.1"));
    assert!(version_is_newer("0.2.0-preview.2", "0.2.0-preview.1"));
    assert!(version_is_newer("1.0.0", "0.99.99"));
    assert!(!version_is_newer("0.1.1", "0.1.2"));
    assert!(!version_is_newer("0.1.2", "0.1.2"));
    assert!(!version_is_newer("0.2.0-preview.1", "0.2.0"));
    assert!(!version_is_newer("0.1.2", "0.2.0"));
    assert_eq!(
        decide_whats_new_presentation("0.1.2", Some("0.2.0"), true, true, false),
        WhatsNewPresentation::None
    );
    assert_eq!(
        decide_whats_new_presentation("0.1.2", Some("0.1.2"), true, true, false),
        WhatsNewPresentation::None
    );
    assert_eq!(
        decide_whats_new_presentation("0.1.2", Some("0.1.1"), true, false, false),
        WhatsNewPresentation::Modal
    );
}

#[test]
fn update_commands_are_gated_while_downloading_or_ready_to_install() {
    let mut session = ViewerSession::with_config(AppConfig::default());
    session.on_update_state(UpdateState::Downloading(UpdateDownloadProgress {
        version: "0.2.0".to_owned(),
        downloaded_bytes: 10,
        total_bytes: 100,
    }));
    assert_eq!(
        session.dispatch(Command::CheckForUpdates { manual: false }),
        Vec::<Effect>::new()
    );
    assert!(matches!(
        session.snapshot().update.state,
        UpdateState::Downloading(_)
    ));
    assert_eq!(
        session.dispatch(Command::StartUpdateDownload),
        Vec::<Effect>::new()
    );
    let info = UpdateInfo {
        version: "0.2.0".to_owned(),
        channel: UpdateChannel::Stable,
        release_notes_url: "https://example.invalid/releases/v0.2.0".to_owned(),
        assets: Default::default(),
        notes: None,
    };
    session.on_update_state(UpdateState::ReadyToInstall(info));
    assert_eq!(
        session.dispatch(Command::CheckForUpdates { manual: true }),
        Vec::<Effect>::new()
    );
    assert_eq!(
        session.dispatch(Command::StartUpdateDownload),
        Vec::<Effect>::new()
    );
    // Available/Failed states allow a fresh check and a new download.
    session.on_update_state(UpdateState::Failed("boom".to_owned()));
    assert_eq!(
        session.dispatch(Command::CheckForUpdates { manual: true }),
        vec![Effect::FetchUpdateManifest { manual: true }]
    );
    session.on_update_state(UpdateState::Available(UpdateInfo {
        version: "0.2.0".to_owned(),
        channel: UpdateChannel::Stable,
        release_notes_url: "https://example.invalid/releases/v0.2.0".to_owned(),
        assets: Default::default(),
        notes: None,
    }));
    assert_eq!(
        session.dispatch(Command::StartUpdateDownload),
        vec![Effect::StartUpdateDownload]
    );
}
