// SPDX-License-Identifier: GPL-3.0-only
//! Session-local and cross-window tracking for temporary CLI `--profile` overrides.
//!
//! `--profile=classic|default` only changes the effective configuration of the current
//! process. It must never leak into `config.json` when unrelated settings (update-check
//! metadata, theme, last-seen version, ...) are persisted. [`CliConfigOverrides`] keeps the
//! pre-override on-disk values for the three profile-controlled fields plus a mask of fields
//! still owned by the CLI override; explicit Settings commands clear the matching mask so
//! the user's choice is persisted from then on.
//!
//! [`SharedCliOverrides`] shares that mask and the latest effective profile values across
//! every viewer window so "New Window" inherits explicit Settings choices made in another
//! window instead of re-applying an already released CLI override. Explicit choices are
//! published with per-field monotonic revisions so an older window saving unrelated
//! settings later can never republish its stale choice over a newer one.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::settings::{AppConfig, EscAction, InputProfile, NavBoundaryPolicy};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverrideMask {
    input_profile: bool,
    esc_action: bool,
    nav_boundary: bool,
}

impl OverrideMask {
    const ALL: Self = Self {
        input_profile: true,
        esc_action: true,
        nav_boundary: true,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProfileValues {
    input_profile: InputProfile,
    esc_action: EscAction,
    nav_boundary: NavBoundaryPolicy,
}

impl ProfileValues {
    fn from_config(config: &AppConfig) -> Self {
        Self {
            input_profile: config.input_profile,
            esc_action: config.esc_action,
            nav_boundary: config.nav_boundary,
        }
    }

    fn apply_to(self, config: &mut AppConfig) {
        config.input_profile = self.input_profile;
        config.esc_action = self.esc_action;
        config.nav_boundary = self.nav_boundary;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ChoiceRevisions {
    input_profile: u64,
    esc_action: u64,
    nav_boundary: u64,
}

#[derive(Debug)]
struct SharedCliOverridesState {
    baseline: ProfileValues,
    latest: ProfileValues,
    mask: OverrideMask,
    published_revisions: ChoiceRevisions,
    next_revision: u64,
}

/// Process-wide shared state for a temporary CLI `--profile` override.
///
/// Create one tracker at startup from the pre-override on-disk baseline and the effective
/// config, then attach every window session to it through
/// [`crate::ViewerSession::with_shared_cli_profile_overrides`].
///
/// `latest` holds the effective values new windows must inherit: the CLI override value
/// while the field is still masked, or the most recent explicit Settings choice once any
/// window released it. `mask` only ever shrinks as fields are explicitly chosen.
/// `published_revisions` records, per field, which monotonic explicit-choice revision last
/// updated `latest`, so older pending choices can never overwrite a newer one.
#[derive(Debug, Clone)]
pub struct SharedCliOverrides {
    inner: Arc<Mutex<SharedCliOverridesState>>,
}

impl SharedCliOverrides {
    /// Capture the pre-override on-disk baseline and the effective startup config.
    ///
    /// All three profile fields start masked and resolve to the effective values.
    pub fn new(baseline: &AppConfig, effective: &AppConfig) -> Self {
        Self {
            inner: Arc::new(Mutex::new(SharedCliOverridesState {
                baseline: ProfileValues::from_config(baseline),
                latest: ProfileValues::from_config(effective),
                mask: OverrideMask::ALL,
                published_revisions: ChoiceRevisions::default(),
                next_revision: 0,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, SharedCliOverridesState> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub(crate) fn session_overrides(&self) -> CliConfigOverrides {
        let state = self.lock();
        CliConfigOverrides {
            baseline_input_profile: state.baseline.input_profile,
            baseline_esc_action: state.baseline.esc_action,
            baseline_nav_boundary: state.baseline.nav_boundary,
            mask: state.mask,
            choice_revisions: ChoiceRevisions::default(),
            shared: Some(self.clone()),
        }
    }

    /// Overwrite the profile-controlled fields in `config` with the latest effective
    /// values: CLI override values for still-masked fields, explicit Settings choices
    /// for released fields.
    pub fn apply_effective_profile_values(&self, config: &mut AppConfig) {
        self.lock().latest.apply_to(config);
    }

    /// Returns `true` while any profile field is still shielded by the CLI override.
    pub fn has_active_overrides(&self) -> bool {
        let mask = self.lock().mask;
        mask.input_profile || mask.esc_action || mask.nav_boundary
    }

    /// Allocate the monotonic revision for one newly made explicit Settings choice.
    fn allocate_choice_revision(&self) -> u64 {
        let mut state = self.lock();
        state.next_revision = state.next_revision.saturating_add(1);
        state.next_revision
    }
}

/// Tracks temporary `--profile` overrides against the disk-loaded baseline.
///
/// Attach it through [`crate::ViewerSession::with_cli_profile_overrides`] or
/// [`crate::ViewerSession::set_cli_profile_overrides`] with the configuration loaded from
/// disk *before* the CLI override was applied. Use
/// [`crate::ViewerSession::with_shared_cli_profile_overrides`] when several windows must
/// share released masks and explicit choices.
#[derive(Debug, Clone)]
pub struct CliConfigOverrides {
    baseline_input_profile: InputProfile,
    baseline_esc_action: EscAction,
    baseline_nav_boundary: NavBoundaryPolicy,
    mask: OverrideMask,
    /// Pending explicit-choice revisions recorded when this window's Settings dispatched
    /// a choice. Once published into `SharedCliOverrides`, later saves from this window
    /// only read the shared latest values.
    choice_revisions: ChoiceRevisions,
    shared: Option<SharedCliOverrides>,
}

impl PartialEq for CliConfigOverrides {
    fn eq(&self, other: &Self) -> bool {
        self.baseline_input_profile == other.baseline_input_profile
            && self.baseline_esc_action == other.baseline_esc_action
            && self.baseline_nav_boundary == other.baseline_nav_boundary
            && self.mask == other.mask
            && self.choice_revisions == other.choice_revisions
    }
}

impl Eq for CliConfigOverrides {}

impl CliConfigOverrides {
    /// Capture the pre-override on-disk values for `input_profile`, `esc_action`, and
    /// `nav_boundary`; all three fields start masked.
    pub fn from_baseline(baseline: &AppConfig) -> Self {
        Self {
            baseline_input_profile: baseline.input_profile,
            baseline_esc_action: baseline.esc_action,
            baseline_nav_boundary: baseline.nav_boundary,
            mask: OverrideMask::ALL,
            choice_revisions: ChoiceRevisions::default(),
            shared: None,
        }
    }

    /// Returns `true` while at least one profile field is still shielded by the CLI override.
    pub fn has_active_overrides(&self) -> bool {
        match &self.shared {
            Some(shared) => shared.has_active_overrides(),
            None => self.mask.input_profile || self.mask.esc_action || self.mask.nav_boundary,
        }
    }

    pub(crate) fn clear_input_profile(&mut self) {
        self.mask.input_profile = false;
        if let Some(shared) = &self.shared {
            self.choice_revisions.input_profile = shared.allocate_choice_revision();
        }
    }

    pub(crate) fn clear_esc_action(&mut self) {
        self.mask.esc_action = false;
        if let Some(shared) = &self.shared {
            self.choice_revisions.esc_action = shared.allocate_choice_revision();
        }
    }

    pub(crate) fn clear_nav_boundary(&mut self) {
        self.mask.nav_boundary = false;
        if let Some(shared) = &self.shared {
            self.choice_revisions.nav_boundary = shared.allocate_choice_revision();
        }
    }

    /// Restore still-masked fields to their on-disk baseline values.
    pub(crate) fn restore_masked_baseline(&self, config: &mut AppConfig) {
        if self.mask.input_profile {
            config.input_profile = self.baseline_input_profile;
        }
        if self.mask.esc_action {
            config.esc_action = self.baseline_esc_action;
        }
        if self.mask.nav_boundary {
            config.nav_boundary = self.baseline_nav_boundary;
        }
    }

    /// Keep still-masked fields at the session's effective (CLI-overridden) values.
    pub(crate) fn keep_active_live_values(&self, candidate: &mut AppConfig, live: &AppConfig) {
        if self.mask.input_profile {
            candidate.input_profile = live.input_profile;
        }
        if self.mask.esc_action {
            candidate.esc_action = live.esc_action;
        }
        if self.mask.nav_boundary {
            candidate.nav_boundary = live.nav_boundary;
        }
    }

    /// Publish this window's explicit choices into the shared tracker (when attached) and
    /// resolve the profile fields of the disk-safe `persisted` projection.
    pub(crate) fn resolve_persisted_profile_values(&self, persisted: &mut AppConfig) {
        let Some(shared) = &self.shared else {
            self.restore_masked_baseline(persisted);
            return;
        };
        let mut state = shared.lock();
        // Publish a pending explicit choice exactly once, and only while no newer
        // explicit choice for that field has been published by another window. After a
        // field is published or superseded, unrelated saves from this window only read
        // shared.latest and can never write an older explicit value back.
        if self.choice_revisions.input_profile > state.published_revisions.input_profile {
            state.published_revisions.input_profile = self.choice_revisions.input_profile;
            state.latest.input_profile = persisted.input_profile;
            state.mask.input_profile = false;
        }
        if self.choice_revisions.esc_action > state.published_revisions.esc_action {
            state.published_revisions.esc_action = self.choice_revisions.esc_action;
            state.latest.esc_action = persisted.esc_action;
            state.mask.esc_action = false;
        }
        if self.choice_revisions.nav_boundary > state.published_revisions.nav_boundary {
            state.published_revisions.nav_boundary = self.choice_revisions.nav_boundary;
            state.latest.nav_boundary = persisted.nav_boundary;
            state.mask.nav_boundary = false;
        }
        if state.mask.input_profile {
            persisted.input_profile = state.baseline.input_profile;
        } else {
            persisted.input_profile = state.latest.input_profile;
        }
        if state.mask.esc_action {
            persisted.esc_action = state.baseline.esc_action;
        } else {
            persisted.esc_action = state.latest.esc_action;
        }
        if state.mask.nav_boundary {
            persisted.nav_boundary = state.baseline.nav_boundary;
        } else {
            persisted.nav_boundary = state.latest.nav_boundary;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Effect, ThemePreference, ViewerSession};

    fn baseline() -> AppConfig {
        AppConfig {
            input_profile: InputProfile::BandiViewDefault,
            esc_action: EscAction::ExitFullscreenThenApp,
            nav_boundary: NavBoundaryPolicy::StopWithHint,
            ..AppConfig::default()
        }
    }

    fn live_override() -> AppConfig {
        AppConfig {
            input_profile: InputProfile::ClassicZoom,
            esc_action: EscAction::ExitFullscreenOnly,
            nav_boundary: NavBoundaryPolicy::Wrap,
            ..baseline()
        }
    }

    fn shared_classic() -> (AppConfig, SharedCliOverrides) {
        let baseline = baseline();
        let shared = SharedCliOverrides::new(&baseline, &live_override());
        (baseline, shared)
    }

    #[test]
    fn from_baseline_masks_all_three_fields_and_restores_baseline() {
        let overrides = CliConfigOverrides::from_baseline(&baseline());
        assert!(overrides.has_active_overrides());

        let mut persisted = live_override();
        overrides.restore_masked_baseline(&mut persisted);
        assert_eq!(persisted, baseline());
    }

    #[test]
    fn each_clear_releases_only_its_own_field() {
        let mut only_input = CliConfigOverrides::from_baseline(&baseline());
        only_input.clear_input_profile();
        let mut persisted = live_override();
        only_input.restore_masked_baseline(&mut persisted);
        assert_eq!(persisted.input_profile, InputProfile::ClassicZoom);
        assert_eq!(persisted.esc_action, EscAction::ExitFullscreenThenApp);
        assert_eq!(persisted.nav_boundary, NavBoundaryPolicy::StopWithHint);
        assert!(only_input.has_active_overrides());

        only_input.clear_esc_action();
        only_input.clear_nav_boundary();
        assert!(!only_input.has_active_overrides());
        let mut persisted = live_override();
        only_input.restore_masked_baseline(&mut persisted);
        assert_eq!(persisted, live_override());
    }

    #[test]
    fn keep_active_live_values_only_copies_still_masked_fields() {
        let mut overrides = CliConfigOverrides::from_baseline(&baseline());
        overrides.clear_esc_action();
        let live = live_override();
        let mut candidate = AppConfig {
            input_profile: InputProfile::BandiViewDefault,
            esc_action: EscAction::ExitApp,
            nav_boundary: NavBoundaryPolicy::StopWithHint,
            ..live.clone()
        };
        overrides.keep_active_live_values(&mut candidate, &live);
        assert_eq!(candidate.input_profile, InputProfile::ClassicZoom);
        assert_eq!(candidate.esc_action, EscAction::ExitApp);
        assert_eq!(candidate.nav_boundary, NavBoundaryPolicy::Wrap);
    }

    #[test]
    fn shared_overrides_inherit_explicit_choice_and_keep_remaining_masks() {
        let (baseline, shared) = shared_classic();
        let mut first =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        assert!(first.has_cli_profile_overrides());
        assert_eq!(
            first.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault)),
            vec![Effect::PersistConfig]
        );
        let persisted = first.config_for_persistence();
        assert_eq!(persisted.input_profile, InputProfile::BandiViewDefault);
        assert_eq!(persisted.esc_action, baseline.esc_action);
        assert_eq!(persisted.nav_boundary, baseline.nav_boundary);

        let mut next_effective = persisted;
        shared.apply_effective_profile_values(&mut next_effective);
        assert_eq!(next_effective.input_profile, InputProfile::BandiViewDefault);
        assert_eq!(next_effective.esc_action, EscAction::ExitFullscreenOnly);
        assert_eq!(next_effective.nav_boundary, NavBoundaryPolicy::Wrap);

        let mut second = ViewerSession::with_config(next_effective.clone())
            .with_shared_cli_profile_overrides(&shared);
        assert!(second.has_cli_profile_overrides());
        assert_eq!(second.config(), &next_effective);
        assert_eq!(second.config_for_persistence(), baseline);
        second.dispatch(Command::SetTheme(ThemePreference::Dark));
        let persisted_second = second.config_for_persistence();
        assert_eq!(persisted_second.theme, ThemePreference::Dark);
        assert_eq!(
            persisted_second.input_profile,
            InputProfile::BandiViewDefault
        );
        assert_eq!(persisted_second.esc_action, baseline.esc_action);
        assert_eq!(persisted_second.nav_boundary, baseline.nav_boundary);
    }

    #[test]
    fn shared_overrides_release_choices_equal_to_cli_override_or_baseline() {
        let (_, shared) = shared_classic();
        let mut first =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        first.dispatch(Command::SetEscAction(EscAction::ExitFullscreenOnly));
        let persisted = first.config_for_persistence();
        assert_eq!(persisted.esc_action, EscAction::ExitFullscreenOnly);
        let mut effective = persisted;
        shared.apply_effective_profile_values(&mut effective);
        assert_eq!(effective.esc_action, EscAction::ExitFullscreenOnly);
        let second =
            ViewerSession::with_config(effective).with_shared_cli_profile_overrides(&shared);
        assert_eq!(
            second.config_for_persistence().esc_action,
            EscAction::ExitFullscreenOnly
        );

        let (baseline, shared) = shared_classic();
        let mut first =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        first.dispatch(Command::SetInputProfile(baseline.input_profile));
        let persisted = first.config_for_persistence();
        assert_eq!(persisted.input_profile, baseline.input_profile);
        let mut effective = persisted;
        shared.apply_effective_profile_values(&mut effective);
        assert_eq!(effective.input_profile, InputProfile::BandiViewDefault);
        assert_eq!(effective.esc_action, EscAction::ExitFullscreenOnly);
        assert_eq!(effective.nav_boundary, NavBoundaryPolicy::Wrap);
        let second =
            ViewerSession::with_config(effective).with_shared_cli_profile_overrides(&shared);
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
    fn shared_overrides_stale_window_keeps_released_field_and_masks() {
        let (baseline, shared) = shared_classic();
        let mut first =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        let stale =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        first.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
        assert_eq!(
            first.config_for_persistence().input_profile,
            InputProfile::BandiViewDefault
        );
        let persisted_stale = stale.config_for_persistence();
        assert_eq!(
            persisted_stale.input_profile,
            InputProfile::BandiViewDefault
        );
        assert_eq!(persisted_stale.esc_action, baseline.esc_action);
        assert_eq!(persisted_stale.nav_boundary, baseline.nav_boundary);
        assert_eq!(stale.config().input_profile, InputProfile::ClassicZoom);
    }

    #[test]
    fn shared_overrides_inherited_value_does_not_override_newer_explicit_choice() {
        let (baseline, shared) = shared_classic();
        let mut first =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        first.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
        let persisted = first.config_for_persistence();
        let mut effective = persisted;
        shared.apply_effective_profile_values(&mut effective);
        let mut second =
            ViewerSession::with_config(effective).with_shared_cli_profile_overrides(&shared);

        first.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
        assert_eq!(
            first.config_for_persistence().input_profile,
            InputProfile::ClassicZoom
        );

        second.dispatch(Command::SetTheme(ThemePreference::Dark));
        let persisted_second = second.config_for_persistence();
        assert_eq!(persisted_second.input_profile, InputProfile::ClassicZoom);
        assert_eq!(persisted_second.theme, ThemePreference::Dark);
        assert_eq!(persisted_second.esc_action, baseline.esc_action);
        assert_eq!(persisted_second.nav_boundary, baseline.nav_boundary);

        second.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
        assert_eq!(
            second.config_for_persistence().input_profile,
            InputProfile::BandiViewDefault
        );
    }

    #[test]
    fn older_window_republish_keeps_newer_choice_and_new_explicit_choice_wins() {
        let (baseline, shared) = shared_classic();
        let mut older =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);
        let mut newer =
            ViewerSession::with_config(live_override()).with_shared_cli_profile_overrides(&shared);

        older.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
        assert_eq!(
            older.config_for_persistence().input_profile,
            InputProfile::BandiViewDefault
        );
        newer.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
        assert_eq!(
            newer.config_for_persistence().input_profile,
            InputProfile::ClassicZoom
        );

        // Re-saving unrelated settings from the older window must not republish its old choice.
        older.dispatch(Command::SetTheme(ThemePreference::Dark));
        let persisted_older = older.config_for_persistence();
        assert_eq!(persisted_older.input_profile, InputProfile::ClassicZoom);
        assert_eq!(persisted_older.theme, ThemePreference::Dark);
        assert_eq!(persisted_older.esc_action, baseline.esc_action);
        assert_eq!(persisted_older.nav_boundary, baseline.nav_boundary);
        let mut effective = persisted_older;
        shared.apply_effective_profile_values(&mut effective);
        assert_eq!(effective.input_profile, InputProfile::ClassicZoom);
        let inherited =
            ViewerSession::with_config(effective).with_shared_cli_profile_overrides(&shared);
        assert_eq!(
            inherited.config_for_persistence().input_profile,
            InputProfile::ClassicZoom
        );

        // A fresh explicit choice made later in the older window still becomes the latest.
        older.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
        assert_eq!(
            older.config_for_persistence().input_profile,
            InputProfile::BandiViewDefault
        );
        assert_eq!(
            newer.config_for_persistence().input_profile,
            InputProfile::BandiViewDefault
        );
    }
}
