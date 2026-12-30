// SPDX-License-Identifier: GPL-3.0-only
//! Archive entry safety primitives: path sanitization and bounded, quota-tracked reads.
//!
//! Every archive decoder in this crate must route member names through
//! [`sanitize_archive_entry_path`] and every decompressed byte stream through
//! [`read_bounded`] so that Zip Slip, NTFS alternate data streams, Windows device names,
//! forged zero compressed sizes, zip bombs, and quota exhaustion are rejected before any
//! bytes reach a consumer.
//!
//! This module performs no filesystem I/O: an archive member is never materialized to a host
//! path. The sanitizer returns a logical `(parent, leaf)` pair whose segments have all been
//! validated. A future consumer that writes to disk must still re-validate every segment
//! under a caller-owned sandbox root.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rv_core::ImageError;
use rv_core::document_ref::{ArchiveErrorKind, ArchiveLimits};

/// Classification failures beyond plain over-limit reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundedReadErrorKind {
    /// The member or session budget was exceeded, or the compression ratio tripped.
    BombOrQuotaExceeded,
    /// The underlying stream failed.
    Io,
}

/// Error returned by [`read_bounded`] while the public API is still [`ImageError`].
fn unsafe_path(detail: impl Into<String>) -> ImageError {
    ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, detail.into())
}

fn bomb(detail: impl Into<String>) -> ImageError {
    ImageError::Archive(ArchiveErrorKind::BombOrQuotaExceeded, detail.into())
}

/// Convenience accessors for [`ArchiveLimits`] used by the safety primitives.
///
/// Kept as an extension trait so `rv-core` stays `std`-only and does not grow archive logic.
pub trait ArchiveLimitsExt {
    /// Session-wide decompressed byte budget.
    fn session_byte_budget(&self) -> u64;
    /// Per-member decompressed byte budget.
    fn member_byte_budget(&self) -> u64;
    /// Maximum uncompressed/compressed ratio before a bomb is declared.
    fn compression_ratio_cap(&self) -> u64;
}

impl ArchiveLimitsExt for ArchiveLimits {
    fn session_byte_budget(&self) -> u64 {
        self.max_total_session_bytes
    }

    fn member_byte_budget(&self) -> u64 {
        self.max_member_bytes
    }

    fn compression_ratio_cap(&self) -> u64 {
        self.max_compression_ratio
    }
}

/// Per-session decompression byte budget shared by every member read in one archive session.
///
/// Reservations are made atomically and rolled back when a read fails, is cancelled, or
/// overflows its member budget. A successful read keeps its reserved bytes charged to the
/// session until the session ends.
#[derive(Debug, Default)]
pub struct SessionQuota {
    used_bytes: AtomicU64,
}

impl SessionQuota {
    /// Create a fresh session quota with zero bytes used.
    pub const fn new() -> Self {
        Self {
            used_bytes: AtomicU64::new(0),
        }
    }

    /// Bytes currently charged by successful reads in this session.
    pub fn used_bytes(&self) -> u64 {
        self.used_bytes.load(Ordering::Acquire)
    }

    /// Remaining budget under `limit`.
    pub fn remaining(&self, limit: u64) -> u64 {
        limit.saturating_sub(self.used_bytes())
    }

    /// Reserve `bytes` against `limit`, returning an error when the budget would be exceeded.
    fn try_reserve(&self, bytes: u64, limit: u64) -> Result<(), ImageError> {
        let mut current = self.used_bytes.load(Ordering::Acquire);
        loop {
            let Some(next) = current.checked_add(bytes) else {
                return Err(bomb(
                    "archive quota overflow: session byte count exceeds addressable limit",
                ));
            };
            if next > limit {
                return Err(bomb(format!(
                    "archive quota exceeded: requested {bytes} bytes with {current} already used against a {limit}-byte session budget"
                )));
            }
            match self.used_bytes.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(()),
                Err(observed) => current = observed,
            }
        }
    }

    fn release(&self, bytes: u64) {
        self.used_bytes.fetch_sub(bytes, Ordering::AcqRel);
    }
}

/// RAII reservation that returns its bytes to the session quota unless committed.
struct QuotaReservation<'a> {
    quota: &'a SessionQuota,
    bytes: u64,
    committed: bool,
}

