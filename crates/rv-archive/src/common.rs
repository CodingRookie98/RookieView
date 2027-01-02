// SPDX-License-Identifier: GPL-3.0-only
//! Common archive backend helpers: redaction, bounded metadata reads, and error mapping.

use std::sync::atomic::{AtomicBool, Ordering};

use rv_core::ImageError;
use rv_core::document_ref::ArchiveErrorKind;

pub(crate) fn archive_err(kind: ArchiveErrorKind, detail: impl Into<String>) -> ImageError {
    ImageError::Archive(kind, detail.into())
}

pub(crate) fn cancelled_error() -> ImageError {
    ImageError::Cancelled
}

pub(crate) fn check_cancel(cancel: &AtomicBool) -> Result<(), ImageError> {
    if cancel.load(Ordering::Acquire) {
        Err(cancelled_error())
    } else {
        Ok(())
    }
}

/// Convert a civil Gregorian date (UTC) to Unix seconds without external date crates.
pub(crate) fn civil_from_ymd(year: i64, month: i64, day: i64) -> i64 {
    let adjusted_year = year - if month <= 2 { 1 } else { 0 };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let yoe = adjusted_year - era * 400;
    let month_prime = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * month_prime + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_epoch = era * 146097 + doe - 719468;
    days_since_epoch * 86_400
}

pub(crate) fn layer_message(layer: usize, detail: &str) -> String {
    format!("layer {}: {detail}", layer.saturating_add(1))
}

pub(crate) fn redact_secret_text(text: &str, password: &[u8]) -> String {
    if password.is_empty() {
        return text.to_owned();
    }
    let Ok(secret) = std::str::from_utf8(password) else {
        return text.to_owned();
    };
    if secret.is_empty() {
        text.to_owned()
    } else {
        text.replace(secret, "[REDACTED]")
    }
}
