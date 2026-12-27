// SPDX-License-Identifier: GPL-3.0-only
//! BL-076 regressions: New Window must inherit explicit Settings choices (and the
//! remaining CLI `--profile` mask) from the shared cross-window state while unedited
//! profile fields keep BL-066 persistence isolation.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use rv_app::persistence::{ConfigStore, SharedWindowConfig};
use rv_core::cli_overrides::SharedCliOverrides;
use rv_core::{
    AppConfig, AppPaths, Command, Effect, EscAction, InputProfile, NavBoundaryPolicy,
    ThemePreference, UpdateMode, ViewerSession,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rookieview-bl076-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path)
            .unwrap_or_else(|err| panic!("create temp dir {}: {err}", path.display()));
        Self { path }
    }

    fn app_paths(&self) -> AppPaths {
        AppPaths {
            config_dir: self.path.join("config"),
            cache_dir: self.path.join("cache"),
            data_dir: self.path.join("data"),
            logs_dir: self.path.join("logs"),
            is_portable: false,
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Clone, Copy)]
enum CliProfile {
    Classic,
    Default,
}

impl CliProfile {
    fn apply(self, baseline: &AppConfig) -> AppConfig {
        let mut config = baseline.clone();
        match self {
            Self::Classic => {
                config.input_profile = InputProfile::ClassicZoom;
                config.esc_action = EscAction::ExitFullscreenOnly;
                config.nav_boundary = NavBoundaryPolicy::Wrap;
            }
            Self::Default => {
                config.input_profile = InputProfile::BandiViewDefault;
                config.esc_action = EscAction::ExitApp;
                config.nav_boundary = NavBoundaryPolicy::StopWithHint;
            }
        }
        config
    }
}

fn default_disk_baseline() -> AppConfig {
    AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        theme: ThemePreference::Light,
        update_mode: UpdateMode::CheckOnly,
        ..AppConfig::default()
    }
}

fn classic_disk_baseline() -> AppConfig {
    AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenOnly,
        nav_boundary: NavBoundaryPolicy::Wrap,
        ..default_disk_baseline()
    }
}

struct AppHarness {
    _dir: TempDir,
    store: ConfigStore,
    shared: SharedWindowConfig,
    live_mirror: Mutex<AppConfig>,
}

impl AppHarness {
    fn launch(label: &str, baseline: AppConfig, profile: CliProfile) -> Self {
        let dir = TempDir::new(label);
        let store = ConfigStore::new(dir.app_paths());
        store
            .save_config(&baseline)
            .unwrap_or_else(|err| panic!("seed disk config: {err}"));
        let loaded = store.load_config();
        let effective = profile.apply(&loaded);
        let shared = SharedWindowConfig::new(
            effective.clone(),
            Some(SharedCliOverrides::new(&loaded, &effective)),
        );
        let live_mirror = Mutex::new(effective);
        Self {
            _dir: dir,
            store,
            shared,
            live_mirror,
        }
    }

    fn open_window(&self) -> ViewerSession {
        let snapshot = self.shared.snapshot();
        let mut session = ViewerSession::with_config(snapshot.config);
        if let Some(overrides) = snapshot.cli_profile_overrides.as_ref() {
            session = session.with_shared_cli_profile_overrides(overrides);
        }
        session
    }

    fn persist(&self, session: &ViewerSession) {
        let persisted = session.config_for_persistence();
        self.shared
            .persist_config(&self.store, &persisted, &self.live_mirror)
            .unwrap_or_else(|err| panic!("persist session config: {err}"));
    }

    fn disk(&self) -> AppConfig {
        self.store.load_config()
    }