impl<'a> QuotaReservation<'a> {
    fn reserve(quota: &'a SessionQuota, bytes: u64, limit: u64) -> Result<Self, ImageError> {
        quota.try_reserve(bytes, limit)?;
        Ok(Self {
            quota,
            bytes,
            committed: false,
        })
    }

    /// Keep the reservation charged after a successful read.
    fn commit(&mut self) {
        self.committed = true;
    }

    /// Replace the reservation with a smaller one, returning the excess to the session.
    fn shrink_to(&mut self, actual: u64) {
        if actual < self.bytes {
            let excess = self.bytes - actual;
            self.quota.release(excess);
            self.bytes = actual;
        }
    }
}

impl Drop for QuotaReservation<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.quota.release(self.bytes);
        }
    }
}

/// Bounded, quota-tracked reader over one member's decompressed payload.
///
/// The reader stops at `max_member_bytes + 1` so an overrun is detectible without buffering
/// an unbounded amount. A zero `compressed_size_hint` is untrusted header data: any member
/// that produces output with a zero hint is rejected as a bomb rather than treated as a
/// division-by-zero or a ratio-check bypass.
pub struct BoundedByteReader<R> {
    inner: R,
    limits: ArchiveLimits,
    compressed_size_hint: u64,
    max_bytes: u64,
    produced: u64,
    finished: bool,
}

impl<R: Read> BoundedByteReader<R> {
    /// Wrap `reader` as a single-member bounded reader.
    ///
    /// The effective byte cap is `member_cap.min(limits.max_member_bytes)`.
    pub fn new(reader: R, compressed_size_hint: u64, limits: ArchiveLimits) -> Self {
        Self::with_member_cap(
            reader,
            compressed_size_hint,
            limits,
            limits.max_member_bytes,
        )
    }

    /// Like [`Self::new`], with an explicit per-member cap (from `read_bounded`).
    pub fn with_member_cap(
        reader: R,
        compressed_size_hint: u64,
        limits: ArchiveLimits,
        member_cap: u64,
    ) -> Self {
        Self {
            inner: reader,
            limits,
            compressed_size_hint,
            max_bytes: member_cap.min(limits.max_member_bytes),
            produced: 0,
            finished: false,
        }
    }

    /// Number of decompressed bytes produced so far.
    pub fn produced(&self) -> u64 {
        self.produced
    }

    /// Whether the inner reader has signalled end-of-stream.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Read one more chunk, enforcing limits and the ratio cap.
    ///
    /// Returns `Ok(0)` at end-of-stream. Use [`Self::read_to_end`] for the common case.
    pub fn read_chunk(&mut self, buf: &mut [u8]) -> Result<usize, ImageError> {
        if self.finished {
            return Ok(0);
        }
        if buf.is_empty() {
            return Ok(0);
        }
        // Never read past the detectable overrun probe (cap + 1).
        let probe_limit = self.max_bytes.saturating_add(1);
        let remaining = probe_limit.saturating_sub(self.produced);
        if remaining == 0 {
            return Err(bomb(format!(
                "archive member exceeds the {}-byte member limit",
                self.max_bytes
            )));
        }
        let want = buf
            .len()
            .min(usize::try_from(remaining).unwrap_or(usize::MAX));
        let n = self.inner.read(&mut buf[..want]).map_err(ImageError::Io)?;
        if n == 0 {
            self.finished = true;
            return Ok(0);
        }
        let produced = self
            .produced
            .checked_add(n as u64)
            .ok_or_else(|| bomb("archive member byte count overflowed"))?;
        self.check_ratio(produced)?;
        if produced > self.max_bytes {
            return Err(bomb(format!(
                "archive member exceeds the {}-byte member limit after reading {produced} bytes",
                self.max_bytes
            )));
        }
        self.produced = produced;
        Ok(n)
    }

