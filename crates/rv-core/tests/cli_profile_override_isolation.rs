// SPDX-License-Identifier: GPL-3.0-only
//! BL-066: temporary CLI `--profile` overrides must never leak into persisted config.

use std::path::PathBuf;

use rv_core::{
    AppConfig, Command, DeleteMode, Effect, EscAction, InputProfile, LanguagePreference,
    NavBoundaryPolicy, ThemePreference, UpdateChannel, UpdateMode, ViewerSession,
};

fn disk_baseline() -> AppConfig {
    AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        theme: ThemePreference::Light,
        update_mode: UpdateMode::CheckOnly,
        last_seen_version: Some("0.3.0".to_owned()),
        skipped_version: Some("0.2.4".to_owned()),
        ..AppConfig::default()
    }
}

fn classic_effective(baseline: &AppConfig) -> AppConfig {
    AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenOnly,
        nav_boundary: NavBoundaryPolicy::Wrap,
        ..baseline.clone()
    }
}

fn default_effective(baseline: &AppConfig) -> AppConfig {
    AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        ..baseline.clone()
    }
}

fn classic_session() -> (ViewerSession, AppConfig, AppConfig) {
    let baseline = disk_baseline();
    let effective = classic_effective(&baseline);
    let session =
        ViewerSession::with_config(effective.clone()).with_cli_profile_overrides(&baseline);
    (session, baseline, effective)
}

#[test]
fn without_cli_overrides_persistence_matches_live_config() {
    let baseline = disk_baseline();
    let mut session = ViewerSession::with_config(baseline.clone());
    assert!(!session.has_cli_profile_overrides());
    assert_eq!(session.config_for_persistence(), baseline);

    assert_eq!(
        session.dispatch(Command::SetTheme(ThemePreference::Dark)),
        vec![Effect::PersistConfig]
    );
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.theme, ThemePreference::Dark);
    assert_eq!(persisted, *session.config());
}

#[test]
fn classic_cli_override_is_stripped_but_live_effective_config_keeps_it() {
    let (session, baseline, effective) = classic_session();
    assert!(session.has_cli_profile_overrides());
    assert_eq!(session.config(), &effective);
    assert_eq!(session.config_for_persistence(), baseline);
    assert_eq!(session.config(), &effective);
}

#[test]
fn default_cli_override_over_classic_disk_baseline_is_stripped() {
    let baseline = AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenOnly,
        nav_boundary: NavBoundaryPolicy::Wrap,
        theme: ThemePreference::Dark,
        ..disk_baseline()
    };
    let effective = default_effective(&baseline);
    let session =
        ViewerSession::with_config(effective.clone()).with_cli_profile_overrides(&baseline);
    assert_eq!(session.config(), &effective);
    assert_eq!(session.config_for_persistence(), baseline);
}

#[test]
fn auto_update_metadata_save_preserves_cli_isolation_and_live_effective_config() {
    let (mut session, baseline, _) = classic_session();
    let mut next = session.config().clone();
    next.last_update_check_unix_secs = 1_800_000_123;
    next.update_fail_count = 2;
    next.update_backoff_until_unix_secs = 1_800_010_000;
    session.apply_config(next);

    let live = session.config();
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(live.last_update_check_unix_secs, 1_800_000_123);
    assert_eq!(live.update_fail_count, 2);
    assert_eq!(live.update_backoff_until_unix_secs, 1_800_010_000);
    assert!(session.has_cli_profile_overrides());

    let persisted = session.config_for_persistence();
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
    assert_eq!(persisted.last_update_check_unix_secs, 1_800_000_123);
    assert_eq!(persisted.update_fail_count, 2);
    assert_eq!(persisted.update_backoff_until_unix_secs, 1_800_010_000);
    assert_eq!(persisted.last_seen_version, baseline.last_seen_version);
    assert_eq!(persisted.theme, baseline.theme);
    assert_eq!(persisted.update_mode, baseline.update_mode);
    assert_eq!(persisted.skipped_version, baseline.skipped_version);
}

#[test]
fn dismiss_whats_new_last_seen_version_save_preserves_cli_isolation() {
    let (mut session, baseline, _) = classic_session();
    assert_eq!(
        session.dispatch(Command::DismissWhatsNew),
        Vec::<Effect>::new()
    );
    let mut next = session.config().clone();
    next.last_seen_version = Some("0.3.1".to_owned());
    session.apply_config(next);

    assert_eq!(session.config().last_seen_version.as_deref(), Some("0.3.1"));
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.last_seen_version.as_deref(), Some("0.3.1"));
    assert_eq!(
        persisted,
        AppConfig {
            last_seen_version: Some("0.3.1".to_owned()),
            ..baseline
        }
    );
}

