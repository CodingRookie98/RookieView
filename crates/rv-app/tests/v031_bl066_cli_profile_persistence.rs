// SPDX-License-Identifier: GPL-3.0-only
//! BL-066 app-level regressions: persisted config, live session config, and the shared
//! background config snapshot stay accurate while a temporary CLI `--profile` override is
//! active.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use rv_app::persistence::{ConfigStore, record_last_seen_version};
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
            "rookieview-bl066-{label}-{}-{id}",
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

    fn cache_dir(&self) -> PathBuf {
        self.path.join("cache")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn disk_baseline() -> AppConfig {
    AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        theme: ThemePreference::Light,
        update_mode: UpdateMode::CheckOnly,
        ..AppConfig::default()
    }
}

fn classic_override(baseline: &AppConfig) -> AppConfig {
    AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenOnly,
        nav_boundary: NavBoundaryPolicy::Wrap,
        ..baseline.clone()
    }
}

struct Fixture {
    dir: TempDir,
    store: ConfigStore,
    baseline: AppConfig,
    session: ViewerSession,
    live_mirror: Mutex<AppConfig>,
}

impl Fixture {
    fn classic(label: &str) -> Self {
        let dir = TempDir::new(label);
        let store = ConfigStore::new(dir.app_paths());
        store
            .save_config(&disk_baseline())
            .unwrap_or_else(|err| panic!("seed disk config: {err}"));
        let baseline = store.load_config();
        let session = ViewerSession::with_config(classic_override(&baseline))
            .with_cli_profile_overrides(&baseline);
        let live_mirror = Mutex::new(session.config().clone());
        Self {
            dir,
            store,
            baseline,
            session,
            live_mirror,
        }
    }

    fn persist(&self) {
        self.store
            .save_config_and_sync_live(&self.session.config_for_persistence(), &self.live_mirror)
            .unwrap_or_else(|err| panic!("persist session config: {err}"));
    }

