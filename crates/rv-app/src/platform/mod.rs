// SPDX-License-Identifier: GPL-3.0-only
//! Platform-specific path resolution and OS integration boundaries.

pub mod console;
pub mod delete;
pub mod paths;
pub mod wic_heif;

pub use paths::resolve_app_paths;
