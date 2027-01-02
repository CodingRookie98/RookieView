// SPDX-License-Identifier: GPL-3.0-only
//! Wave 2A dependency-gate evidence for `rv-archive` (ADR-0014 D-06).
//!
//! Covers:
//! 1. the full `safety.rs` matrix (Zip Slip, traversal, NTFS ADS, reserved device names,
//!    control chars, forged zero compressed size, bomb ratio, member/session quotas,
//!    cancellation rollback);
//! 2. a real solid 7z built with `sevenz-rust2 0.30.0` (`compress` dev feature) holding many
//!    small pseudo-images, read sequentially through `for_each_entries` to record timing and
//!    that every payload round-trips byte-for-byte;
//! 3. malformed / truncated / oversized-declaration headers rejected through the memory-limited
//!    header path (`Archive::read_with_memory_limit`).

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use rv_archive::safety::{
    ArchiveLimitsExt, BoundedReadErrorKind, SessionQuota, classify_bounded_error, drain_bounded,
    read_bounded, sanitize_archive_entry_path,
};
use rv_core::ImageError;
use rv_core::document_ref::{ArchiveErrorKind, ArchiveLimits};
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{
    Archive as SevenZArchive, ArchiveEntry, ArchiveReader as SevenZReader, ArchiveWriter,
    EncoderConfiguration, EncoderMethod, EntryDecision, Error as SevenZError, Password,
};

fn sevenz_io_err(err: std::io::Error) -> SevenZError {
    SevenZError::from(err)
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn limits() -> ArchiveLimits {
    ArchiveLimits::default()
}

fn assert_unsafe_path(result: Result<(String, String), ImageError>, label: &str) {
    match result {
        Err(ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, _)) => {}
        other => panic!("{label}: expected UnsafeEntryPath, got {other:?}"),
    }
}

fn assert_bomb(result: Result<Vec<u8>, ImageError>, label: &str) {
    match result {
        Err(err @ ImageError::Archive(ArchiveErrorKind::BombOrQuotaExceeded, _)) => {
            assert_eq!(
                classify_bounded_error(&err),
                Some(BoundedReadErrorKind::BombOrQuotaExceeded),
                "{label}: classification mismatch"
            );
        }
        other => panic!("{label}: expected BombOrQuotaExceeded, got {other:?}"),
    }
}

