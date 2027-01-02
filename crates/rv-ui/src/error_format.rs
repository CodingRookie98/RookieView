// SPDX-License-Identifier: GPL-3.0-only
//! Localized formatting for structured [`rv_core::ImageErrorKind`] errors and diagnostics toasts.

use fluent_bundle::FluentValue;
use rv_core::{ImageError, ImageErrorKind};

use crate::i18n::Translator;

/// Format a domain [`ImageError`] into a localized user-facing message via [`ImageErrorKind`].
pub fn format_image_error(err: &ImageError, tr: &Translator) -> String {
    let reason = format_image_error_kind(err.kind(), tr);
    tr.t_args(
        "error-decode-image",
        &[("error", FluentValue::from(reason))],
    )
}

/// Format one [`rv_core::ArchiveErrorKind`] using the shared localized error catalog.
pub fn format_archive_error_kind(kind: rv_core::ArchiveErrorKind, tr: &Translator) -> String {
    let image_kind = ImageError::Archive(kind, String::new()).kind();
    format_image_error_kind(image_kind, tr)
}

/// Format one [`ImageErrorKind`] into a localized natural-language reason.
pub fn format_image_error_kind(kind: ImageErrorKind, tr: &Translator) -> String {
    let key = match kind {
        ImageErrorKind::IoNotFound => "error-kind-io-not-found",
        ImageErrorKind::IoPermissionDenied => "error-kind-io-permission-denied",
        ImageErrorKind::IoOther => "error-kind-io-other",
        ImageErrorKind::UnsupportedFormat => "error-kind-unsupported-format",
        ImageErrorKind::HeifWicProbeInstalled => "error-kind-heif-wic-installed",
        ImageErrorKind::HeifWicExtensionMissing => "error-kind-heif-wic-missing",
        ImageErrorKind::HeifUnsupportedPlatform => "error-kind-heif-unsupported-platform",
        ImageErrorKind::RawPluginMissing => "error-kind-raw-plugin-missing",
        ImageErrorKind::RawHostTimeout => "error-kind-raw-host-timeout",
        ImageErrorKind::RawHostCrashed => "error-kind-raw-host-crashed",
        ImageErrorKind::TooLargeFile => "error-kind-too-large-file",
        ImageErrorKind::TooLargeDimensions => "error-kind-too-large-dimensions",
        ImageErrorKind::TooLargePixels => "error-kind-too-large-pixels",
        ImageErrorKind::TooLargeMemory => "error-kind-too-large-memory",
        ImageErrorKind::DecodeEmpty => "error-kind-decode-empty",
        ImageErrorKind::DecodeFormatMismatch => "error-kind-decode-format-mismatch",
        ImageErrorKind::DecodeCorrupt => "error-kind-decode-corrupt",
        ImageErrorKind::DecodeUnsupportedVariant => "error-kind-decode-unsupported-variant",
        ImageErrorKind::Cancelled => "error-kind-cancelled",
        ImageErrorKind::ArchivePasswordRequired => "error-kind-archive-password-required",
        ImageErrorKind::ArchiveWrongPassword => "error-kind-archive-wrong-password",
        ImageErrorKind::ArchiveEncryptedHeader => "error-kind-archive-encrypted-header",
        ImageErrorKind::ArchiveNestingLimitExceeded => "error-kind-archive-nesting-limit",
        ImageErrorKind::ArchiveBombOrQuotaExceeded => "error-kind-archive-bomb-or-quota",
        ImageErrorKind::ArchiveUnsafeEntryPath => "error-kind-archive-unsafe-entry-path",
        ImageErrorKind::ArchiveExternalToolMissing => "error-kind-archive-external-tool-missing",
        ImageErrorKind::ArchiveExternalToolTooOld => "error-kind-archive-external-tool-too-old",
        ImageErrorKind::ArchiveUnsupportedCompression => {
            "error-kind-archive-unsupported-compression"
        }
        ImageErrorKind::ArchiveMultiVolumeUnsupported => "error-kind-archive-multi-volume",
        ImageErrorKind::ArchiveCorrupt => "error-kind-archive-corrupt",
    };
    tr.t(key)
}

/// Format the localized toast shown after exporting a diagnostics archive.
pub fn format_diagnostics_export_toast(
    tr: &Translator,
    file_name: &str,
    debug_log: bool,
) -> String {
    let key = if debug_log {
        "diagnostics-export-success-debug-toast"
    } else {
        "diagnostics-export-success-toast"
    };
    tr.t_args(key, &[("file", FluentValue::from(file_name))])
}

/// Format the localized toast shown when exporting a diagnostics archive fails.
pub fn format_diagnostics_export_error_toast(tr: &Translator, error: &str) -> String {
    tr.t_args(
        "diagnostics-export-failed-toast",
        &[("error", FluentValue::from(error))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_30_image_error_kinds_return_distinct_localized_copy() {
        let kinds = [
            ImageErrorKind::IoNotFound,
            ImageErrorKind::IoPermissionDenied,
            ImageErrorKind::IoOther,
            ImageErrorKind::UnsupportedFormat,
            ImageErrorKind::HeifWicProbeInstalled,
            ImageErrorKind::HeifWicExtensionMissing,
            ImageErrorKind::HeifUnsupportedPlatform,
            ImageErrorKind::RawPluginMissing,
            ImageErrorKind::RawHostTimeout,
            ImageErrorKind::RawHostCrashed,
            ImageErrorKind::TooLargeFile,
            ImageErrorKind::TooLargeDimensions,
            ImageErrorKind::TooLargePixels,
            ImageErrorKind::TooLargeMemory,
            ImageErrorKind::DecodeEmpty,
            ImageErrorKind::DecodeFormatMismatch,
            ImageErrorKind::DecodeCorrupt,
            ImageErrorKind::DecodeUnsupportedVariant,
            ImageErrorKind::Cancelled,
            ImageErrorKind::ArchivePasswordRequired,
            ImageErrorKind::ArchiveWrongPassword,
            ImageErrorKind::ArchiveEncryptedHeader,
            ImageErrorKind::ArchiveNestingLimitExceeded,
            ImageErrorKind::ArchiveBombOrQuotaExceeded,
            ImageErrorKind::ArchiveUnsafeEntryPath,
            ImageErrorKind::ArchiveExternalToolMissing,
            ImageErrorKind::ArchiveExternalToolTooOld,
            ImageErrorKind::ArchiveUnsupportedCompression,
            ImageErrorKind::ArchiveMultiVolumeUnsupported,
            ImageErrorKind::ArchiveCorrupt,
        ];
        assert_eq!(kinds.len(), 30);
        for locale in ["en", "zh-CN"] {
            let tr = Translator::new(locale);
            let mut seen = std::collections::BTreeSet::new();
            for kind in kinds {
                let text = format_image_error_kind(kind, &tr);
                assert!(!text.is_empty());
                assert!(!text.starts_with("error-kind-"));
                assert!(
                    seen.insert(text.clone()),
                    "duplicate localized copy `{text}` for {kind:?} in {locale}"
                );
            }
        }
    }
}