#[test]
fn theme_save_preserves_cli_isolation() {
    let (mut session, baseline, _) = classic_session();
    assert_eq!(
        session.dispatch(Command::SetTheme(ThemePreference::Dark)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().theme, ThemePreference::Dark);
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(
        session.config_for_persistence(),
        AppConfig {
            theme: ThemePreference::Dark,
            ..baseline
        }
    );
}

#[test]
fn explicit_input_profile_choice_persists_even_when_it_matches_the_cli_override() {
    let (mut session, baseline, _) = classic_session();
    assert_eq!(
        session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom)),
        vec![Effect::PersistConfig]
    );
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.input_profile, InputProfile::ClassicZoom);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);

    assert_eq!(
        session.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.config().input_profile,
        InputProfile::BandiViewDefault
    );
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
}

#[test]
fn explicit_esc_action_choice_persists_only_that_field() {
    let (mut session, baseline, _) = classic_session();
    assert_eq!(
        session.dispatch(Command::SetEscAction(EscAction::ExitApp)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.config().esc_action, EscAction::ExitApp);
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(session.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(
        session.config_for_persistence(),
        AppConfig {
            esc_action: EscAction::ExitApp,
            ..baseline.clone()
        }
    );

    // Choosing the CLI-overridden value explicitly still releases the mask.
    assert_eq!(
        session.dispatch(Command::SetEscAction(EscAction::ExitFullscreenOnly)),
        vec![Effect::PersistConfig]
    );
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
}

#[test]
fn explicit_nav_boundary_choice_equal_to_override_persists_and_keeps_other_masks() {
    let (mut session, baseline, _) = classic_session();
    // The CLI classic override already yields Wrap; an explicit Settings pick must persist.
    assert_eq!(
        session.dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap)),
        vec![Effect::PersistConfig]
    );
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.esc_action, baseline.esc_action);
}

#[test]
fn explicit_choices_for_all_three_fields_allow_full_config_to_persist() {
    let (mut session, baseline, _) = classic_session();
    session.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
    session.dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp));
    session.dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap));
    assert!(!session.has_cli_profile_overrides());
    let persisted = session.config_for_persistence();
    assert_eq!(persisted, *session.config());
    assert_eq!(persisted.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(persisted.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(persisted.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(persisted.theme, baseline.theme);
}

#[test]
fn explicit_settings_choice_survives_subsequent_update_metadata_save() {
    let (mut session, baseline, _) = classic_session();
    session.dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp));
    let mut next = session.config().clone();
    next.last_update_check_unix_secs = 1_800_001_000;
    next.update_fail_count = 0;
    next.update_backoff_until_unix_secs = 0;
    session.apply_config(next);

    let persisted = session.config_for_persistence();
    assert_eq!(persisted.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
    assert_eq!(persisted.last_update_check_unix_secs, 1_800_001_000);
    assert_eq!(
        session.config().esc_action,
        EscAction::ExitFullscreenThenApp
    );
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);
}

#[test]
fn apply_config_keeps_masked_profile_fields_at_live_values_and_never_clears_masks() {
    let (mut session, baseline, _) = classic_session();
    let incoming = AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        theme: ThemePreference::Dark,
        last_seen_version: Some("0.3.1".to_owned()),
        ..session.config().clone()
    };
    session.apply_config(incoming);

    let live = session.config();
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(live.theme, ThemePreference::Dark);
    assert_eq!(live.last_seen_version.as_deref(), Some("0.3.1"));
    assert!(session.has_cli_profile_overrides());
    assert_eq!(
        session.config_for_persistence(),
        AppConfig {
            theme: ThemePreference::Dark,
            last_seen_version: Some("0.3.1".to_owned()),
            ..baseline
        }
    );
}

#[test]
fn apply_config_after_explicit_clear_adopts_incoming_value_only_for_that_field() {
    let (mut session, baseline, _) = classic_session();
    session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));

    let mut incoming = session.config().clone();
    incoming.input_profile = InputProfile::BandiViewDefault;
    incoming.theme = ThemePreference::Dark;
    session.apply_config(incoming);

    let live = session.config();
    assert_eq!(live.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(live.theme, ThemePreference::Dark);
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
    assert_eq!(persisted.theme, ThemePreference::Dark);
}