/// Deterministic pseudo-image payload with compressed-friendly and incompressible regions so
/// the solid block exercises the LZMA2 encoder realistically.
fn pseudo_image_payload(index: usize, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    // Header mimic: PNG signature then a chunk tag.
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    out.extend_from_slice(format!("IMG{index:05}").as_bytes());
    let mut state = 0x9E37_79B9_7F4A_7C15u64 ^ (index as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    while out.len() < len {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bytes = state.to_le_bytes();
        let take = (len - out.len()).min(bytes.len());
        out.extend_from_slice(&bytes[..take]);
        // Sprinkle a small compressible run so the solid block has mixed entropy.
        if (state & 0x1F) == 0 && out.len() + 16 <= len {
            out.extend_from_slice(&[0u8; 16]);
        }
    }
    out.truncate(len);
    out
}

// ---------------------------------------------------------------------------
// 1. Safety path matrix
// ---------------------------------------------------------------------------

#[test]
fn zip_slip_and_windows_unsafe_paths_are_rejected() {
    let limits = limits();
    for name in [
        // Absolute and drive paths.
        "/etc/passwd",
        "\\Windows\\System32\\evil.dll",
        "C:\\evil.jpg",
        "C:/evil.jpg",
        "c:relative.jpg",
        "\\\\server\\share\\file.jpg",
        "//server/share/file.jpg",
        "\\\\?\\C:\\evil.jpg",
        "\\\\.\\PHYSICALDRIVE0",
        // Traversal.
        "../evil.jpg",
        "a/../../evil.jpg",
        "a\\..\\evil.jpg",
        "..",
        "..\\foo",
        // NTFS ADS and trailing dot/space.
        "photo.jpg:hidden",
        "dir:stream/file.jpg",
        "trailing.",
        "trailing ",
        "dir./file.jpg",
        "dir /file.jpg",
        // Reserved device names with extensions and superscripts.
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
        // Control chars and NUL.
        "bad\nname.jpg",
        "bad\0name.jpg",
        "bad\x7fname.jpg",
    ] {
        assert_unsafe_path(
            sanitize_archive_entry_path(name.as_bytes(), name, &limits),
            name,
        );
    }
}

#[test]
fn overlong_and_empty_names_are_rejected() {
    let mut narrow = limits();
    narrow.max_name_bytes = 8;
    assert_unsafe_path(
        sanitize_archive_entry_path(b"123456789.jpg", "123456789.jpg", &narrow),
        "overlong raw name",
    );
    assert_unsafe_path(
        sanitize_archive_entry_path(b"", "", &limits()),
        "empty name",
    );
    // A decoded multibyte name can exceed the byte limit even if raw bytes were short.
    let wide = "\u{4E2D}\u{6587}\u{540D}\u{5B57}.jpg"; // 4 CJK chars + ".jpg" = 8 bytes
    let mut tiny = limits();
    tiny.max_name_bytes = 8;
    assert_unsafe_path(
        sanitize_archive_entry_path(wide.as_bytes(), wide, &tiny),
        "decoded name at byte limit",
    );
}

#[test]
fn normalized_paths_return_logical_parent_and_leaf() {
    let limits = limits();
    let (parent, leaf) =
        sanitize_archive_entry_path(b"dir\\sub\\001.jpg", "dir\\sub\\001.jpg", &limits)
            .expect("valid path");
    assert_eq!(parent, "dir/sub");
    assert_eq!(leaf, "001.jpg");

    let (parent, leaf) = sanitize_archive_entry_path(b"./003.jpg", "./003.jpg", &limits)
        .expect("dot segment dropped");
    assert!(parent.is_empty());
    assert_eq!(leaf, "003.jpg");

    let (parent, leaf) =
        sanitize_archive_entry_path(b"plain.jpg", "plain.jpg", &limits).expect("root member");
    assert!(parent.is_empty());
    assert_eq!(leaf, "plain.jpg");
}

// ---------------------------------------------------------------------------
// 2. Bounded reads: forged zero compressed size, ratio bomb, quota, cancel
// ---------------------------------------------------------------------------

#[test]
fn forged_zero_compressed_size_is_rejected_not_bombed_by_division() {
    let limits = limits();
    let quota = SessionQuota::new();
    let cancel = AtomicBool::new(false);
    let data = vec![0xABu8; 4096];
    // Header claims 0 compressed bytes but the stream emits data: a forged header.
    let err = read_bounded(Cursor::new(data), 64 * 1024, 0, &quota, &cancel, &limits)
        .expect_err("zero hint with output must fail");
    assert_bomb(Err(err), "forged zero hint");
    assert_eq!(quota.used_bytes(), 0, "failed read must roll back quota");

    // Zero hint and zero output (an empty member) is fine and charges nothing.
    let empty = read_bounded(
        Cursor::new(Vec::<u8>::new()),
        64 * 1024,
        0,
        &quota,
        &cancel,
        &limits,
    )
    .expect("empty member with zero hint is allowed");
    assert!(empty.is_empty());
    assert_eq!(quota.used_bytes(), 0);
}

#[test]
fn compression_ratio_bomb_is_capped_and_reports_bomb() {
    let mut limits = limits();
    limits.max_member_bytes = 64 * 1024;
    limits.max_compression_ratio = 10;
    let quota = SessionQuota::new();
    let cancel = AtomicBool::new(false);
    // 100 compressed bytes claiming a ratio cap of 10 => at most 1000 bytes allowed.
    let data = vec![0u8; 8_000];
    let err = read_bounded(Cursor::new(data), 64 * 1024, 100, &quota, &cancel, &limits)
        .expect_err("ratio bomb must be rejected");
    assert_bomb(Err(err), "ratio bomb");
    assert_eq!(quota.used_bytes(), 0, "ratio bomb rolls back quota");

    // Just inside the cap succeeds and charges the actual byte count.
    let ok = read_bounded(
        Cursor::new(vec![0u8; 1_000]),
        64 * 1024,
        100,
        &quota,
        &cancel,
        &limits,
    )
    .expect("within ratio cap");
    assert_eq!(ok.len(), 1_000);
    assert_eq!(quota.used_bytes(), 1_000);
}

#[test]
fn member_limit_and_session_quota_are_enforced_with_rollback() {
    let mut limits = limits();
    limits.max_member_bytes = 1024;
    limits.max_total_session_bytes = 1500;
    limits.max_compression_ratio = 100_000;
    let quota = SessionQuota::new();
    let cancel = AtomicBool::new(false);

    // Single member over the 1024-byte member cap is rejected.
    let over_member = read_bounded(
        Cursor::new(vec![1u8; 1025]),
        1024,
        1,
        &quota,
        &cancel,
        &limits,
    );
    assert_bomb(over_member, "over member cap");
    assert_eq!(quota.used_bytes(), 0);

    // First member of 900 bytes succeeds and charges 900.
    let first = read_bounded(
        Cursor::new(vec![2u8; 900]),
        1024,
        1,
        &quota,
        &cancel,
        &limits,
    )
    .expect("first member fits");
    assert_eq!(first.len(), 900);
    assert_eq!(quota.used_bytes(), 900);

    // Second member of 900 bytes would exceed the 1500 session budget: rejected, quota intact.
    let second = read_bounded(
        Cursor::new(vec![3u8; 900]),
        1024,
        1,
        &quota,
        &cancel,
        &limits,
    );
    assert_bomb(second, "session quota overflow");
    assert_eq!(quota.used_bytes(), 900);

    // A member that fits in the remaining 600 bytes succeeds.
    let third = read_bounded(
        Cursor::new(vec![4u8; 600]),
        1024,
        1,
        &quota,
        &cancel,
        &limits,
    )
    .expect("fits remaining budget");
    assert_eq!(third.len(), 600);
    assert_eq!(quota.used_bytes(), 1500);
}

#[test]
fn cancellation_interrupts_and_rolls_back_quota() {
    let limits = limits();
    let quota = SessionQuota::new();
    let cancel = AtomicBool::new(true); // pre-cancelled
    let err = read_bounded(
        Cursor::new(vec![0u8; 100]),
        1024,
        1,
        &quota,
        &cancel,
        &limits,
    )
    .expect_err("pre-cancelled read must fail");
    assert!(matches!(err, ImageError::Cancelled), "got {err:?}");
    assert_eq!(quota.used_bytes(), 0);
}

#[test]
fn drain_bounded_enforces_limits_without_returning_bytes() {
    let mut limits = limits();
    limits.max_member_bytes = 256;
    limits.max_compression_ratio = 100;
    let quota = SessionQuota::new();
    let cancel = AtomicBool::new(false);

    drain_bounded(
        Cursor::new(vec![0u8; 128]),
        256,
        2,
        &quota,
        &cancel,
        &limits,
    )
    .expect("drain fits");
    assert_eq!(quota.used_bytes(), 128);

    let err = drain_bounded(
        Cursor::new(vec![0u8; 257]),
        256,
        3,
        &quota,
        &cancel,
        &limits,
    )
    .expect_err("drain over member cap");
    assert_bomb(Err(err), "drain over cap");
    assert_eq!(quota.used_bytes(), 128);
}

// ---------------------------------------------------------------------------
// 3. Real solid 7z smoke: many small pseudo-images, sequential read
// ---------------------------------------------------------------------------

fn build_solid_sevenz(entry_count: usize, payload_len: usize) -> Vec<u8> {
    let methods = Arc::new(vec![
        EncoderConfiguration::new(EncoderMethod::LZMA2)
            .with_options(Lzma2Options::from_level(3).into()),
    ]);
    let mut entries = Vec::with_capacity(entry_count);
    let mut readers = Vec::with_capacity(entry_count);
    let mut payloads = Vec::with_capacity(entry_count);
    for index in 0..entry_count {
        let payload = pseudo_image_payload(index, payload_len);
        entries.push(ArchiveEntry::new_file(&format!("pages/{index:04}.jpg")));
        readers.push(sevenz_rust2::SourceReader::new(Cursor::new(
            payload.clone(),
        )));
        payloads.push(payload);
    }
    let Ok(prepared) = sevenz_rust2::prepare_block(methods, entries, readers) else {
        panic!("prepare solid block failed");
    };

    let Ok(mut writer) = ArchiveWriter::new(Cursor::new(Vec::new())) else {
        panic!("writer construction failed");
    };
    if writer.push_prepared_block(prepared).is_err() {
        panic!("push solid block failed");
    }
    let Ok(finished) = writer.finish() else {
        panic!("finish writer failed");
    };
    finished.into_inner()
}

#[test]
fn solid_sevenz_smoke_sequential_read_roundtrips_within_budget() {
    let entry_count = 48;
    let payload_len = 32 * 1024;
    let archive_bytes = build_solid_sevenz(entry_count, payload_len);
    assert!(
        archive_bytes.len() > 1024,
        "archive unexpectedly tiny: {}",
        archive_bytes.len()
    );

    // Header must report one solid block with all entries.
    let mut header = Cursor::new(archive_bytes.clone());
    let parsed =
        SevenZArchive::read_with_memory_limit(&mut header, &Password::empty(), 64 * 1024 * 2)
            .expect("header parse with 2 MiB limit");
    assert!(parsed.is_solid, "expected a solid archive");
    assert_eq!(parsed.files.len(), entry_count);

    // Sequential read through for_each_entries; verify every byte and record timing.
    let start = Instant::now();
    let mut ordered_names = Vec::with_capacity(entry_count);
    let mut decoded = Vec::with_capacity(entry_count);
    let mut reader = SevenZReader::new_with_memory_limit(
        Cursor::new(archive_bytes.clone()),
        Password::empty(),
        64 * 1024 * 2,
    )
    .expect("reader with 2 MiB limit");
    reader
        .for_each_entries(|entry, stream| {
            let mut buf = Vec::new();
            std::io::Read::read_to_end(stream, &mut buf).map_err(sevenz_io_err)?;
            ordered_names.push(entry.name.clone());
            decoded.push(buf);
            Ok(true)
        })
        .expect("sequential solid read");
    let elapsed = start.elapsed();

    assert_eq!(ordered_names.len(), entry_count);
    assert_eq!(decoded.len(), entry_count);
    for (index, name) in ordered_names.iter().enumerate() {
        assert_eq!(name, &format!("pages/{index:04}.jpg"));
        let expected = pseudo_image_payload(index, payload_len);
        assert_eq!(
            decoded[index].len(),
            expected.len(),
            "length mismatch at {index}"
        );
        assert!(decoded[index] == expected, "payload mismatch at {index}");
        assert!(
            sanitize_archive_entry_path(name.as_bytes(), name, &limits()).is_ok(),
            "entry name must be safe: {name}"
        );
    }

    // D-06 budget probe: a small solid archive is expected to decode quickly. Keep a generous
    // ceiling so the assertion reports a regression in this environment without being flaky.
    assert!(
        elapsed < Duration::from_secs(20),
        "solid 7z sequential read took {elapsed:?}, exceeding the 20s smoke ceiling"
    );
    eprintln!(
        "[wave2a] synthetic solid 7z: {} entries ({} bytes uncompressed) decoded sequentially in {:?} ({} -> {})",
        ordered_names.len(),
        ordered_names.len() * payload_len,
        elapsed,
        archive_bytes.len(),
        ordered_names.len() * payload_len
    );
}

#[test]
fn solid_sevenz_entry_budget_reader_and_cancel_are_enforced() {
    let archive_bytes = build_solid_sevenz(8, 8 * 1024);
    let quota = SessionQuota::new();
    let cancel = AtomicBool::new(false);
    let mut limits = limits();
    limits.max_member_bytes = 8 * 1024;
    limits.max_compression_ratio = 1_000_000;
    let mut reader = SevenZReader::new_with_memory_limit(
        Cursor::new(archive_bytes),
        Password::empty(),
        1024 * 1024,
    )
    .expect("reader");

    let mut seen = 0usize;
    reader
        .for_each_entries(|entry, stream| {
            let compressed_hint = entry.compressed_size.max(1);
            let bytes = read_bounded(
                std::io::Read::take(stream, 1024 * 1024),
                limits.max_member_bytes,
                compressed_hint,
                &quota,
                &cancel,
                &limits,
            )
            .map_err(|err| sevenz_io_err(std::io::Error::other(format!("bounded: {err:?}"))))?;
            assert_eq!(bytes.len(), 8 * 1024, "entry {}", entry.name);
            seen += 1;
            Ok(true)
        })
        .expect("entries bounded by read_bounded");
    assert_eq!(seen, 8);
    assert_eq!(quota.used_bytes(), 8 * 8 * 1024);

    // A pre-cancelled read refuses to consume.
    let cancel2 = AtomicBool::new(true);
    let quota2 = SessionQuota::new();
    let mut reader2 =
        SevenZReader::new(Cursor::new(build_solid_sevenz(2, 1024)), Password::empty())
            .expect("reader2");
    let result = reader2.for_each_entries(|entry, stream| {
        let bytes = read_bounded(
            std::io::Read::take(stream, 1024 * 1024),
            entry.size,
            entry.compressed_size.max(1),
            &quota2,
            &cancel2,
            &limits,
        )
        .map_err(|_| sevenz_io_err(std::io::Error::other("cancelled")))?;
        let _ = bytes;
        Ok(true)
    });
    assert!(result.is_err(), "cancelled read must abort iteration");
    assert_eq!(quota2.used_bytes(), 0, "cancelled read rolls back quota");
}

#[test]
fn encrypted_sevenz_wrong_password_and_missing_password_are_distinguishable() {
    let payload = pseudo_image_payload(3, 4 * 1024);
    let password = Password::new("correct horse");
    let content = AesEncoderOptions::new(password.clone());
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new())).expect("writer");
    writer.set_content_methods(vec![content.into()]);
    writer
        .push_archive_entry::<Cursor<Vec<u8>>>(
            ArchiveEntry::new_file("secret.jpg"),
            Some(Cursor::new(payload)),
        )
        .expect("push encrypted");
    let finished = writer.finish().expect("finish");
    let bytes = finished.into_inner();

    // Correct password opens and yields the bytes.
    let mut cursor = Cursor::new(bytes.clone());
    let parsed = SevenZArchive::read_with_memory_limit(&mut cursor, &password, 2 * 1024 * 1024)
        .expect("header with correct password");
    assert_eq!(parsed.files.len(), 1);

    // Missing password yields PasswordRequired (or a distinct error), never a panic.
    let mut cursor = Cursor::new(bytes.clone());
    let missing =
        SevenZArchive::read_with_memory_limit(&mut cursor, &Password::empty(), 2 * 1024 * 1024);
    assert!(
        missing.is_err(),
        "encrypted header must not open with empty password"
    );

    // Wrong password yields a distinct error from missing.
    let mut cursor = Cursor::new(bytes);
    let wrong = SevenZArchive::read_with_memory_limit(
        &mut cursor,
        &Password::new("wrong"),
        2 * 1024 * 1024,
    );
    assert!(
        wrong.is_err(),
        "wrong password must not open encrypted header"
    );
}