    fn live_mirror(&self) -> AppConfig {
        match self.live_mirror.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

#[test]
fn classic_explicit_choice_in_window_one_is_inherited_by_new_windows() {
    let baseline = default_disk_baseline();
    let harness = AppHarness::launch("classic-explicit", baseline.clone(), CliProfile::Classic);
    let mut window1 = harness.open_window();
    assert_eq!(window1.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(window1.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(window1.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(window1.has_cli_profile_overrides());

    // Explicitly choose the on-disk baseline value, which differs from the CLI override.
    assert_eq!(
        window1.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault)),
        vec![Effect::PersistConfig]
    );
    harness.persist(&window1);
    let disk = harness.disk();
    assert_eq!(disk.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(disk.esc_action, baseline.esc_action);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);
    assert_eq!(disk.theme, baseline.theme);
    assert_eq!(harness.live_mirror(), disk);

    let mut window2 = harness.open_window();
    assert_eq!(
        window2.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(window2.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(window2.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(window2.has_cli_profile_overrides());
    let projected = window2.config_for_persistence();
    assert_eq!(projected.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(projected.esc_action, baseline.esc_action);
    assert_eq!(projected.nav_boundary, baseline.nav_boundary);

    // Saving an unrelated setting in the new window keeps the released choice and the
    // still-masked fields' baseline isolation.
    assert_eq!(
        window2.dispatch(Command::SetTheme(ThemePreference::Dark)),
        vec![Effect::PersistConfig]
    );
    harness.persist(&window2);
    let disk = harness.disk();
    assert_eq!(disk.theme, ThemePreference::Dark);
    assert_eq!(disk.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(disk.esc_action, baseline.esc_action);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);
    assert_eq!(harness.live_mirror(), disk);

    let window3 = harness.open_window();
    assert_eq!(window3.config().theme, ThemePreference::Dark);
    assert_eq!(
        window3.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(window3.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(window3.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(
        window3.config_for_persistence().input_profile,
        InputProfile::BandiViewDefault
    );
}

#[test]
fn default_explicit_choices_equal_to_cli_values_stay_released_across_windows() {
    let baseline = classic_disk_baseline();
    let harness = AppHarness::launch("default-explicit", baseline.clone(), CliProfile::Default);
    let mut window1 = harness.open_window();
    assert_eq!(
        window1.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(window1.config().esc_action, EscAction::ExitApp);
    assert_eq!(
        window1.config().nav_boundary,
        NavBoundaryPolicy::StopWithHint
    );

    // Explicitly choosing the value supplied by --profile=default still releases the mask.
    assert_eq!(
        window1.dispatch(Command::SetEscAction(EscAction::ExitApp)),
        vec![Effect::PersistConfig]
    );
    harness.persist(&window1);
    let disk = harness.disk();
    assert_eq!(disk.esc_action, EscAction::ExitApp);
    assert_eq!(disk.input_profile, baseline.input_profile);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);

    let mut window2 = harness.open_window();
    assert_eq!(
        window2.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(window2.config().esc_action, EscAction::ExitApp);
    assert_eq!(
        window2.config().nav_boundary,
        NavBoundaryPolicy::StopWithHint
    );
    window2.dispatch(Command::SetTheme(ThemePreference::Dark));
    harness.persist(&window2);
    let disk = harness.disk();
    assert_eq!(disk.theme, ThemePreference::Dark);
    assert_eq!(disk.esc_action, EscAction::ExitApp);
    assert_eq!(disk.input_profile, baseline.input_profile);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);

    let mut window3 = harness.open_window();
    assert_eq!(window3.config().theme, ThemePreference::Dark);
    assert_eq!(window3.config().esc_action, EscAction::ExitApp);
    assert_eq!(
        window3.dispatch(Command::SetNavBoundary(NavBoundaryPolicy::StopWithHint)),
        vec![Effect::PersistConfig]
    );
    harness.persist(&window3);
    let disk = harness.disk();
    assert_eq!(disk.esc_action, EscAction::ExitApp);
    assert_eq!(disk.nav_boundary, NavBoundaryPolicy::StopWithHint);
    assert_eq!(disk.input_profile, baseline.input_profile);

    let mut window4 = harness.open_window();
    assert_eq!(
        window4.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(window4.config().esc_action, EscAction::ExitApp);
    assert_eq!(
        window4.config().nav_boundary,
        NavBoundaryPolicy::StopWithHint
    );
    assert!(window4.has_cli_profile_overrides());
    window4.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
    harness.persist(&window4);
    let disk = harness.disk();
    assert_eq!(disk.input_profile, InputProfile::ClassicZoom);
    assert_eq!(disk.esc_action, EscAction::ExitApp);
    assert_eq!(disk.nav_boundary, NavBoundaryPolicy::StopWithHint);

    let window5 = harness.open_window();
    assert!(!window5.has_cli_profile_overrides());
    assert_eq!(*window5.config(), disk);
    assert_eq!(window5.config_for_persistence(), disk);
}

#[test]
fn unedited_profile_fields_keep_cli_display_and_bl066_persistence_isolation_in_new_windows() {
    let baseline = default_disk_baseline();
    let harness = AppHarness::launch("unedited", baseline.clone(), CliProfile::Classic);
    let mut window1 = harness.open_window();
    window1.dispatch(Command::SetTheme(ThemePreference::Dark));
    harness.persist(&window1);
    let disk = harness.disk();
    assert_eq!(disk.theme, ThemePreference::Dark);
    assert_eq!(disk.input_profile, baseline.input_profile);
    assert_eq!(disk.esc_action, baseline.esc_action);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);

    let mut window2 = harness.open_window();
    assert_eq!(window2.config().theme, ThemePreference::Dark);
    assert_eq!(window2.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(window2.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(window2.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(window2.has_cli_profile_overrides());

    let mut next = window2.config().clone();
    next.last_update_check_unix_secs = 1_800_000_000;
    next.update_fail_count = 2;
    next.update_backoff_until_unix_secs = 1_800_007_200;
    window2.apply_config(next);
    harness.persist(&window2);
    let disk = harness.disk();
    assert_eq!(disk.last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(disk.update_fail_count, 2);
    assert_eq!(disk.update_backoff_until_unix_secs, 1_800_007_200);
    assert_eq!(disk.theme, ThemePreference::Dark);
    assert_eq!(disk.input_profile, baseline.input_profile);
    assert_eq!(disk.esc_action, baseline.esc_action);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);
    assert_eq!(harness.live_mirror(), disk);

    let window3 = harness.open_window();
    assert_eq!(window3.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(window3.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(window3.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(window3.config().last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(window3.config().theme, ThemePreference::Dark);
    let projected = window3.config_for_persistence();
    assert_eq!(projected.input_profile, baseline.input_profile);
    assert_eq!(projected.esc_action, baseline.esc_action);
    assert_eq!(projected.nav_boundary, baseline.nav_boundary);
    assert_eq!(projected.last_update_check_unix_secs, 1_800_000_000);
    assert!(window3.has_cli_profile_overrides());
}

#[test]
fn stale_existing_window_persists_shared_released_choice_without_clobbering() {
    let baseline = classic_disk_baseline();
    let harness = AppHarness::launch("stale-window", baseline.clone(), CliProfile::Default);
    let mut window1 = harness.open_window();
    let mut stale_window = harness.open_window();
    assert_eq!(
        window1.dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp)),
        vec![Effect::PersistConfig]
    );
    harness.persist(&window1);
    let disk = harness.disk();
    assert_eq!(disk.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(disk.input_profile, baseline.input_profile);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);

    // The stale window still shows the CLI override value, but saving its theme must
    // not revert the already released esc_action or leak the masked fields.
    assert_eq!(stale_window.config().esc_action, EscAction::ExitApp);
    stale_window.dispatch(Command::SetTheme(ThemePreference::Dark));
    harness.persist(&stale_window);
    let disk = harness.disk();
    assert_eq!(disk.theme, ThemePreference::Dark);
    assert_eq!(disk.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(disk.input_profile, baseline.input_profile);
    assert_eq!(disk.nav_boundary, baseline.nav_boundary);

    let window3 = harness.open_window();
    assert_eq!(window3.config().theme, ThemePreference::Dark);
    assert_eq!(
        window3.config().input_profile,
        InputProfile::BandiViewDefault
    );
    assert_eq!(
        window3.config().esc_action,
        EscAction::ExitFullscreenThenApp
    );
    assert_eq!(
        window3.config().nav_boundary,
        NavBoundaryPolicy::StopWithHint
    );
}

#[test]
fn older_window_republish_keeps_newer_explicit_choice_for_every_profile_field() {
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

    let baseline = AppConfig {
        update_mode: UpdateMode::AutoApplyOnExit,
        ..default_disk_baseline()
    };
    for (field, choose_x, matches_x, choose_y, matches_y) in cases {
        let harness = AppHarness::launch(
            &format!("republish-{field}"),
            baseline.clone(),
            CliProfile::Classic,
        );
        let mut window_a = harness.open_window();
        let mut window_b = harness.open_window();

        choose_x(&mut window_a);
        harness.persist(&window_a);
        let disk_after_x = harness.disk();
        assert!(
            matches_x(&disk_after_x),
            "{field}: window A must persist its explicit choice X"
        );

        choose_y(&mut window_b);
        harness.persist(&window_b);
        let disk_after_y = harness.disk();
        assert!(
            matches_y(&disk_after_y),
            "{field}: window B must persist its newer explicit choice Y"
        );
        assert_eq!(harness.live_mirror(), disk_after_y);

        // Saving an unrelated theme from the older window must keep Y in config.json,
        // the shared snapshot and the live_config mirror read by exit auto-apply.
        let _ = window_a.dispatch(Command::SetTheme(ThemePreference::Dark));
        harness.persist(&window_a);
        let disk_after_theme = harness.disk();
        assert!(
            matches_y(&disk_after_theme),
            "{field}: older theme save must keep B's newer explicit choice"
        );
        assert_eq!(disk_after_theme.theme, ThemePreference::Dark);
        let live_after_theme = harness.live_mirror();
        assert!(matches_y(&live_after_theme));
        assert_eq!(live_after_theme, disk_after_theme);
        assert_eq!(live_after_theme.update_mode, UpdateMode::AutoApplyOnExit);
        assert!(live_after_theme.update_mode.auto_apply_on_exit());
        let snapshot_after_theme = harness.shared.snapshot();
        assert!(matches_y(&snapshot_after_theme.config));

        // Background update-check metadata saved from the older window is the same path.
        let mut next = window_a.config().clone();
        next.last_update_check_unix_secs = 1_800_000_000;
        next.update_fail_count = 2;
        next.update_backoff_until_unix_secs = 1_800_007_200;
        window_a.apply_config(next);
        harness.persist(&window_a);
        let disk_after_metadata = harness.disk();
        assert!(
            matches_y(&disk_after_metadata),
            "{field}: older update-metadata save must keep B's newer explicit choice"
        );
        assert_eq!(
            disk_after_metadata.last_update_check_unix_secs,
            1_800_000_000
        );
        assert_eq!(disk_after_metadata.update_fail_count, 2);
        assert_eq!(
            disk_after_metadata.update_backoff_until_unix_secs,
            1_800_007_200
        );
        assert_eq!(disk_after_metadata.theme, ThemePreference::Dark);
        let live_after_metadata = harness.live_mirror();
        assert!(matches_y(&live_after_metadata));
        assert_eq!(live_after_metadata, disk_after_metadata);
        assert_eq!(live_after_metadata.update_mode, UpdateMode::AutoApplyOnExit);
        assert!(live_after_metadata.update_mode.auto_apply_on_exit());
        let snapshot_after_metadata = harness.shared.snapshot();
        assert!(matches_y(&snapshot_after_metadata.config));
        assert_eq!(
            snapshot_after_metadata.config.last_update_check_unix_secs,
            1_800_000_000
        );

        // Windows opened afterwards inherit B's explicit value, not A's stale one.
        let new_window = harness.open_window();
        assert!(
            matches_y(new_window.config()),
            "{field}: New Window must inherit B's newer explicit choice"
        );
        assert_eq!(new_window.config().theme, ThemePreference::Dark);
        assert_eq!(
            new_window.config().last_update_check_unix_secs,
            1_800_000_000
        );
        assert!(matches_y(&new_window.config_for_persistence()));
    }
}
