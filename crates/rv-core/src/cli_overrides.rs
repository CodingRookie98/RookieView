// SPDX-License-Identifier: GPL-3.0-only
//! Session-local tracking for temporary CLI `--profile` overrides.
//!
//! `--profile=classic|default` only changes the effective configuration of the current
//! process. It must never leak into `config.json` when unrelated settings (update-check
//! metadata, theme, last-seen version, ...) are persisted. [`CliConfigOverrides`] keeps the
//! pre-override on-disk values for the three profile-controlled fields plus a mask of fields
//! still owned by the CLI override; explicit Settings commands clear the matching mask so
//! the user's choice is persisted from then on.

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

/// Tracks temporary `--profile` overrides against the disk-loaded baseline.
///
/// Attach it through [`crate::ViewerSession::with_cli_profile_overrides`] or
/// [`crate::ViewerSession::set_cli_profile_overrides`] with the configuration loaded from
/// disk *before* the CLI override was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliConfigOverrides {
    baseline_input_profile: InputProfile,
    baseline_esc_action: EscAction,
    baseline_nav_boundary: NavBoundaryPolicy,
    mask: OverrideMask,
}

impl CliConfigOverrides {
    /// Capture the pre-override on-disk values for `input_profile`, `esc_action`, and
    /// `nav_boundary`; all three fields start masked.
    pub fn from_baseline(baseline: &AppConfig) -> Self {
        Self {
            baseline_input_profile: baseline.input_profile,
            baseline_esc_action: baseline.esc_action,
            baseline_nav_boundary: baseline.nav_boundary,
            mask: OverrideMask::ALL,
        }
    }

    /// Returns `true` while at least one profile field is still shielded by the CLI override.
    pub fn has_active_overrides(&self) -> bool {
        self.mask.input_profile || self.mask.esc_action || self.mask.nav_boundary
    }

    pub(crate) fn clear_input_profile(&mut self) {
        self.mask.input_profile = false;
    }

    pub(crate) fn clear_esc_action(&mut self) {
        self.mask.esc_action = false;
    }

    pub(crate) fn clear_nav_boundary(&mut self) {
        self.mask.nav_boundary = false;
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