    /// Read the whole remaining member payload under the limits and session quota.
    ///
    /// The bytes are reserved against the session budget up front and shrunk to the actual
    /// decompressed size on success. On any error or cancellation the reservation is rolled
    /// back in full by the RAII guard.
    pub fn read_to_end(
        &mut self,
        quota: &SessionQuota,
        cancel: &AtomicBool,
    ) -> Result<Vec<u8>, ImageError> {
        // Reserve only the part of the session budget that can actually still be used by this
        // read, so a member that fits in the remaining quota is not rejected for also probing
        // the overrun byte past it. The probe byte is still detected via `self.produced`.
        let probe_limit = self.max_bytes.saturating_add(1);
        let member_probe = probe_limit.saturating_sub(self.produced);
        let session_remaining = quota.remaining(self.limits.max_total_session_bytes);
        let reserve_bytes = member_probe.min(session_remaining);
        let mut reservation =
            QuotaReservation::reserve(quota, reserve_bytes, self.limits.max_total_session_bytes)?;
        let mut out = Vec::new();
        let mut chunk = [0u8; 32 * 1024];
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(ImageError::Cancelled);
            }
            // Only probe a tiny slice so the read never advances past what the session budget
            // can still hold: a member must be rejected when its payload exceeds the remaining
            // session quota, not silently truncated.
            let writable = reservation
                .bytes
                .saturating_sub(self.produced)
                .min(chunk.len() as u64);
            let limit = if writable == 0 {
                // Budget is fully consumed: probe one byte to tell EOF from an overrun.
                1usize
            } else {
                usize::try_from(writable).unwrap_or(chunk.len())
            };
            let n = self.read_chunk(&mut chunk[..limit])?;
            if n == 0 {
                break;
            }
            if self.produced > reservation.bytes {
                return Err(bomb(format!(
                    "archive member exceeds the remaining session budget (read {} bytes with {} reserved)",
                    self.produced, reservation.bytes
                )));
            }
            out.try_reserve(n)
                .map_err(|_| bomb("archive member allocation exceeded the member byte limit"))?;
            out.extend_from_slice(&chunk[..n]);
        }
        // Shrink the reservation to the bytes actually produced. `self.produced` already
        // reflects everything read into `out` during this call.
        let consumed = reservation.bytes.min(self.produced);
        reservation.shrink_to(consumed);
        reservation.commit();
        Ok(out)
    }

    /// Enforce the declared compression-ratio cap. A zero `compressed_size_hint` is untrusted:
    /// any non-zero output with a zero hint is rejected as a forged header.
    fn check_ratio(&self, produced: u64) -> Result<(), ImageError> {
        if produced == 0 {
            return Ok(());
        }
        let hint = self.compressed_size_hint;
        if hint == 0 {
            return Err(bomb(
                "archive member declared zero compressed bytes but produced decompressed data",
            ));
        }
        let ratio_cap = self.limits.max_compression_ratio.max(1);
        let Some(max_produced) = hint.checked_mul(ratio_cap) else {
            // A hint so large that the product overflows cannot trip the ratio cap; the
            // member byte cap still applies.
            return Ok(());
        };
        if produced > max_produced {
            return Err(bomb(format!(
                "archive member compression ratio exceeded: {produced} bytes from a {hint}-byte compressed hint (ratio cap {ratio_cap})"
            )));
        }
        Ok(())
    }
}

/// Read at most `max_entry_bytes` from `reader`, enforcing member and session quotas, the
/// compression-ratio cap, and cancellation.
///
/// `compressed_size_hint` is untrusted header data. A hint of `0` for a member that actually
/// emits bytes is rejected as a forged header (never treated as a division-by-zero or a
/// ratio-check bypass). The stricter of `max_entry_bytes` and `limits.max_member_bytes` wins.
///
/// A successful read charges the session quota by the number of bytes returned. Any error,
/// overrun, ratio trip, or cancellation rolls the reservation back to zero.
pub fn read_bounded<R: Read>(
    reader: R,
    max_entry_bytes: u64,
    compressed_size_hint: u64,
    session_budget: &SessionQuota,
    cancel: &AtomicBool,
    limits: &ArchiveLimits,
) -> Result<Vec<u8>, ImageError> {
    let effective_cap = max_entry_bytes.min(limits.max_member_bytes);
    let mut bounded =
        BoundedByteReader::with_member_cap(reader, compressed_size_hint, *limits, effective_cap);
    bounded.read_to_end(session_budget, cancel)
}

