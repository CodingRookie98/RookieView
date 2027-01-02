// SPDX-License-Identifier: GPL-3.0-only
//! Wave 2A dependency-gate facade.
//!
//! The container decoders arrive in Wave 2B/2C. Until then this module holds the pinned
//! D-02 crate instances so the production dependency graph is real (not merely declared) and
//! so the Wave 2A gate can prove what compiles and links for both target triples.

use std::io::Cursor;

use sevenz_rust2::{Archive as SevenZArchive, ArchiveReader as SevenZReader, Password};
use zip::ZipArchive;

/// Prove the `zip` instance is the exact crate/lock pinned by the workspace gate.
pub fn zip_archive_reader_available(bytes: Vec<u8>) -> bool {
    ZipArchive::new(Cursor::new(bytes)).is_ok()
}

/// Prove `sevenz-rust2` 0.30.0 header parsing is compiled in and reachable.
pub fn sevenz_archive_header_available(bytes: &[u8]) -> bool {
    let mut cursor = Cursor::new(bytes);
    SevenZArchive::read(&mut cursor, &Password::empty()).is_ok()
}

/// Prove the `sevenz-rust2` reader path is compiled in (used by Wave 2B solid decoding).
pub fn sevenz_reader_available(bytes: Vec<u8>) -> bool {
    SevenZReader::new(Cursor::new(bytes), Password::empty()).is_ok()
}

/// Prove `tar` 0.4.47 (xattr disabled) is compiled in and can enumerate an archive's entries.
///
/// Note: `tar::Archive::entries` is lazy and returns `Ok` even for garbage input; the useful
/// invariant is that iterating entries on non-tar bytes yields no valid entry and never panics.
pub fn tar_entries_available(bytes: Vec<u8>) -> bool {
    let mut archive = tar::Archive::new(Cursor::new(bytes));
    let Ok(entries) = archive.entries() else {
        return false;
    };
    for entry in entries {
        match entry {
            Ok(entry) => return entry.path().is_ok(),
            Err(_) => continue,
        }
    }
    false
}

/// Prove `flate2` (rust_backend) is compiled in for the `.tar.gz` container layer.
pub fn flate2_gzip_decoder_available(bytes: &[u8]) -> bool {
    use flate2::read::GzDecoder;
    let mut decoder = GzDecoder::new(bytes);
    let mut sink = [0u8; 1];
    use std::io::Read;
    matches!(decoder.read(&mut sink), Ok(0..=1))
}

/// Prove `encoding_rs` is compiled in for entry-name decoding (UTF-8 / Shift-JIS / GB18030).
pub fn encoding_rs_supports_gb18030() -> bool {
    encoding_rs::GB18030.decode(&[0xD6, 0xD0, 0xCE, 0xC4]).0 == "\u{4E2D}\u{6587}"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facade_rejects_garbage_without_panicking() {
        assert!(!zip_archive_reader_available(b"not a zip".to_vec()));
        assert!(!sevenz_archive_header_available(b"not a 7z archive at all"));
        assert!(!sevenz_reader_available(b"still not a 7z archive".to_vec()));
        assert!(!flate2_gzip_decoder_available(b"not gzip"));
        assert!(encoding_rs_supports_gb18030());
        assert!(!tar_entries_available(b"not a tar".to_vec()));
    }
}
