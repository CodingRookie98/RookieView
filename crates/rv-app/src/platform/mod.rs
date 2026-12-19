// SPDX-License-Identifier: Apache-2.0
//! Platform-specific path resolution and OS integration boundaries.

pub mod console;
pub mod paths;

pub use paths::resolve_app_paths;
