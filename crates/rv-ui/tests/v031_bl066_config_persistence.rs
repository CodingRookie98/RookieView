// SPDX-License-Identifier: GPL-3.0-only
//! BL-066 UI-level regressions: ViewerShell persistence seams must use
//! `ViewerSession::config_for_persistence()` so temporary `--profile=classic`
//! overrides never leak to disk while regular settings still persist.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rv_core::{
    AppConfig, BookmarkEntry, Command, DeleteFileError, DeleteMode, Effect, EscAction,
    InputProfile, NavBoundaryPolicy, ThemePreference, UpdateCheckOutcome, UpdateState,
    ViewerSession,
};
use rv_ui::shell::{
    HostPlatform, MoveFileFailure, apply_update_check_persistence, persist_config_for_session,
    persist_last_seen_version,
};

#[derive(Default)]
struct RecordingConfigHost {
    persisted: Mutex<Vec<AppConfig>>,
}

impl RecordingConfigHost {
    fn configs(&self) -> Vec<AppConfig> {
        match self.persisted.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    fn last_persisted(&self) -> AppConfig {
        self.configs()
            .last()
            .cloned()
            .unwrap_or_else(|| panic!("expected a persisted configuration"))
    }
}

impl HostPlatform for RecordingConfigHost {
    fn persist_config(&self, config: &AppConfig) {
        match self.persisted.lock() {
            Ok(mut guard) => guard.push(config.clone()),
            Err(poisoned) => poisoned.into_inner().push(config.clone()),
        }
    }

    fn persist_bookmarks(&self, _bookmarks: &[BookmarkEntry]) {}

    fn delete_file(&self, _path: &Path, _mode: DeleteMode) -> Result<(), DeleteFileError> {
        Err(DeleteFileError::Io {
            kind: std::io::ErrorKind::Unsupported,
            message: "test host".to_owned(),
        })
    }

    fn copy_file(&self, _src: &Path, _dest_dir: &Path) -> std::io::Result<PathBuf> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "test host",
        ))
    }

    fn move_file(&self, _src: &Path, _dest_dir: &Path) -> Result<PathBuf, MoveFileFailure> {
        Err(MoveFileFailure::Failed("test host".to_owned()))
    }

    fn find_sibling_folder(&self, _path: &Path, _next: bool) -> Option<PathBuf> {
        None
    }

    fn open_logs_dir(&self) {}

    fn reveal_in_file_manager(&self, _path: &Path) {}

    fn open_external_target(&self, _target: &str) {}

    fn open_directory(&self, _path: &Path) {}

    fn set_always_on_top(&self, _window: &mut gpui::Window, _on_top: bool) {}

    fn toggle_maximize(&self, _window: &mut gpui::Window) {}

    fn spawn_window(&self, _path: Option<PathBuf>, _cx: &mut gpui::App) {}
}

