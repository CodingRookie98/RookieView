// SPDX-License-Identifier: GPL-3.0-only
//! Non-blocking HTTPS update manifest checker and SHA-256 verification.

pub mod client;

pub use client::{
    DEFAULT_MAX_MANIFEST_BYTES, DEFAULT_REQUEST_TIMEOUT, ManifestTransport, UpdateChecker,
    UreqTransport, verify_sha256,
};