/// Convenience alias used by callers that want the classification without pattern matching.
pub fn classify_bounded_error(err: &ImageError) -> Option<BoundedReadErrorKind> {
    match err {
        ImageError::Io(_) => Some(BoundedReadErrorKind::Io),
        ImageError::Archive(ArchiveErrorKind::BombOrQuotaExceeded, _) => {
            Some(BoundedReadErrorKind::BombOrQuotaExceeded)
        }
        _ => None,
    }
}

/// Flush a reader to completion without buffering its bytes, charging the session quota.
///
/// Used to drain a member that the consumer decided to skip, while still enforcing the
/// member, ratio, and session limits.
pub fn drain_bounded<R: Read>(
    reader: R,
    max_entry_bytes: u64,
    compressed_size_hint: u64,
    session_budget: &SessionQuota,
    cancel: &AtomicBool,
    limits: &ArchiveLimits,
) -> Result<(), ImageError> {
    let dropped = read_bounded(
        reader,
        max_entry_bytes,
        compressed_size_hint,
        session_budget,
        cancel,
        limits,
    )?;
    drop(dropped);
    Ok(())
}

// ---------------------------------------------------------------------------
// Entry path sanitization
// ---------------------------------------------------------------------------

/// Maximum logical characters accepted after decoding (defense in depth on top of the
/// byte-length limit so multibyte names cannot explode into oversized logical paths).
const MAX_LOGICAL_CHARS: usize = 8_192;

/// Normalized segments extracted from a member path plus its display leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedArchivePath {
    /// Logical parent path with `/` separators (empty for a root-level member).
    pub logical_parent: String,
    /// Validated leaf display name.
    pub leaf: String,
    /// Whether the raw name ended with a path separator (a directory marker).
    pub is_directory: bool,
}

fn reject_unsafe(reason: &str) -> ImageError {
    unsafe_path(reason)
}

/// Sanitize an archive member path and return `(logical_parent, leaf)`.
///
/// Rejects (as [`ArchiveErrorKind::UnsafeEntryPath`]):
/// - empty names, or names longer than `limits.max_name_bytes` (raw or decoded)
/// - NUL bytes and ASCII control characters (`< 0x20`, `0x7F`)
/// - absolute paths (`/foo`, `\foo`, `C:\foo`, `C:/foo`), Windows drive-relative paths (`C:foo`)
/// - UNC prefixes (`\\server\share`), Windows device namespaces (`\\?\`, `\\.\`)
/// - `..` traversal segments (after separator normalization); `.` and empty segments are
///   dropped rather than rejected
/// - NTFS alternate data streams (`name:stream`, including non-drive colon positions)
/// - trailing dots or spaces on any segment (`name.`, `name `)
/// - Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`, plus
///   superscript `COM¹⁻³`/`LPT¹⁻³`) with or without extensions or trailing spaces/dots
///
/// The returned pair is a logical identity only. It is never joined onto a host filesystem
/// path by this crate; if a future consumer ever writes under a sandbox root, it must validate
/// each segment again.
pub fn sanitize_archive_entry_path(
    raw_name: &[u8],
    decoded_name: &str,
    limits: &ArchiveLimits,
) -> Result<(String, String), ImageError> {
    let sanitized = sanitize_archive_entry_path_detailed(raw_name, decoded_name, limits)?;
    Ok((sanitized.logical_parent, sanitized.leaf))
}