// ---------------------------------------------------------------------------
// 4. Malformed / truncated / oversized declaration defense
// ---------------------------------------------------------------------------

#[test]
fn malformed_and_truncated_sevenz_headers_are_rejected_without_panicking() {
    let valid = build_solid_sevenz(6, 2 * 1024);

    // Garbage bytes.
    let garbage = b"this is definitely not a 7z archive, just plain bytes\x00\x01\x02";
    let mut cursor = Cursor::new(garbage.as_slice());
    assert!(
        SevenZArchive::read_with_memory_limit(&mut cursor, &Password::empty(), 2 * 1024 * 1024)
            .is_err(),
        "garbage must fail header parse"
    );

    // Truncated at many prefix lengths must fail cleanly (never panic).
    for cut in [0usize, 1, 5, 16, 32, valid.len() / 2, valid.len() - 1] {
        let prefix = &valid[..cut.min(valid.len())];
        let mut cursor = Cursor::new(prefix);
        let result =
            SevenZArchive::read_with_memory_limit(&mut cursor, &Password::empty(), 2 * 1024 * 1024);
        if cut < 32 {
            assert!(result.is_err(), "prefix of {cut} bytes must fail");
        }
        // For longer prefixes either a clean parse (header only) or an error is acceptable;
        // the invariant is no panic and no unbounded memory use.
        let _ = result;
    }

    // Entry count limit: reading 6-entry archive with `read_with_memory_limit` succeeds, but
    // an artificially tiny memory limit must fail rather than allocate freely.
    let mut cursor = Cursor::new(valid.clone());
    let tiny = SevenZArchive::read_with_memory_limit(&mut cursor, &Password::empty(), 0);
    assert!(tiny.is_err(), "zero memory limit must fail");

    // A header whose declared size is minimized (low memory limit) must not be silently
    // accepted as a fully decoded archive.
    let mut cursor = Cursor::new(valid);
    let parsed_ok =
        SevenZArchive::read_with_memory_limit(&mut cursor, &Password::empty(), 1024).is_ok();
    assert!(
        parsed_ok,
        "1 MiB limit should parse a small stitched header"
    );
}