fn disk_baseline() -> AppConfig {
    AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        theme: ThemePreference::Light,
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

fn classic_session() -> (AppConfig, ViewerSession) {
    let baseline = disk_baseline();
    let session = ViewerSession::with_config(classic_override(&baseline))
        .with_cli_profile_overrides(&baseline);
    assert!(session.has_cli_profile_overrides());
    (baseline, session)
}

fn assert_profile_fields_match_baseline(persisted: &AppConfig, baseline: &AppConfig) {
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
}

fn assert_live_session_keeps_classic_override(session: &ViewerSession) {
    let live = session.config();
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
}

fn attempted_outcome(checked_at: u64, fail_count: u32, backoff: u64) -> UpdateCheckOutcome {
    UpdateCheckOutcome {
        state: UpdateState::UpToDate,
        attempted: true,
        checked_at_unix_secs: checked_at,
        next_check_at_unix_secs: checked_at.saturating_add(3_600),
        failed: fail_count > 0,
        next_fail_count: fail_count,
        next_backoff_until_unix_secs: backoff,
    }
}

#[test]
fn handle_update_check_result_persists_timestamps_without_cli_profile_leak() {
    let (baseline, mut session) = classic_session();
    let host = RecordingConfigHost::default();

    let success = attempted_outcome(1_800_000_000, 0, 0);
    assert!(apply_update_check_persistence(
        &mut session,
        &success,
        &host
    ));
    assert_eq!(host.configs().len(), 1);
    let persisted = host.last_persisted();
    assert_eq!(persisted.last_update_check_unix_secs, 1_800_000_000);
    assert_eq!(persisted.update_fail_count, 0);
    assert_eq!(persisted.update_backoff_until_unix_secs, 0);
    assert_profile_fields_match_baseline(&persisted, &baseline);
    assert!(
        session.has_cli_profile_overrides(),
        "update bookkeeping apply_config must preserve the CLI override mask"
    );
    assert_live_session_keeps_classic_override(&session);
    assert_eq!(session.config().last_update_check_unix_secs, 1_800_000_000);

    let failure = attempted_outcome(1_800_000_100, 2, 1_800_007_200);
    assert!(apply_update_check_persistence(
        &mut session,
        &failure,
        &host
    ));
    assert_eq!(host.configs().len(), 2);
    let persisted = host.last_persisted();
    assert_eq!(persisted.last_update_check_unix_secs, 1_800_000_100);
    assert_eq!(persisted.update_fail_count, 2);
    assert_eq!(persisted.update_backoff_until_unix_secs, 1_800_007_200);
    assert_profile_fields_match_baseline(&persisted, &baseline);
    assert!(session.has_cli_profile_overrides());
    assert_live_session_keeps_classic_override(&session);

    let skipped = UpdateCheckOutcome {
        attempted: false,
        ..attempted_outcome(1_800_000_200, 9, 1_800_009_999)
    };
    assert!(!apply_update_check_persistence(
        &mut session,
        &skipped,
        &host
    ));
    assert_eq!(host.configs().len(), 2);
    assert_eq!(session.config().last_update_check_unix_secs, 1_800_000_100);
}

#[test]
fn dismiss_whats_new_persists_last_seen_version_without_cli_profile_leak() {
    let (baseline, mut session) = classic_session();
    let host = RecordingConfigHost::default();
    assert_eq!(session.config().last_seen_version, None);

    assert!(persist_last_seen_version(&mut session, "0.3.1", &host));
    assert_eq!(host.configs().len(), 1);
    let persisted = host.last_persisted();
    assert_eq!(persisted.last_seen_version.as_deref(), Some("0.3.1"));
    assert_profile_fields_match_baseline(&persisted, &baseline);
    assert!(
        session.has_cli_profile_overrides(),
        "dismiss_whats_new apply_config must preserve the CLI override mask"
    );
    assert_live_session_keeps_classic_override(&session);
    assert_eq!(session.config().last_seen_version.as_deref(), Some("0.3.1"));

    assert!(!persist_last_seen_version(&mut session, "0.3.1", &host));
    assert_eq!(host.configs().len(), 1);
    assert!(persist_last_seen_version(&mut session, "0.3.2", &host));
    assert_eq!(host.configs().len(), 2);
    let persisted = host.last_persisted();
    assert_eq!(persisted.last_seen_version.as_deref(), Some("0.3.2"));
    assert_profile_fields_match_baseline(&persisted, &baseline);
    assert!(session.has_cli_profile_overrides());
    assert_live_session_keeps_classic_override(&session);
}

#[test]
fn theme_change_persists_theme_without_cli_profile_leak() {
    let (baseline, mut session) = classic_session();
    let host = RecordingConfigHost::default();

    let effects = session.dispatch(Command::SetTheme(ThemePreference::Dark));
    assert_eq!(effects, vec![Effect::PersistConfig]);
    persist_config_for_session(&session, &host);

    assert_eq!(host.configs().len(), 1);
    let persisted = host.last_persisted();
    assert_eq!(persisted.theme, ThemePreference::Dark);
    assert_profile_fields_match_baseline(&persisted, &baseline);
    assert!(session.has_cli_profile_overrides());
    assert_live_session_keeps_classic_override(&session);
    assert_eq!(session.config().theme, ThemePreference::Dark);
}

#[test]
fn explicit_esc_action_change_persists_new_value_and_protects_other_cli_overrides() {
    let (baseline, mut session) = classic_session();
    let host = RecordingConfigHost::default();

    let effects = session.dispatch(Command::SetEscAction(EscAction::ExitApp));
    assert_eq!(effects, vec![Effect::PersistConfig]);
    persist_config_for_session(&session, &host);

    assert_eq!(host.configs().len(), 1);
    let persisted = host.last_persisted();
    assert_eq!(persisted.esc_action, EscAction::ExitApp);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
    assert_ne!(persisted.input_profile, InputProfile::ClassicZoom);
    assert_ne!(persisted.nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(
        session.has_cli_profile_overrides(),
        "explicit esc_action must clear only its own mask, keeping input_profile and nav_boundary protected"
    );
    let live = session.config();
    assert_eq!(live.esc_action, EscAction::ExitApp);
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);

    let effects = session.dispatch(Command::SetTheme(ThemePreference::Dark));
    assert_eq!(effects, vec![Effect::PersistConfig]);
    persist_config_for_session(&session, &host);
    assert_eq!(host.configs().len(), 2);
    let persisted = host.last_persisted();
    assert_eq!(persisted.theme, ThemePreference::Dark);
    assert_eq!(persisted.esc_action, EscAction::ExitApp);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
}

#[test]
fn explicit_input_profile_and_nav_boundary_changes_persist_only_their_own_mask() {
    let (baseline, mut session) = classic_session();
    let host = RecordingConfigHost::default();
    assert_eq!(
        session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom)),
        vec![Effect::PersistConfig]
    );
    persist_config_for_session(&session, &host);
    let persisted = host.last_persisted();
    assert_eq!(persisted.input_profile, InputProfile::ClassicZoom);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
    let live = session.config();
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(live.nav_boundary, NavBoundaryPolicy::Wrap);
    assert!(session.has_cli_profile_overrides());

    let (baseline, mut session) = classic_session();
    let host = RecordingConfigHost::default();
    assert_eq!(
        session.dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap)),
        vec![Effect::PersistConfig]
    );
    persist_config_for_session(&session, &host);
    let persisted = host.last_persisted();
    assert_eq!(persisted.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(persisted.input_profile, baseline.input_profile);
    assert_eq!(persisted.esc_action, baseline.esc_action);
    let live = session.config();
    assert_eq!(live.input_profile, InputProfile::ClassicZoom);
    assert_eq!(live.esc_action, EscAction::ExitFullscreenOnly);
    assert!(session.has_cli_profile_overrides());
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|err| panic!("read dir {}: {err}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|err| panic!("read entry in {}: {err}", dir.display()));
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn rv_ui_production_never_persists_live_cli_overridden_config() {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_root, &mut files);
    assert!(!files.is_empty());
    for file in &files {
        let source = std::fs::read_to_string(file)
            .unwrap_or_else(|err| panic!("read {}: {err}", file.display()));
        for forbidden in [
            "persist_config(self.session.config())",
            "persist_config(&self.session.config())",
            "persist_config(self.session.config)",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} still persists live CLI-overridden config via `{forbidden}`",
                file.display()
            );
        }
    }
    let shell = include_str!("../src/shell.rs");
    let actions = include_str!("../src/shell_actions.rs");
    let update = include_str!("../src/shell_update_runtime.rs");
    assert!(
        shell.contains("host.persist_config(&session.config_for_persistence());"),
        "shell persistence helper must persist config_for_persistence()"
    );
    assert!(shell.contains("Effect::PersistConfig =>"));
    assert!(shell.contains("persist_config_for_session("));
    assert!(actions.contains("persist_last_seen_version("));
    assert!(update.contains("apply_update_check_persistence("));
}