/// Detailed form of [`sanitize_archive_entry_path`] that also reports the directory marker.
pub fn sanitize_archive_entry_path_detailed(
    raw_name: &[u8],
    decoded_name: &str,
    limits: &ArchiveLimits,
) -> Result<SanitizedArchivePath, ImageError> {
    if raw_name.len() > limits.max_name_bytes {
        return Err(reject_unsafe(&format!(
            "archive entry name is {} raw bytes, exceeding the {}-byte limit",
            raw_name.len(),
            limits.max_name_bytes
        )));
    }
    if decoded_name.len() > limits.max_name_bytes {
        return Err(reject_unsafe(&format!(
            "archive entry name is {} bytes after decoding, exceeding the {}-byte limit",
            decoded_name.len(),
            limits.max_name_bytes
        )));
    }
    if raw_name.contains(&0) || decoded_name.contains('\0') {
        return Err(reject_unsafe("archive entry name contains a NUL byte"));
    }
    if decoded_name.chars().count() > MAX_LOGICAL_CHARS {
        return Err(reject_unsafe(&format!(
            "archive entry name exceeds {MAX_LOGICAL_CHARS} characters after decoding"
        )));
    }
    if decoded_name.is_empty() {
        return Err(reject_unsafe("archive entry name is empty"));
    }
    for ch in decoded_name.chars() {
        let cp = ch as u32;
        if cp < 0x20 || cp == 0x7F {
            return Err(reject_unsafe(&format!(
                "archive entry name contains ASCII control character U+{cp:04X}"
            )));
        }
    }

    // Windows device namespaces and UNC paths are significant on every host because archive
    // members are cross-platform input.
    if decoded_name.starts_with("\\\\?\\")
        || decoded_name.starts_with("\\\\.\\")
        || decoded_name.starts_with("//?/")
        || decoded_name.starts_with("//./")
    {
        return Err(reject_unsafe(
            "archive entry name uses an extended-length or device path prefix",
        ));
    }
    if decoded_name.starts_with("\\\\") || decoded_name.starts_with("//") {
        return Err(reject_unsafe("archive entry name is a UNC network path"));
    }
    // Drive-letter paths (`C:\...`, `C:/...`) and drive-relative paths (`C:foo`).
    let chars: Vec<char> = decoded_name.chars().collect();
    if chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        return Err(reject_unsafe(&format!(
            "archive entry name uses a Windows drive-letter path prefix ({})",
            chars[0]
        )));
    }
    // Absolute POSIX or backslash-rooted paths.
    if decoded_name.starts_with('/') || decoded_name.starts_with('\\') {
        return Err(reject_unsafe(
            "archive entry name is absolute (leading path separator)",
        ));
    }

    let is_directory = decoded_name.ends_with('/') || decoded_name.ends_with('\\');
    let normalized = decoded_name.replace('\\', "/");
    let mut segments: Vec<&str> = Vec::new();
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(reject_unsafe(
                "archive entry name contains a parent-directory (..) traversal segment",
            ));
        }
        validate_segment(segment)?;
        segments.push(segment);
    }
    let Some((leaf, parent_segments)) = segments.split_last() else {
        return Err(reject_unsafe(
            "archive entry name contains no file or directory segments",
        ));
    };
    Ok(SanitizedArchivePath {
        logical_parent: parent_segments.join("/"),
        leaf: (*leaf).to_owned(),
        is_directory,
    })
}

/// Validate one already-split path segment against NTFS ADS, trailing dot/space, and Windows
/// reserved device names (including with extensions and superscript digits).
fn validate_segment(segment: &str) -> Result<(), ImageError> {
    if segment.contains(':') {
        return Err(reject_unsafe(&format!(
            "archive entry segment {segment:?} contains an NTFS alternate data stream or colon"
        )));
    }
    if segment.ends_with('.') || segment.ends_with(' ') {
        return Err(reject_unsafe(&format!(
            "archive entry segment {segment:?} ends with a dot or space, which Windows folds away"
        )));
    }
    if is_reserved_device_name(segment) {
        return Err(reject_unsafe(&format!(
            "archive entry segment {segment:?} is a Windows reserved device name"
        )));
    }
    Ok(())
}