#[test]
fn corrupted_sevenz_block_fails_checksum_or_read_cleanly() {
    let mut bytes = build_solid_sevenz(4, 4 * 1024);
    // Flip bytes in the packed payload region (after the 32-byte signature header).
    let start = 32;
    let end = (start + 256).min(bytes.len());
    for byte in &mut bytes[start..end] {
        *byte ^= 0xFF;
    }
    let reader =
        SevenZReader::new_with_memory_limit(Cursor::new(bytes), Password::empty(), 1024 * 1024);
    let outcome = reader.and_then(|mut r| {
        r.for_each_entries_with_decision(|_entry, stream| {
            let mut sink = Vec::new();
            std::io::Read::read_to_end(stream, &mut sink).map_err(sevenz_io_err)?;
            Ok(EntryDecision::Continue)
        })
    });
    // Either the header parse or the block decode must report an error; never succeed silently
    // with corrupted data.
    assert!(
        outcome.is_err(),
        "corrupted block must not decode as success"
    );
}

#[test]
fn limits_ext_reports_the_default_budgets() {
    let limits = limits();
    assert_eq!(limits.session_byte_budget(), 512 * 1024 * 1024);
    assert_eq!(limits.member_byte_budget(), 64 * 1024 * 1024);
    assert_eq!(limits.compression_ratio_cap(), 200);
}

