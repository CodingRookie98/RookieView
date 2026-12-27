// SPDX-License-Identifier: GPL-3.0-only
//! Atomic JSON persistence for user configuration and bookmarks.

pub mod store;
pub mod window_config;

pub use store::{ConfigLoadInfo, ConfigStore, record_last_seen_version};
pub use window_config::{SharedWindowConfig, WindowConfigSnapshot};