/// True when the segment is a Windows reserved device name, optionally carrying an extension
/// and/or trailing dots/spaces, and including the superscript digit variants `COM¹²³` /
/// `LPT¹²³`.
fn is_reserved_device_name(segment: &str) -> bool {
    // Windows folds trailing spaces and dots when resolving device names.
    let trimmed = segment.trim_end_matches([' ', '.']);
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    if bytes.len() < 4 || !(bytes.starts_with(b"COM") || bytes.starts_with(b"LPT")) {
        return false;
    }
    let tail = &upper[3..];
    // COM1..COM9 / LPT1..LPT9 (ASCII digit 1-9), or the superscript variants
    // COM¹..COM³ / LPT¹..LPT³ (U+00B9, U+00B2, U+00B3).
    if tail.chars().count() != 1 {
        return false;
    }
    let Some(ch) = tail.chars().next() else {
        return false;
    };
    (ch.is_ascii_digit() && ch != '0') || matches!(ch, '\u{00B9}' | '\u{00B2}' | '\u{00B3}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> ArchiveLimits {
        ArchiveLimits::default()
    }

    #[test]
    fn ordinary_paths_are_accepted_and_normalized() {
        let limits = limits();
        let (parent, leaf) =
            sanitize_archive_entry_path(b"dir/sub/001.jpg", "dir/sub/001.jpg", &limits)
                .expect("valid nested path");
        assert_eq!(parent, "dir/sub");
        assert_eq!(leaf, "001.jpg");

        let (parent, leaf) =
            sanitize_archive_entry_path(b"dir\\sub\\002.jpg", "dir\\sub\\002.jpg", &limits)
                .expect("backslash separators are normalized");
        assert_eq!(parent, "dir/sub");
        assert_eq!(leaf, "002.jpg");

        let (parent, leaf) = sanitize_archive_entry_path(b"./003.jpg", "./003.jpg", &limits)
            .expect("leading dot segment is dropped");
        assert!(parent.is_empty());
        assert_eq!(leaf, "003.jpg");
    }

    #[test]
    fn absolute_and_drive_paths_are_rejected() {
        let limits = limits();
        for name in [
            "/etc/passwd",
            "\\Windows\\System32\\evil.dll",
            "C:\\evil.jpg",
            "C:/evil.jpg",
            "c:relative.jpg",
            "\\\\server\\share\\file.jpg",
            "//server/share/file.jpg",
            "\\\\?\\C:\\evil.jpg",
            "\\\\.\\PHYSICALDRIVE0",
            "//?/C:/evil.jpg",
            "//./COM1",
        ] {
            let err = sanitize_archive_entry_path(name.as_bytes(), name, &limits)
                .expect_err(&format!("{name} must be rejected"));
            assert!(
                matches!(
                    err,
                    ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
                ),
                "{name}: {err:?}"
            );
        }
    }

    #[test]
    fn traversal_segments_are_rejected() {
        let limits = limits();
        for name in [
            "../evil.jpg",
            "a/../../evil.jpg",
            "a\\..\\evil.jpg",
            "..",
            "..\\foo",
        ] {
            let err = sanitize_archive_entry_path(name.as_bytes(), name, &limits)
                .expect_err(&format!("{name} must be rejected"));
            assert!(
                matches!(
                    err,
                    ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
                ),
                "{name}: {err:?}"
            );
        }
    }

    #[test]
    fn ntfs_ads_and_trailing_dot_or_space_are_rejected() {
        let limits = limits();
        for name in [
            "photo.jpg:hidden",
            "dir:stream/file.jpg",
            "trailing.",
            "trailing ",
            "dir./file.jpg",
            "dir /file.jpg",
        ] {
            let err = sanitize_archive_entry_path(name.as_bytes(), name, &limits)
                .expect_err(&format!("{name} must be rejected"));
            assert!(
                matches!(
                    err,
                    ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
                ),
                "{name}: {err:?}"
            );
        }
    }

    #[test]
    fn windows_reserved_device_names_are_rejected_with_extensions_and_superscripts() {
        let limits = limits();
        for name in [
            "CON",
            "con.png",
            "PRN.jpg",
            "AUX",
            "NUL",
            "COM1",
            "com9.jpg",
            "LPT1",
            "lpt9.txt",
            "dir/con.png",
            "COM\u{00B9}",
            "LPT\u{00B3}.jpg",
        ] {
            let err = sanitize_archive_entry_path(name.as_bytes(), name, &limits)
                .expect_err(&format!("{name} must be rejected as reserved"));
            assert!(
                matches!(
                    err,
                    ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
                ),
                "{name}: {err:?}"
            );
        }
    }

    #[test]
    fn control_characters_nul_and_overlong_names_are_rejected() {
        let mut narrow = limits();
        narrow.max_name_bytes = 8;
        let err = sanitize_archive_entry_path(b"123456789.jpg", "123456789.jpg", &narrow)
            .expect_err("overlong name rejected");
        assert!(matches!(
            err,
            ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
        ));
        let err = sanitize_archive_entry_path(b"bad\x0aname.jpg", "bad\nname.jpg", &limits())
            .expect_err("control character rejected");
        assert!(matches!(
            err,
            ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
        ));
        let err = sanitize_archive_entry_path(b"a\0b.jpg", "a\0b.jpg", &limits())
            .expect_err("NUL rejected");
        assert!(matches!(
            err,
            ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)
        ));
    }
}
