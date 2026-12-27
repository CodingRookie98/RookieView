// SPDX-License-Identifier: GPL-3.0-only
//! BL-076: process-wide CLI `--profile` override state shared by all viewer windows.

use rv_core::cli_overrides::SharedCliOverrides;
use rv_core::{
    AppConfig, Command, EscAction, InputProfile, NavBoundaryPolicy, ThemePreference, ViewerSession,
};

fn baseline() -> AppConfig {
    AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        theme: ThemePreference::Light,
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

fn open_window(shared: &SharedCliOverrides, effective: AppConfig) -> ViewerSession {
    ViewerSession::with_config(effective).with_shared_cli_profile_overrides(shared)
}

fn effective_after_persist(shared: &SharedCliOverrides, persisted: &AppConfig) -> AppConfig {
    let mut effective = persisted.clone();
    shared.apply_effective_profile_values(&mut effective);
    effective
}

#[test]
fn shared_release_is_inherited_with_remaining_masks_by_later_windows() {
    let baseline = baseline();
    let shared = SharedCliOverrides::new(&baseline, &classic_effective(&baseline));
    let mut first = open_window(&shared, classic_effective(&baseline));
    first.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
    let persisted_first = first.config_for_persistence();
    assert_eq!(
        persisted_first.input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(persisted_first.esc_action, baseline.esc_action);
    assert_eq!(persisted_first.nav_boundary, baseline.nav_boundary);

    let effective = effective_after_persist(&shared, &persisted_first);
    assert_eq!(effective.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(effective.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(effective.nav_boundary, NavBoundaryPolicy::Wrap);
    let mut second = open_window(&shared, effective);
    assert!(second.has_cli_profile_overrides());
    second.dispatch(Command::SetTheme(ThemePreference::Dark));
    let persisted_second = second.config_for_persistence();
    assert_eq!(persisted_second.theme, ThemePreference::Dark);
    assert_eq!(
        persisted_second.input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(persisted_second.esc_action, baseline.esc_action);
    assert_eq!(persisted_second.nav_boundary, baseline.nav_boundary);
    assert_eq!(
        second.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(second.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(second.config().nav_boundary, NavBoundaryPolicy::Wrap);
}

#[test]
fn shared_release_accepts_explicit_choices_equal_to_cli_override_or_baseline() {
    let baseline = baseline();
    let shared = SharedCliOverrides::new(&baseline, &classic_effective(&baseline));
    let mut first = open_window(&shared, classic_effective(&baseline));
    // Equal to the CLI override value (ExitFullscreenOnly), not the baseline value.
    first.dispatch(Command::SetEscAction(EscAction::ExitFullscreenOnly));
    let persisted = first.config_for_persistence();
    assert_eq!(persisted.esc_action, EscAction::ExitFullscreenOnly);
    let effective = effective_after_persist(&shared, &persisted);
    let second = open_window(&shared, effective);
    assert_eq!(second.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(
        second.config_for_persistence().esc_action,
        EscAction::ExitFullscreenOnly
    );
    assert_eq!(
        second.config_for_persistence().input_profile,
        baseline.input_profile
    );

    let shared = SharedCliOverrides::new(&baseline, &classic_effective(&baseline));
    let mut first = open_window(&shared, classic_effective(&baseline));
    // Equal to the on-disk baseline (BandiViewDefault), not the CLI override value.
    first.dispatch(Command::SetInputProfile(baseline.input_profile));
    let persisted = first.config_for_persistence();
    let effective = effective_after_persist(&shared, &persisted);
    assert_eq!(effective.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(effective.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(effective.nav_boundary, NavBoundaryPolicy::Wrap);
    let second = open_window(&shared, effective);
    assert_eq!(
        second.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(
        second.config_for_persistence().input_profile,
        InputProfile::BandiViewDefault
    );
}

#[test]
fn shared_stale_and_inherited_windows_do_not_revert_newer_explicit_choice() {
    let baseline = baseline();
    let shared = SharedCliOverrides::new(&baseline, &classic_effective(&baseline));
    let mut first = open_window(&shared, classic_effective(&baseline));
    let stale = open_window(&shared, classic_effective(&baseline));
    first.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
    let persisted_first = first.config_for_persistence();
    assert_eq!(
        persisted_first.input_profile,
        InputProfile::BandiViewDefault
    );

    // A window opened before the release still shows the CLI override for input_profile,
    // yet its own save resolves the released field to the latest explicit value.
    assert_eq!(stale.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(
        stale.config_for_persistence().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(
        stale.config_for_persistence().esc_action,
        baseline.esc_action
    );
    assert_eq!(
        stale.config_for_persistence().nav_boundary,
        baseline.nav_boundary
    );

    let effective = effective_after_persist(&shared, &persisted_first);
    let mut inherited = open_window(&shared, effective);
    // A newer explicit choice in the first window wins over the inherited value when the
    // second window saves an unrelated setting.
    first.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
    assert_eq!(
        first.config_for_persistence().input_profile,
        InputProfile::ClassicZoom
    );
    inherited.dispatch(Command::SetTheme(ThemePreference::Dark));
    let persisted_inherited = inherited.config_for_persistence();
    assert_eq!(persisted_inherited.input_profile, InputProfile::ClassicZoom);
    assert_eq!(persisted_inherited.theme, ThemePreference::Dark);
    assert_eq!(persisted_inherited.esc_action, baseline.esc_action);
    assert_eq!(persisted_inherited.nav_boundary, baseline.nav_boundary);

    // An explicit choice made in the second window still becomes the latest value.
    inherited.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
    assert_eq!(
        inherited.config_for_persistence().input_profile,
        InputProfile::BandiViewDefault
    );
}

#[test]
fn older_window_republish_never_reverts_newer_explicit_choice_in_any_profile_field() {
    type Choose = fn(&mut ViewerSession);
    type Matches = fn(&AppConfig) -> bool;
    let cases: [(&str, Choose, Matches, Choose, Matches); 3] = [
        (
            "input_profile",
            |session| {
                let _ = session.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
            },
            |config| config.input_profile == InputProfile::BandiViewDefault,
            |session| {
                let _ = session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
            },
            |config| config.input_profile == InputProfile::ClassicZoom,
        ),
        (
            "esc_action",
            |session| {
                let _ = session.dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp));
            },
            |config| config.esc_action == EscAction::ExitFullscreenThenApp,
            |session| {
                let _ = session.dispatch(Command::SetEscAction(EscAction::ExitApp));
            },
            |config| config.esc_action == EscAction::ExitApp,
        ),
        (
            "nav_boundary",
            |session| {
                let _ = session.dispatch(Command::SetNavBoundary(NavBoundaryPolicy::StopWithHint));
            },
            |config| config.nav_boundary == NavBoundaryPolicy::StopWithHint,
            |session| {
                let _ = session.dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap));
            },
            |config| config.nav_boundary == NavBoundaryPolicy::Wrap,
        ),
    ];

    for (field, choose_x, matches_x, choose_y, matches_y) in cases {
        let baseline = baseline();
        let effective = classic_effective(&baseline);
        let shared = SharedCliOverrides::new(&baseline, &effective);
        let mut older = open_window(&shared, effective.clone());
        let mut newer = open_window(&shared, effective);

        choose_x(&mut older);
        let persisted_x = older.config_for_persistence();
        assert!(
            matches_x(&persisted_x),
            "{field}: A must persist explicit X"
        );
        choose_y(&mut newer);
        let persisted_y = newer.config_for_persistence();
        assert!(
            matches_y(&persisted_y),
            "{field}: B must persist explicit Y"
        );

        // Unrelated theme save from the older window only reads shared.latest.
        let _ = older.dispatch(Command::SetTheme(ThemePreference::Dark));
        let persisted_theme = older.config_for_persistence();
        assert!(
            matches_y(&persisted_theme),
            "{field}: older theme save must keep B's newer explicit choice"
        );
        assert_eq!(persisted_theme.theme, ThemePreference::Dark);
        let effective_theme = effective_after_persist(&shared, &persisted_theme);
        assert!(matches_y(&effective_theme));
        let inherited = open_window(&shared, effective_theme);
        assert!(matches_y(inherited.config()));
        assert!(matches_y(&inherited.config_for_persistence()));

        // Update-check metadata persistence from the older window must also keep B's choice.
        let mut next = older.config().clone();
        next.last_update_check_unix_secs = 1_800_000_000;
        next.update_fail_count = 2;
        next.update_backoff_until_unix_secs = 1_800_007_200;
        older.apply_config(next);
        let persisted_metadata = older.config_for_persistence();
        assert!(
            matches_y(&persisted_metadata),
            "{field}: older update-metadata save must keep B's newer explicit choice"
        );
        assert_eq!(
            persisted_metadata.last_update_check_unix_secs,
            1_800_000_000
        );
        assert_eq!(persisted_metadata.update_fail_count, 2);
        assert_eq!(
            persisted_metadata.update_backoff_until_unix_secs,
            1_800_007_200
        );
        assert_eq!(persisted_metadata.theme, ThemePreference::Dark);
        let effective_metadata = effective_after_persist(&shared, &persisted_metadata);
        assert!(matches_y(&effective_metadata));
        let latest_window = open_window(&shared, effective_metadata);
        assert!(matches_y(latest_window.config()));
        assert!(matches_y(&latest_window.config_for_persistence()));
    }
}