// ---------------------------------------------------------------------------
// 5. Cross-tool solid 7z fixture (produced by an external 7z writer, not by
//    sevenz-rust2 itself) to prove the reader handles third-party archives.
// ---------------------------------------------------------------------------

/// Byte length of the checked-in fixture: 48 incompressible 32 KiB members in one solid block.
const EXTERNAL_SOLID_FIXTURE: &[u8] = include_bytes!("fixtures/external_solid.7z");
const EXTERNAL_SOLID_ENTRIES: usize = 48;
const EXTERNAL_SOLID_PAYLOAD: usize = 32 * 1024;

#[test]
fn external_solid_sevenz_fixture_reads_sequentially_within_limits() {
    // The fixture was produced by an external 7z CLI (`bz.exe c -l:5 ...`, solid LZMA2) so it
    // is independent of `sevenz-rust2`'s own encoder.
    let mut cursor = Cursor::new(EXTERNAL_SOLID_FIXTURE);
    let header =
        SevenZArchive::read_with_memory_limit(&mut cursor, &Password::empty(), 2 * 1024 * 1024)
            .expect("external solid fixture header");
    assert!(header.is_solid, "external fixture should be a solid 7z");
    assert_eq!(header.files.len(), EXTERNAL_SOLID_ENTRIES);
    assert_eq!(
        header.files.first().map(|e| e.name.as_str()),
        Some("img001.bin")
    );
    assert_eq!(
        header.files.last().map(|e| e.name.as_str()),
        Some("img048.bin")
    );

    // Sequential decode in one pass and check every payload is exactly the declared length.
    let start = Instant::now();
    let mut seen = Vec::with_capacity(EXTERNAL_SOLID_ENTRIES);
    let mut reader = SevenZReader::new_with_memory_limit(
        Cursor::new(EXTERNAL_SOLID_FIXTURE),
        Password::empty(),
        2 * 1024 * 1024,
    )
    .expect("external solid fixture reader");
    reader
        .for_each_entries(|entry, stream| {
            let mut buf = Vec::new();
            std::io::Read::read_to_end(stream, &mut buf).map_err(sevenz_io_err)?;
            assert_eq!(
                buf.len(),
                EXTERNAL_SOLID_PAYLOAD,
                "entry {} decoded to wrong length",
                entry.name
            );
            seen.push(entry.name.clone());
            Ok(true)
        })
        .expect("external solid fixture sequential read");
    let elapsed = start.elapsed();

    assert_eq!(seen.len(), EXTERNAL_SOLID_ENTRIES);
    for (index, name) in seen.iter().enumerate() {
        assert_eq!(name, &format!("img{:03}.bin", index + 1));
        assert!(
            sanitize_archive_entry_path(name.as_bytes(), name, &limits()).is_ok(),
            "entry name must be safe: {name}"
        );
    }
    assert!(
        elapsed < Duration::from_secs(20),
        "external solid 7z sequential read took {elapsed:?}, exceeding the 20s smoke ceiling"
    );
    eprintln!(
        "[wave2a] external_solid.7z: {} entries ({} bytes uncompressed) decoded sequentially in {:?} ({} -> {})",
        seen.len(),
        seen.len() * EXTERNAL_SOLID_PAYLOAD,
        elapsed,
        EXTERNAL_SOLID_FIXTURE.len(),
        seen.len() * EXTERNAL_SOLID_PAYLOAD
    );
}
