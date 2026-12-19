// SPDX-License-Identifier: GPL-3.0-only
//! Signed update manifest checking, verified downloads, safe portable extraction, and apply planning.

pub mod apply;
pub mod client;
pub mod downloader;
pub mod extract;
pub mod signing;

pub use apply::{
    ASSET_KEY_LINUX_TARBALL, ASSET_KEY_WINDOWS_INSTALLER, ASSET_KEY_WINDOWS_PORTABLE, InstallKind,
    PORTABLE_STAGED_DIR, PORTABLE_UPDATE_DIR, UPDATER_HELPER_EXE, UpdateApplyPlan,
    build_installer_args, build_portable_helper_args, classify_installed_location,
    cleanup_after_update, cleanup_partial_downloads, detect_install_kind,
    detect_install_kind_for_target, directory_is_writable, plan_update_apply, portable_staged_dir,
    resolve_updates_root, select_update_asset, staged_asset_path, updates_root_for,
};
pub use client::{
    DEFAULT_MAX_MANIFEST_BYTES, DEFAULT_MAX_SIGNATURE_BYTES, DEFAULT_REQUEST_TIMEOUT,
    GITHUB_UPDATE_HOSTS, MAX_MANIFEST_REDIRECTS, ManifestTransport, UpdateChecker, UreqTransport,
    is_allowed_update_host, manifest_extra_hosts, validate_update_url, verify_sha256,
};
pub use downloader::{
    AssetHttpResponse, DEFAULT_DOWNLOAD_TIMEOUT, DownloadError, DownloadOptions, DownloadTransport,
    MAX_DOWNLOAD_REDIRECTS, MAX_UPDATE_ASSET_BYTES, UreqDownloadTransport, download_and_verify,
    validate_download_url,
};
pub use extract::{
    ExtractError, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_BYTES, PORTABLE_FLAG_FILE,
    PORTABLE_UPDATE_WHITELIST, extract_portable_update_zip, is_whitelisted_portable_name,
};
pub use signing::{
    ED25519_SIGNATURE_BYTES, decode_public_key_b64, production_public_key, verify_ed25519_message,
};
