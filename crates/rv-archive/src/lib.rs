// SPDX-License-Identifier: GPL-3.0-only
//! `rv-archive` — pure-Rust archive container parsing and safety primitives.
//!
//! This crate is the Wave 2A dependency-gate foundation for `v0.6.0` archive viewing
//! (ADR-0014 D-01/D-02/D-06). It owns the pure-Rust parsing layer for ZIP/CBZ, 7Z/CB7,
//! TAR, and `.tar.gz` containers, with zero UI, GPU, or async-runtime dependencies.
//!
//! The Wave 2B/2C container decoders build on the [`safety`] primitives; Wave 2A lands the
//! safety boundary plus the dependency/audit gate evidence.

pub mod builtin;
mod common;
pub mod composite;
pub mod external_rar;
pub mod rar_discovery;
mod rar_list_parse;
pub mod safety;
pub mod sevenz_backend;
pub mod solid_cache;
pub mod tar_backend;
/// Wave 2A compatibility facade pinning the D-02 container crates so production builds link
/// and exercise them even before the Wave 2B/2C container decoders land.
pub mod wave2a_dependency_facade;
pub mod zip_backend;

pub use builtin::BuiltinArchiveBackend;

pub use safety::{
    ArchiveLimitsExt, BoundedByteReader, BoundedReadErrorKind, SanitizedArchivePath, SessionQuota,
    classify_bounded_error, drain_bounded, read_bounded, sanitize_archive_entry_path,
    sanitize_archive_entry_path_detailed,
};

/// Pure-Rust archive dependency stack pinned by ADR-0014 D-02.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveDependencyGate {
    /// Locked `zip` version; `rv-app` and `rv-archive` share this exact crate instance.
    pub zip_version: &'static str,
    /// Locked `sevenz-rust2` version (`> 0.27.0`; default features disabled).
    pub sevenz_version: &'static str,
    /// Locked `tar` version (`>= 0.4.45`; `xattr` disabled).
    pub tar_version: &'static str,
    /// `flate2` configured with `rust_backend` (miniz_oxide), never a C zlib backend.
    pub flate2_rust_backend: bool,
}

impl ArchiveDependencyGate {
    /// The gate this crate is compiled against.
    pub const fn compile_time() -> Self {
        Self {
            zip_version: "9.10.0",
            sevenz_version: "0.30.0",
            tar_version: "0.4.47",
            flate2_rust_backend: true,
        }
    }
}

/// Version of the `rv-archive` safety contract (bump on any breaking safety API change).
pub const SAFETY_CONTRACT_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_gate_pins_the_d_02_versions() {
        let gate = ArchiveDependencyGate::compile_time();
        assert_eq!(gate.zip_version, "9.10.0");
        assert_eq!(gate.sevenz_version, "0.30.0");
        assert_eq!(gate.tar_version, "0.4.47");
        assert!(gate.flate2_rust_backend);
        assert_eq!(SAFETY_CONTRACT_VERSION, 1);
    }
}
