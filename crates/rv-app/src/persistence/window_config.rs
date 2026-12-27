// SPDX-License-Identifier: GPL-3.0-only
//! Cross-window effective configuration shared by all viewer windows.

use std::io;
use std::sync::Mutex;

use rv_core::AppConfig;
use rv_core::cli_overrides::SharedCliOverrides;

use super::ConfigStore;

/// Effective configuration and remaining CLI override state that seed a new window.
#[derive(Debug, Clone)]
pub struct WindowConfigSnapshot {
    /// Latest effective configuration, including temporary CLI profile values for fields
    /// that are still masked.
    pub config: AppConfig,
    /// Process-wide CLI `--profile` tracker when a profile override is active.
    pub cli_profile_overrides: Option<SharedCliOverrides>,
}

/// Cross-window source of truth for the configuration inherited by "New Window".
///
/// Every window persists its disk-safe projection through [`Self::persist_config`]. The
/// shared [`SharedCliOverrides`] tracker keeps still-masked profile fields at their
/// temporary CLI values in [`Self::snapshot`], while explicit Settings choices made in
/// any window become the latest effective and persisted values for later windows.
#[derive(Debug)]
pub struct SharedWindowConfig {
    effective: Mutex<AppConfig>,
    cli_profile_overrides: Option<SharedCliOverrides>,
}

impl SharedWindowConfig {
    /// Create the shared window configuration from the startup effective config and,
    /// when `--profile=classic|default` is active, the process-wide override tracker.
    pub fn new(effective: AppConfig, cli_profile_overrides: Option<SharedCliOverrides>) -> Self {
        Self {
            effective: Mutex::new(effective),
            cli_profile_overrides,
        }
    }

    /// Effective configuration and remaining CLI override state for a new window.
    pub fn snapshot(&self) -> WindowConfigSnapshot {
        let config = match self.effective.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        WindowConfigSnapshot {
            config,
            cli_profile_overrides: self.cli_profile_overrides.clone(),
        }
    }

    /// Merge a disk-safe persisted snapshot from any window into the effective
    /// configuration inherited by windows opened afterwards.
    pub fn record_persisted(&self, persisted: &AppConfig) {
        let mut effective = persisted.clone();
        if let Some(overrides) = &self.cli_profile_overrides {
            overrides.apply_effective_profile_values(&mut effective);
        }
        let mut guard = match self.effective.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = effective;
    }

    /// Persist `persisted` through `store`, mirror it into `live_config`, and update the
    /// effective configuration inherited by later windows.
    pub fn persist_config(
        &self,
        store: &ConfigStore,
        persisted: &AppConfig,
        live_config: &Mutex<AppConfig>,
    ) -> io::Result<()> {
        self.record_persisted(persisted);
        store.save_config_and_sync_live(persisted, live_config)
    }
}