#[test]
fn set_nav_boundary_policy_setter_is_an_explicit_choice_and_releases_only_nav_mask() {
    let (mut session, baseline, _) = classic_session();
    session.set_nav_boundary_policy(NavBoundaryPolicy::StopWithHint);
    assert_eq!(
        session.config().nav_boundary,
        NavBoundaryPolicy::StopWithHint
    );
    let persisted = session.config_for_persistence();
    assert_eq!(persisted.nav_boundary, NavBoundaryPolicy::StopWithHint);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.esc_action, baseline.esc_action);
}

#[test]
fn other_settings_commands_update_persisted_config_without_releasing_cli_masks() {
    let (mut session, baseline, _) = classic_session();
    session.dispatch(Command::SetTheme(ThemePreference::Dark));
    session.dispatch(Command::SetLanguage(LanguagePreference::Explicit(
        "zh-CN".to_owned(),
    )));
    session.dispatch(Command::SetDeleteMode(DeleteMode::Permanent));
    session.dispatch(Command::SetUpdateMode(UpdateMode::AutoApplyOnExit));
    session.dispatch(Command::SetUpdateChannel(UpdateChannel::Preview));
    session.dispatch(Command::SetDebugLog(true));
    session.dispatch(Command::SetCacheBudgets {
        gpu_tile_budget_mib: 512,
        prefetch_budget_mib: 64,
    });
    session.dispatch(Command::SetPhotoFolders(vec![PathBuf::from("D:/Photos")]));
    session.dispatch(Command::SetUpdateManifestUrl(
        "  https://example.invalid/channels.json  ".to_owned(),
    ));
    session.dispatch(Command::SkipUpdateVersion("0.9.9".to_owned()));
    assert!(session.has_cli_profile_overrides());

    let persisted = session.config_for_persistence();
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
    assert_eq!(persisted.theme, ThemePreference::Dark);
    assert_eq!(
        persisted.language,
        LanguagePreference::Explicit("zh-CN".to_owned())
    );
    assert_eq!(persisted.delete_mode, DeleteMode::Permanent);
    assert_eq!(persisted.update_mode, UpdateMode::AutoApplyOnExit);
    assert_eq!(persisted.update_channel, UpdateChannel::Preview);
    assert!(persisted.debug_log);
    assert_eq!(persisted.gpu_tile_budget_mib, 512);
    assert_eq!(persisted.prefetch_budget_mib, 64);
    assert_eq!(persisted.photo_folders, vec![PathBuf::from("D:/Photos")]);
    assert_eq!(
        persisted.update_manifest_url,
        "https://example.invalid/channels.json"
    );
    assert_eq!(persisted.skipped_version.as_deref(), Some("0.9.9"));
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(session.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(session.config().nav_boundary, NavBoundaryPolicy::Wrap);
}

#[test]
fn reattaching_or_clearing_cli_overrides_resets_mask_state() {
    let baseline = disk_baseline();
    let effective = classic_effective(&baseline);
    let mut session = ViewerSession::with_config(effective.clone());
    session.set_cli_profile_overrides(&baseline);
    assert_eq!(session.config_for_persistence(), baseline);

    session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
    assert_eq!(
        session.config_for_persistence().input_profile,
        InputProfile::ClassicZoom
    );

    let other_baseline = AppConfig {
        esc_action: EscAction::ExitFullscreenThenApp,
        ..baseline
    };
    session.set_cli_profile_overrides(&other_baseline);
    assert_eq!(session.config_for_persistence(), other_baseline);

    session.clear_cli_profile_overrides();
    assert!(!session.has_cli_profile_overrides());
    assert_eq!(session.config_for_persistence(), *session.config());
    assert_eq!(session.config(), &effective);
}

#[test]
fn builder_and_in_place_cli_profile_overrides_match() {
    let baseline = disk_baseline();
    let effective = classic_effective(&baseline);
    let built = ViewerSession::with_config(effective.clone()).with_cli_profile_overrides(&baseline);
    let mut set_in_place = ViewerSession::with_config(effective);
    set_in_place.set_cli_profile_overrides(&baseline);
    assert_eq!(
        built.config_for_persistence(),
        set_in_place.config_for_persistence()
    );
    assert_eq!(built.config(), set_in_place.config());
}