    fn live_mirror(&self) -> AppConfig {
        match self.live_mirror.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

#[test]
fn auto_update_metadata_save_persists_timestamps_without_cli_profile_leak() {
    let mut fx = Fixture::classic("auto-update");
    let mut next_cfg = fx.session.config().clone();
    next_cfg.last_update_check_unix_secs = 1_800_000_000;
    next_cfg.update_fail_count = 2;
    next_cfg.update_backoff_until_unix_secs = 1_800_007_200;
    fx.session.apply_config(next_cfg);
    fx.persist();

    let disk = fx.store.load_config();
    assert_eq!(disk.input_profile, fx.baseline.input_profile);
    assert_eq!(disk.esc_action, fx.baseline.esc_action);
    assert_eq!(disk.nav_boundary, fx.baseline.nav_boundary);
    assert_eq!(disk.last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(disk.update_fail_count, 2);
    assert_eq!(disk.update_backoff_until_unix_secs, 1_800_007_200);
    assert_eq!(disk.theme, fx.baseline.theme);
    assert_eq!(disk.update_mode, UpdateMode::CheckOnly);

    let live = fx.session.config();
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(live.last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(live.update_fail_count, 2);
    assert_eq!(live.update_backoff_until_unix_secs, 1_800_007_200);
    assert_eq!(
        fx.live_mirror(),
        disk,
        "background snapshot mirrors the persisted config"
    );
    assert!(
        !fx.dir.cache_dir().exists(),
        "config persistence must not fabricate the reserved cache_dir"
    );
}

#[test]
fn theme_save_via_persist_config_effect_keeps_cli_overrides_out_of_disk() {
    let mut fx = Fixture::classic("theme");
    assert_eq!(
        fx.session
            .dispatch(Command::SetTheme(ThemePreference::Dark)),
        vec![Effect::PersistConfig]
    );
    fx.persist();

    let disk = fx.store.load_config();
    assert_eq!(disk.theme, ThemePreference::Dark);
    assert_eq!(disk.input_profile, fx.baseline.input_profile);
    assert_eq!(disk.esc_action, fx.baseline.esc_action);
    assert_eq!(disk.nav_boundary, fx.baseline.nav_boundary);
    let live = fx.session.config();
    assert_eq!(live.theme, ThemePreference::Dark);
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(fx.live_mirror(), disk);
}

#[test]
fn explicit_settings_choices_clear_only_their_cli_mask_and_persist() {
    let mut fx = Fixture::classic("settings");
    assert_eq!(
        fx.session
            .dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp)),
        vec![Effect::PersistConfig]
    );
    fx.persist();
    let disk = fx.store.load_config();
    assert_eq!(disk.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(disk.input_profile, fx.baseline.input_profile);
    assert_eq!(disk.nav_boundary, fx.baseline.nav_boundary);
    assert_eq!(
        fx.session.config().esc_action,
        EscAction::ExitFullscreenThenApp
    );

    // Explicitly choosing the value already supplied by `--profile=classic` also persists it.
    assert_eq!(
        fx.session
            .dispatch(Command::SetInputProfile(InputProfile::ClassicZoom)),
        vec![Effect::PersistConfig]
    );
    fx.persist();
    let disk = fx.store.load_config();
    assert_eq!(disk.input_profile, InputProfile::ClassicZoom);
    assert_eq!(disk.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(disk.nav_boundary, fx.baseline.nav_boundary);

    assert_eq!(
        fx.session
            .dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap)),
        vec![Effect::PersistConfig]
    );
    fx.persist();
    let disk = fx.store.load_config();
    assert_eq!(disk.input_profile, InputProfile::ClassicZoom);
    assert_eq!(disk.esc_action, EscAction::ExitFullscreenThenApp);
    assert_eq!(disk.nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(!fx.session.has_cli_profile_overrides());
    assert_eq!(disk, *fx.session.config());
    assert_eq!(fx.live_mirror(), disk);
}

#[test]
fn dismiss_whats_new_version_save_persists_last_seen_without_cli_profile_leak() {
    let mut fx = Fixture::classic("whats-new");
    assert_eq!(
        fx.session.dispatch(Command::DismissWhatsNew),
        Vec::<Effect>::new()
    );
    let mut next_cfg = fx.session.config().clone();
    next_cfg.last_seen_version = Some("0.3.1".to_owned());
    fx.session.apply_config(next_cfg);
    fx.persist();

    let disk = fx.store.load_config();
    assert_eq!(disk.last_seen_version.as_deref(), Some("0.3.1"));
    assert_eq!(disk.input_profile, fx.baseline.input_profile);
    assert_eq!(disk.esc_action, fx.baseline.esc_action);
    assert_eq!(disk.nav_boundary, fx.baseline.nav_boundary);
    assert_eq!(
        fx.session.config().last_seen_version.as_deref(),
        Some("0.3.1")
    );
    assert_eq!(fx.session.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(fx.live_mirror(), disk);
}

#[test]
fn fresh_install_classic_override_update_save_writes_default_profile_baseline() {
    let dir = TempDir::new("fresh");
    let store = ConfigStore::new(dir.app_paths());
    let baseline = store.load_config();
    assert_eq!(baseline, AppConfig::default());
    let mut session = ViewerSession::with_config(classic_override(&baseline))
        .with_cli_profile_overrides(&baseline);
    let live_mirror = Mutex::new(session.config().clone());

    let mut next_cfg = session.config().clone();
    next_cfg.last_update_check_unix_secs = 1_800_000_000;
    session.apply_config(next_cfg);
    store
        .save_config_and_sync_live(&session.config_for_persistence(), &live_mirror)
        .expect("persist fresh-install config");

    let disk = store.load_config();
    assert_eq!(disk.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(disk.esc_action, EscAction::ExitApp);
    assert_eq!(disk.nav_boundary, NavBoundaryPolicy::StopWithHint);
    assert_eq!(disk.last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);
    assert_eq!(session.config().esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(session.config().nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(!dir.cache_dir().exists());
}

#[test]
fn delayed_last_seen_marker_after_update_save_keeps_persisted_profile_baseline() {
    let mut fx = Fixture::classic("mark-seen");
    let mut next_cfg = fx.session.config().clone();
    next_cfg.last_update_check_unix_secs = 1_800_000_000;
    fx.session.apply_config(next_cfg);
    fx.persist();

    record_last_seen_version(&fx.store, &fx.live_mirror, "0.3.1").expect("record last seen");
    let disk = fx.store.load_config();
    assert_eq!(disk.last_seen_version.as_deref(), Some("0.3.1"));
    assert_eq!(disk.last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(disk.input_profile, fx.baseline.input_profile);
    assert_eq!(disk.esc_action, fx.baseline.esc_action);
    assert_eq!(disk.nav_boundary, fx.baseline.nav_boundary);
    let mirror = fx.live_mirror();
    assert_eq!(mirror.last_seen_version.as_deref(), Some("0.3.1"));
    assert_eq!(mirror.last_update_check_unix_secs, 1_800_000_000);
}
