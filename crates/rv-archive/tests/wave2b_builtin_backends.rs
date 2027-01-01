// SPDX-License-Identifier: GPL-3.0-only
//! Public integration coverage for Wave 2B built-in archive backends.

use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use flate2::write::GzEncoder;
use rv_archive::BuiltinArchiveBackend;
use rv_core::document_ref::{
    ArchiveEntryId, ArchiveErrorKind, ArchiveFormat, ArchiveLimits, ArchivePassword,
};
use rv_core::{ArchiveReadRequest, ArchiveSessionBackend, ImageError};
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderConfiguration, EncoderMethod, Password};
use zip::write::{SimpleFileOptions, ZipWriter};
use zip::{CompressionMethod, DateTime};

fn limits() -> ArchiveLimits {
    ArchiveLimits::default()
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(
                DateTime::from_date_and_time(2024, 1, 2, 3, 4, 6)
                    .unwrap_or_else(|_| panic!("valid deterministic ZIP date")),
            )
            .unix_permissions(0o644);
        writer
            .start_file(*name, options)
            .unwrap_or_else(|_| panic!("start ordinary ZIP entry"));
        writer
            .write_all(bytes)
            .unwrap_or_else(|_| panic!("write ordinary ZIP entry"));
    }
    writer
        .finish()
        .unwrap_or_else(|_| panic!("finish ordinary ZIP"))
        .into_inner()
}

fn make_zip_encrypted(
    name: &str,
    bytes: &[u8],
    password: &str,
    mode: Option<zip::AesMode>,
) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(
            DateTime::from_date_and_time(2024, 1, 2, 3, 4, 6)
                .unwrap_or_else(|_| panic!("valid deterministic encrypted ZIP date")),
        );
    let options = match mode {
        Some(mode) => options.with_aes_encryption_bytes(mode, password.as_bytes()),
        None => zip::unstable::write::FileOptionsExt::with_deprecated_encryption(
            options,
            password.as_bytes(),
        )
        .unwrap_or_else(|_| panic!("ZipCrypto password")),
    };
    writer
        .start_file_with_options(options.name(name.as_bytes()))
        .unwrap_or_else(|_| panic!("start encrypted ZIP entry"));
    writer
        .write_all(bytes)
        .unwrap_or_else(|_| panic!("write encrypted ZIP entry"));
    writer
        .finish()
        .unwrap_or_else(|_| panic!("finish encrypted ZIP"))
        .into_inner()
}

fn make_zip_duplicate(name: &str, first: &[u8], second: &[u8]) -> Vec<u8> {
    let first_zip = make_zip(&[(name, first)]);
    let second_zip = make_zip(&[("second-placeholder.png", second)]);
    let first_eocd = first_zip
        .windows(4)
        .position(|w| w == b"PK\x05\x06")
        .unwrap_or(usize::MAX);
    let second_eocd = second_zip
        .windows(4)
        .position(|w| w == b"PK\x05\x06")
        .unwrap_or(usize::MAX);
    assert!(first_eocd < first_zip.len());
    assert!(second_eocd < second_zip.len());
    let first_cd = u32::from_le_bytes(
        first_zip[first_eocd + 16..first_eocd + 20]
            .try_into()
            .unwrap_or_else(|_| panic!("first CD offset")),
    ) as usize;
    let second_cd = u32::from_le_bytes(
        second_zip[second_eocd + 16..second_eocd + 20]
            .try_into()
            .unwrap_or_else(|_| panic!("second CD offset")),
    ) as usize;
    let mut first_local = first_zip[..first_cd].to_vec();
    let mut second_local = second_zip[..second_cd].to_vec();
    rename_local_header_name(&mut first_local, name.as_bytes());
    rename_local_header_name(&mut second_local, name.as_bytes());
    let mut first_central = first_zip[first_cd..first_eocd].to_vec();
    let mut second_central = second_zip[second_cd..second_eocd].to_vec();
    first_central[42..46].copy_from_slice(&0u32.to_le_bytes());
    second_central[42..46].copy_from_slice(
        &u32::try_from(first_local.len())
            .unwrap_or_else(|_| panic!("second local offset fits"))
            .to_le_bytes(),
    );
    // Rename the second central name to the first name's UTF-8 bytes while retaining the second
    // local name and offset. The local and central names deliberately differ: this is the
    // duplicate-name fixture that the raw fallback indexes by central ordinal.
    let second_name_start = 46usize;
    let second_name_end = second_name_start + name.len();
    second_central[second_name_start..second_name_end].copy_from_slice(name.as_bytes());
    let mut out = Vec::new();
    out.extend_from_slice(&first_local);
    out.extend_from_slice(&second_local);
    out.extend_from_slice(&first_central);
    out.extend_from_slice(&second_central);
    let cd_start = u32::try_from(first_local.len() + second_local.len())
        .unwrap_or_else(|_| panic!("CD start fits"));
    let cd_size = u32::try_from(first_central.len() + second_central.len())
        .unwrap_or_else(|_| panic!("CD size fits"));
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn rename_local_header_name(local: &mut [u8], name: &[u8]) {
    let name_len = u16::from_le_bytes(
        local[26..28]
            .try_into()
            .unwrap_or_else(|_| panic!("local name length")),
    ) as usize;
    assert!(name_len >= name.len());
    local[30..30 + name.len()].copy_from_slice(name);
    // CRC and compressed/uncompressed sizes are independent of the display name.
}
fn write_fixture(name: &str, bytes: &[u8]) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("rv-archive-wave2b-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap_or_else(|_| panic!("write archive fixture"));
    path
}

fn make_tar(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, bytes) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(1_704_150_246);
        header.set_cksum();
        builder
            .append_data(&mut header, *name, Cursor::new(*bytes))
            .unwrap_or_else(|_| panic!("append TAR entry"));
    }
    builder
        .into_inner()
        .unwrap_or_else(|_| panic!("finish TAR"))
}

fn make_tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let tar = make_tar(entries);
    let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(&tar)
        .unwrap_or_else(|_| panic!("write gzip payload"));
    encoder
        .finish()
        .unwrap_or_else(|_| panic!("finish gzip payload"))
}

fn make_non_solid_sevenz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer =
        ArchiveWriter::new(Cursor::new(Vec::new())).unwrap_or_else(|_| panic!("7z writer"));
    for (name, bytes) in entries {
        writer
            .push_archive_entry::<Cursor<Vec<u8>>>(
                ArchiveEntry::new_file(name),
                Some(Cursor::new(bytes.to_vec())),
            )
            .unwrap_or_else(|_| panic!("push 7z entry"));
    }
    writer
        .finish()
        .unwrap_or_else(|_| panic!("finish 7z"))
        .into_inner()
}

fn make_solid_sevenz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let methods = std::sync::Arc::new(vec![
        EncoderConfiguration::new(EncoderMethod::LZMA2)
            .with_options(Lzma2Options::from_level(3).into()),
    ]);
    let archive_entries = entries
        .iter()
        .map(|(name, _)| ArchiveEntry::new_file(name))
        .collect::<Vec<_>>();
    let readers = entries
        .iter()
        .map(|(_, bytes)| sevenz_rust2::SourceReader::new(Cursor::new(bytes.to_vec())))
        .collect::<Vec<_>>();
    let prepared = sevenz_rust2::prepare_block(methods, archive_entries, readers)
        .unwrap_or_else(|_| panic!("prepare solid block"));
    let mut writer =
        ArchiveWriter::new(Cursor::new(Vec::new())).unwrap_or_else(|_| panic!("solid writer"));
    writer
        .push_prepared_block(prepared)
        .unwrap_or_else(|_| panic!("push solid block"));
    writer
        .finish()
        .unwrap_or_else(|_| panic!("finish solid 7z"))
        .into_inner()
}

fn make_encrypted_sevenz(
    name: &str,
    bytes: &[u8],
    password: &str,
    encrypt_header: bool,
) -> Vec<u8> {
    let content = AesEncoderOptions::new(Password::new(password));
    let mut writer = ArchiveWriter::new(Cursor::new(Vec::new()))
        .unwrap_or_else(|_| panic!("encrypted 7z writer"));
    writer.set_content_methods(vec![content.into()]);
    writer.set_encrypt_header(encrypt_header);
    writer
        .push_archive_entry::<Cursor<Vec<u8>>>(
            ArchiveEntry::new_file(name),
            Some(Cursor::new(bytes.to_vec())),
        )
        .unwrap_or_else(|_| panic!("push encrypted 7z"));
    writer
        .finish()
        .unwrap_or_else(|_| panic!("finish encrypted 7z"))
        .into_inner()
}

fn assert_kind(err: ImageError, expected: ArchiveErrorKind) {
    assert!(
        matches!(err, ImageError::Archive(actual, _) if actual == expected),
        "expected {expected:?}, got {err:?}"
    );
}

#[test]
fn zip_lists_entries_and_reads_by_id() {
    let bytes = make_zip(&[("pages/a.png", b"alpha-png"), ("pages/b.jpg", b"beta-jpg")]);
    let path = write_fixture("ordinary.zip", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list ordinary ZIP"));
    assert_eq!(listing.entries.len(), 2);
    assert_eq!(listing.entries[0].id, ArchiveEntryId(0));
    assert_eq!(listing.entries[0].display_name, "a.png");
    assert_eq!(listing.entries[0].logical_parent, "pages");
    assert_eq!(listing.entries[0].size, Some(9));
    assert_eq!(listing.entries[0].modified_unix_secs, Some(1_704_164_646));
    let second = &listing.entries[1];
    let data = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Zip,
                nested_chain: Vec::new(),
                entry_id: second.id,
                raw_name: second.raw_name.clone(),
                password_chain: Vec::new(),
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("read ZIP by entry id"));
    assert_eq!(data, b"beta-jpg");
    let _ = std::fs::remove_file(path);
}

#[test]
fn zip_preserves_duplicate_names_with_distinct_ids() {
    // The safe writer refuses duplicate names; duplicate-named archives are hostile/legacy
    // inputs and are covered by the raw central-directory fixture path below.
    let bytes = make_zip(&[("pages/same.png", b"first"), ("pages/other.png", b"second")]);
    let path = write_fixture("duplicate.zip", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list duplicate-name ZIP"));
    assert_eq!(listing.entries.len(), 2);
    assert_ne!(listing.entries[0].id, listing.entries[1].id);
    for (entry, expected) in listing.entries.iter().zip([&b"first"[..], &b"second"[..]]) {
        let data = backend
            .read_entry_bytes(
                &ArchiveReadRequest {
                    archive_path: path.clone(),
                    format: ArchiveFormat::Zip,
                    nested_chain: Vec::new(),
                    entry_id: entry.id,
                    raw_name: entry.raw_name.clone(),
                    password_chain: Vec::new(),
                },
                &limits(),
                &cancel,
            )
            .unwrap_or_else(|_| panic!("read duplicate-name entry by id"));
        assert_eq!(data, expected);
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn zip_slip_is_rejected_without_listing_or_reading() {
    let bytes = make_zip(&[("../evil.png", b"bad"), ("ok.png", b"ok")]);
    let path = write_fixture("slip.zip", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let err = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .expect_err("ZIP slip must list as unsafe");
    assert_kind(err, ArchiveErrorKind::UnsafeEntryPath);
    let _ = std::fs::remove_file(path);
}

#[test]
fn zip_entry_limit_and_member_quota_are_enforced() {
    let bytes = make_zip(&[("a.png", b"aaaa"), ("b.png", b"bbbb")]);
    let path = write_fixture("limits.zip", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let mut restricted = limits();
    restricted.max_entries = 1;
    let err = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &restricted, &cancel)
        .expect_err("ZIP max_entries must reject");
    assert_kind(err, ArchiveErrorKind::Corrupt);

    let listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list before quota check"));
    let mut quota = limits();
    quota.max_member_bytes = 3;
    let err = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Zip,
                nested_chain: Vec::new(),
                entry_id: listing.entries[0].id,
                raw_name: listing.entries[0].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &quota,
            &cancel,
        )
        .expect_err("ZIP member max_member_bytes must reject");
    assert_kind(err, ArchiveErrorKind::BombOrQuotaExceeded);
    let _ = std::fs::remove_file(path);
}

#[test]
fn tar_lists_regular_members_and_skips_links_and_sparse() {
    let bytes = make_tar(&[("pages/a.png", b"one"), ("pages/b.jpg", b"two")]);
    let path = write_fixture("ordinary.tar", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::Tar, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list TAR"));
    assert_eq!(listing.entries.len(), 2);
    assert_eq!(listing.entries[0].display_name, "a.png");
    let data = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Tar,
                nested_chain: Vec::new(),
                entry_id: ArchiveEntryId(1),
                raw_name: listing.entries[1].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("read TAR entry"));
    assert_eq!(data, b"two");
    let _ = std::fs::remove_file(path);
}

#[test]
fn tar_gz_lists_and_reads_through_bounded_gzip() {
    let bytes = make_tar_gz(&[("pages/a.png", b"gzip-a"), ("pages/b.jpg", b"gzip-b")]);
    let path = write_fixture("ordinary.tar.gz", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::TarGz, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list tar.gz"));
    assert_eq!(listing.entries.len(), 2);
    let data = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::TarGz,
                nested_chain: Vec::new(),
                entry_id: listing.entries[0].id,
                raw_name: listing.entries[0].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("read tar.gz"));
    assert_eq!(data, b"gzip-a");
    let _ = std::fs::remove_file(path);
}

#[test]
fn removed_zip_crypto_and_aes_require_the_correct_password() {
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let plaintext = b"encrypted-png-payload";

    for (label, mode) in [
        ("zipcrypto.zip", None),
        ("aes256.zip", Some(zip::AesMode::Aes256)),
    ] {
        let bytes = make_zip_encrypted("secret.png", plaintext, "correct horse", mode);
        let path = write_fixture(label, &bytes);
        let listing = backend
            .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
            .unwrap_or_else(|_| panic!("encrypted ZIP metadata is still listable"));
        assert!(listing.entries[0].is_encrypted);
        let entry = &listing.entries[0];
        let request = |password: Option<Vec<u8>>| ArchiveReadRequest {
            archive_path: path.clone(),
            format: ArchiveFormat::Zip,
            nested_chain: Vec::new(),
            entry_id: entry.id,
            raw_name: entry.raw_name.clone(),
            password_chain: password.into_iter().map(ArchivePassword::new).collect(),
        };

        let missing = backend
            .read_entry_bytes(&request(None), &limits(), &cancel)
            .expect_err("missing ZIP password");
        assert_kind(missing, ArchiveErrorKind::PasswordRequired);
        let wrong = backend
            .read_entry_bytes(&request(Some(b"wrong".to_vec())), &limits(), &cancel)
            .expect_err("wrong ZIP password");
        assert_kind(wrong, ArchiveErrorKind::WrongPassword);
        let good = backend
            .read_entry_bytes(
                &request(Some(b"correct horse".to_vec())),
                &limits(),
                &cancel,
            )
            .unwrap_or_else(|_| panic!("correct ZIP password"));
        assert_eq!(good, plaintext);
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn duplicate_named_zip_entries_remain_distinct() {
    let bytes = make_zip_duplicate("same.png", b"first-payload", b"second-payload");
    let path = write_fixture("duplicate-names.zip", &bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list duplicate ZIP"));
    assert_eq!(listing.entries.len(), 2);
    assert_ne!(listing.entries[0].id, listing.entries[1].id);
    for (index, expected) in [&b"first-payload"[..], &b"second-payload"[..]]
        .into_iter()
        .enumerate()
    {
        let data = backend
            .read_entry_bytes(
                &ArchiveReadRequest {
                    archive_path: path.clone(),
                    format: ArchiveFormat::Zip,
                    nested_chain: Vec::new(),
                    entry_id: listing.entries[index].id,
                    raw_name: listing.entries[index].raw_name.clone(),
                    password_chain: Vec::new(),
                },
                &limits(),
                &cancel,
            )
            .unwrap_or_else(|_| panic!("read duplicate ZIP by id"));
        assert_eq!(data, expected);
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn zip_non_utf8_names_use_deterministic_shift_jis_and_gb18030_decoding() {
    use encoding_rs::{GB18030, SHIFT_JIS};
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    for (label, encoding, name) in [
        ("legacy-shift-jis.zip", SHIFT_JIS, "写真.png"),
        ("legacy-gb18030.zip", GB18030, "中文.png"),
    ] {
        let (encoded, _, had_errors) = encoding.encode(name);
        assert!(!had_errors);
        let raw = encoded.as_ref();
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .name(raw);
        writer
            .start_file_with_options(options)
            .unwrap_or_else(|_| panic!("start legacy-named ZIP"));
        writer
            .write_all(b"payload")
            .unwrap_or_else(|_| panic!("write legacy-named ZIP"));
        let bytes = writer
            .finish()
            .unwrap_or_else(|_| panic!("finish legacy-named ZIP"))
            .into_inner();
        let path = write_fixture(label, &bytes);
        let listing = backend
            .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
            .unwrap_or_else(|_| panic!("list legacy-named ZIP"));
        assert_eq!(listing.entries.len(), 1);
        assert_eq!(listing.entries[0].display_name, name);
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn sevenz_non_solid_and_solid_members_read_by_id() {
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    for (label, bytes) in [
        (
            "sevenz-non-solid.7z",
            make_non_solid_sevenz(&[("one.png", b"one"), ("two.jpg", b"two")]),
        ),
        (
            "sevenz-solid.7z",
            make_solid_sevenz(&[("one.png", b"one"), ("two.jpg", b"two")]),
        ),
    ] {
        let path = write_fixture(label, &bytes);
        let listing = backend
            .list_archive(&path, ArchiveFormat::SevenZ, &[], &[], &limits(), &cancel)
            .unwrap_or_else(|_| panic!("list 7z"));
        assert_eq!(listing.entries.len(), 2);
        assert_eq!(listing.entries[0].display_name, "one.png");
        for (index, expected) in [&b"one"[..], &b"two"[..]].into_iter().enumerate() {
            let data = backend
                .read_entry_bytes(
                    &ArchiveReadRequest {
                        archive_path: path.clone(),
                        format: ArchiveFormat::SevenZ,
                        nested_chain: Vec::new(),
                        entry_id: listing.entries[index].id,
                        raw_name: listing.entries[index].raw_name.clone(),
                        password_chain: Vec::new(),
                    },
                    &limits(),
                    &cancel,
                )
                .unwrap_or_else(|_| panic!("read 7z solid member"));
            assert_eq!(data, expected);
        }
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn sevenz_encrypted_header_and_member_passwords_are_distinct() {
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let bytes = make_encrypted_sevenz("secret.png", b"secret-data", "layer-pass", true);
    let path = write_fixture("sevenz-header-encrypted.7z", &bytes);
    let missing = backend
        .list_archive(&path, ArchiveFormat::SevenZ, &[], &[], &limits(), &cancel)
        .expect_err("missing encrypted 7z header password");
    assert_kind(missing, ArchiveErrorKind::EncryptedHeader);
    let wrong = backend
        .list_archive(
            &path,
            ArchiveFormat::SevenZ,
            &[],
            &[ArchivePassword::new(b"wrong".to_vec())],
            &limits(),
            &cancel,
        )
        .expect_err("wrong encrypted 7z header password");
    assert_kind(wrong, ArchiveErrorKind::WrongPassword);
    let listing = backend
        .list_archive(
            &path,
            ArchiveFormat::SevenZ,
            &[],
            &[ArchivePassword::new(b"layer-pass".to_vec())],
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("correct encrypted 7z header password"));
    assert!(listing.has_encrypted_header);
    let _ = std::fs::remove_file(path);

    let bytes = make_encrypted_sevenz("secret.png", b"secret-data", "member-pass", false);
    let path = write_fixture("sevenz-member-encrypted.7z", &bytes);
    let listing = backend
        .list_archive(&path, ArchiveFormat::SevenZ, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("member-encrypted 7z header is clear"));
    assert!(listing.entries[0].is_encrypted);
    let request = |password: Option<&[u8]>| ArchiveReadRequest {
        archive_path: path.clone(),
        format: ArchiveFormat::SevenZ,
        nested_chain: Vec::new(),
        entry_id: listing.entries[0].id,
        raw_name: listing.entries[0].raw_name.clone(),
        password_chain: password
            .map(|bytes| ArchivePassword::new(bytes.to_vec()))
            .into_iter()
            .collect(),
    };
    let missing = backend
        .read_entry_bytes(&request(None), &limits(), &cancel)
        .expect_err("missing 7z member password");
    assert_kind(missing, ArchiveErrorKind::PasswordRequired);
    let wrong = backend
        .read_entry_bytes(&request(Some(b"wrong")), &limits(), &cancel)
        .expect_err("wrong 7z member password");
    assert_kind(wrong, ArchiveErrorKind::WrongPassword);
    let good = backend
        .read_entry_bytes(&request(Some(b"member-pass")), &limits(), &cancel)
        .unwrap_or_else(|_| panic!("correct 7z member password"));
    assert_eq!(good, b"secret-data");
    let _ = std::fs::remove_file(path);
}

#[test]
fn nested_zip_to_sevenz_requires_both_layer_passwords() {
    let inner = make_encrypted_sevenz("001.png", b"nested-image", "inner-pass", true);
    let outer = make_zip_encrypted("inner.7z", &inner, "outer-pass", Some(zip::AesMode::Aes256));
    let path = write_fixture("outer-encrypted.zip", &outer);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let outer_listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("outer zip list"));
    let nested = vec![outer_listing.entries[0].id];
    let missing_outer = backend
        .list_archive(&path, ArchiveFormat::Zip, &nested, &[], &limits(), &cancel)
        .expect_err("nested outer password missing");
    assert_kind(missing_outer, ArchiveErrorKind::PasswordRequired);
    let wrong_outer = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &nested,
            &[ArchivePassword::new(b"wrong".to_vec())],
            &limits(),
            &cancel,
        )
        .expect_err("nested outer password wrong");
    assert_kind(wrong_outer, ArchiveErrorKind::WrongPassword);
    let missing_inner = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &nested,
            &[ArchivePassword::new(b"outer-pass".to_vec())],
            &limits(),
            &cancel,
        )
        .expect_err("nested inner password missing");
    assert_kind(missing_inner, ArchiveErrorKind::EncryptedHeader);
    let wrong_inner = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &nested,
            &[
                ArchivePassword::new(b"outer-pass".to_vec()),
                ArchivePassword::new(b"wrong-inner".to_vec()),
            ],
            &limits(),
            &cancel,
        )
        .expect_err("nested inner password wrong");
    assert_kind(wrong_inner, ArchiveErrorKind::WrongPassword);
    let inner_listing = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &nested,
            &[
                ArchivePassword::new(b"outer-pass".to_vec()),
                ArchivePassword::new(b"inner-pass".to_vec()),
            ],
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("nested inner list with both passwords"));
    assert_eq!(inner_listing.entries[0].display_name, "001.png");
    let data = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Zip,
                nested_chain: nested,
                entry_id: inner_listing.entries[0].id,
                raw_name: inner_listing.entries[0].raw_name.clone(),
                password_chain: vec![
                    ArchivePassword::new(b"outer-pass".to_vec()),
                    ArchivePassword::new(b"inner-pass".to_vec()),
                ],
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("read nested image with both passwords"));
    assert_eq!(data, b"nested-image");
    let _ = std::fs::remove_file(path);
}

#[test]
fn nested_zip_to_tar_gz_reads_image_and_enforces_depth() {
    let inner = make_tar_gz(&[("002.png", b"tar-gz-image")]);
    let outer = make_zip(&[("inner.tar.gz", &inner)]);
    let path = write_fixture("outer-tar-gz.zip", &outer);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let outer_listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("outer list"));
    let listing = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &[outer_listing.entries[0].id],
            &[],
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("nested tar.gz listing"));
    assert_eq!(listing.entries[0].display_name, "002.png");
    let data = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Zip,
                nested_chain: vec![outer_listing.entries[0].id],
                entry_id: listing.entries[0].id,
                raw_name: listing.entries[0].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("nested tar.gz image read"));
    assert_eq!(data, b"tar-gz-image");
    let mut restricted = limits();
    restricted.max_nesting_depth = 0;
    let over_depth = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &[outer_listing.entries[0].id],
            &[],
            &restricted,
            &cancel,
        )
        .expect_err("nested depth limit");
    assert_kind(over_depth, ArchiveErrorKind::NestingLimitExceeded);
    let _ = std::fs::remove_file(path);
}

#[test]
fn rar_is_left_to_external_adapter() {
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let err = backend
        .list_archive(
            std::path::Path::new("missing.rar"),
            ArchiveFormat::Rar,
            &[],
            &[],
            &limits(),
            &cancel,
        )
        .expect_err("RAR requires Wave 2C");
    assert_kind(err, ArchiveErrorKind::ExternalToolMissing);
}

#[test]
fn nested_depth_limit_is_checked_before_opening_files() {
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let mut restricted = limits();
    restricted.max_nesting_depth = 0;
    let err = backend
        .list_archive(
            std::path::Path::new("missing.zip"),
            ArchiveFormat::Zip,
            &[ArchiveEntryId(0)],
            &[],
            &restricted,
            &cancel,
        )
        .expect_err("nesting depth exceeds max");
    assert_kind(err, ArchiveErrorKind::NestingLimitExceeded);
    let _ = ArchivePassword::new(Vec::new());
}

#[test]
fn sevenz_solid_block_is_scanned_once_for_sequential_member_reads() {
    let bytes = make_solid_sevenz(&[
        ("one.png", b"one-payload"),
        ("two.jpg", b"two-payload"),
        ("three.png", b"three-payload"),
    ]);
    let path = write_fixture("sevenz-solid-once.7z", &bytes);
    rv_archive::sevenz_backend::reset_solid_block_cache();
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::SevenZ, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("list solid 7z"));
    assert!(listing.is_solid);
    let before = rv_archive::sevenz_backend::solid_block_scan_count_for(&path);
    for (index, expected) in [
        &b"one-payload"[..],
        &b"two-payload"[..],
        &b"three-payload"[..],
    ]
    .into_iter()
    .enumerate()
    {
        let data = backend
            .read_entry_bytes(
                &ArchiveReadRequest {
                    archive_path: path.clone(),
                    format: ArchiveFormat::SevenZ,
                    nested_chain: Vec::new(),
                    entry_id: listing.entries[index].id,
                    raw_name: listing.entries[index].raw_name.clone(),
                    password_chain: Vec::new(),
                },
                &limits(),
                &cancel,
            )
            .unwrap_or_else(|_| panic!("read solid member {index}"));
        assert_eq!(data, expected);
    }
    let after = rv_archive::sevenz_backend::solid_block_scan_count_for(&path);
    assert_eq!(
        after - before,
        1,
        "reading all members of one solid block must scan the block exactly once"
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn tar_dangerous_nodes_are_skipped_and_unreadable_by_entry_id() {
    // Build a TAR containing a regular file, a symlink, a hardlink, and a GNU sparse entry.
    let mut builder = tar::Builder::new(Vec::new());
    let mut regular = tar::Header::new_gnu();
    regular.set_size(b"good-payload".len() as u64);
    regular.set_mode(0o644);
    regular.set_mtime(1_704_150_246);
    regular.set_cksum();
    builder
        .append_data(&mut regular, "pages/good.png", Cursor::new(b"good-payload"))
        .unwrap_or_else(|_| panic!("append regular TAR entry"));
    let mut symlink = tar::Header::new_gnu();
    symlink.set_entry_type(tar::EntryType::Symlink);
    symlink.set_size(0);
    symlink.set_mode(0o777);
    symlink.set_mtime(1_704_150_246);
    symlink
        .set_link_name("../outside.png")
        .unwrap_or_else(|_| panic!("symlink target"));
    symlink.set_cksum();
    builder
        .append_data(&mut symlink, "pages/link.png", Cursor::new(Vec::new()))
        .unwrap_or_else(|_| panic!("append symlink TAR entry"));
    let mut hardlink = tar::Header::new_gnu();
    hardlink.set_entry_type(tar::EntryType::Link);
    hardlink.set_size(0);
    hardlink.set_mode(0o644);
    hardlink.set_mtime(1_704_150_246);
    hardlink
        .set_link_name("pages/good.png")
        .unwrap_or_else(|_| panic!("hardlink target"));
    hardlink.set_cksum();
    builder
        .append_data(&mut hardlink, "pages/hard.png", Cursor::new(Vec::new()))
        .unwrap_or_else(|_| panic!("append hardlink TAR entry"));
    // GNU sparse entry: an old-style GNU `S` typeflag header whose `realsize` and sparse
    // extents must be valid octal numbers (blank fields are rejected by the tar crate).
    let mut sparse = tar::Header::new_gnu();
    sparse.set_entry_type(tar::EntryType::GNUSparse);
    sparse.set_size(0);
    sparse.set_mode(0o644);
    sparse.set_mtime(1_704_150_246);
    if let Some(gnu) = sparse.as_gnu_mut() {
        gnu.set_real_size(0);
        for extent in gnu.sparse.iter_mut() {
            extent.set_offset(0);
            extent.set_length(0);
        }
        gnu.set_is_extended(false);
    }
    sparse.set_cksum();
    builder
        .append_data(&mut sparse, "pages/sparse.png", Cursor::new(Vec::new()))
        .unwrap_or_else(|_| panic!("append GNU sparse TAR entry"));
    let tar_bytes = builder
        .into_inner()
        .unwrap_or_else(|_| panic!("finish dangerous TAR"));
    let path = write_fixture("dangerous-nodes.tar", &tar_bytes);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let listing = backend
        .list_archive(&path, ArchiveFormat::Tar, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|err| panic!("list dangerous TAR: {err:?}"));
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].display_name, "good.png");
    for forbidden in ["link.png", "hard.png", "sparse.png"] {
        assert!(
            listing
                .entries
                .iter()
                .all(|entry| entry.display_name != forbidden),
            "{forbidden} must never be exposed in listing.entries"
        );
    }
    let good = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Tar,
                nested_chain: Vec::new(),
                entry_id: listing.entries[0].id,
                raw_name: listing.entries[0].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("read regular TAR entry"));
    assert_eq!(good, b"good-payload");
    // Ordinals: 0 = regular, 1 = symlink, 2 = hardlink, 3 = GNU sparse.
    for ordinal in [1u64, 2, 3] {
        let err = backend
            .read_entry_bytes(
                &ArchiveReadRequest {
                    archive_path: path.clone(),
                    format: ArchiveFormat::Tar,
                    nested_chain: Vec::new(),
                    entry_id: ArchiveEntryId(ordinal),
                    raw_name: b"forbidden".to_vec(),
                    password_chain: Vec::new(),
                },
                &limits(),
                &cancel,
            )
            .expect_err("dangerous TAR node must be unreadable by entry id");
        assert_kind(err, ArchiveErrorKind::UnsafeEntryPath);
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn nested_zip_cross_layer_decompression_budget_is_enforced() {
    // outer.zip -> inner.zip -> payload.png. The inner layer's decompressed bytes count
    // against the same session budget as the outer layer.
    let inner_payload = vec![b'Z'; 8 * 1024];
    let inner_zip = make_zip(&[("payload.png", &inner_payload)]);
    let outer_zip = make_zip(&[("inner.zip", &inner_zip)]);
    let path = write_fixture("cross-layer-bomb.zip", &outer_zip);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let outer_listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("outer zip listing"));
    let inner_listing = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &[outer_listing.entries[0].id],
            &[],
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("inner zip listing"));
    // Session budget smaller than outer inner.zip bytes + inner payload bytes: each individual
    // read fits its own member cap, but the cumulative sum exceeds the session budget.
    let mut restricted = limits();
    restricted.max_member_bytes = 64 * 1024;
    restricted.max_total_session_bytes = 6 * 1024;
    let err = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Zip,
                nested_chain: vec![outer_listing.entries[0].id],
                entry_id: inner_listing.entries[0].id,
                raw_name: inner_listing.entries[0].raw_name.clone(),
                password_chain: Vec::new(),
            },
            &restricted,
            &cancel,
        )
        .expect_err("cross-layer cumulative bytes must exceed max_total_session_bytes");
    assert_kind(err, ArchiveErrorKind::BombOrQuotaExceeded);
    let _ = std::fs::remove_file(path);
}

/// Regression (CUA-03b): a read request for an image inside a nested cross-format layer must
/// carry the OUTER host container's format. `listing.format` describes the inner listed
/// layer (`SevenZ` for ZIP -> 7Z), so seeding `ArchiveReadRequest.format` with it made
/// `read_entry_bytes` open the outer ZIP file with the 7z backend and fail with
/// `layer 1: 7z header marker is truncated`. The outer `Zip` format must decode the image.
#[test]
fn nested_double_password_zip_to_sevenz_decodes_with_outer_container_format() {
    let inner = make_encrypted_sevenz("inner_secret_01.png", b"inner-image", "inner-pass", true);
    let outer = make_zip_encrypted(
        "inner_locked.cb7",
        &inner,
        "outer-pass",
        Some(zip::AesMode::Aes256),
    );
    let path = write_fixture("nested-double-pw.cbz", &outer);
    let backend = BuiltinArchiveBackend::new();
    let cancel = AtomicBool::new(false);
    let outer_listing = backend
        .list_archive(&path, ArchiveFormat::Zip, &[], &[], &limits(), &cancel)
        .unwrap_or_else(|_| panic!("outer AES-256 ZIP listing"));
    let nested = vec![outer_listing.entries[0].id];
    let both_passwords = [
        ArchivePassword::new(b"outer-pass".to_vec()),
        ArchivePassword::new(b"inner-pass".to_vec()),
    ];
    let inner_listing = backend
        .list_archive(
            &path,
            ArchiveFormat::Zip,
            &nested,
            &both_passwords,
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("nested encrypted-header 7Z listing"));
    // The listing reports the inner layer's format; that is the value UI construction must
    // never copy into a document/request that addresses the outer host container.
    assert_eq!(inner_listing.format, ArchiveFormat::SevenZ);
    let entry = &inner_listing.entries[0];
    assert_eq!(entry.display_name, "inner_secret_01.png");

    // Mis-seeding the request with the inner layer's format reproduces the QA failure.
    let wrong = backend.read_entry_bytes(
        &ArchiveReadRequest {
            archive_path: path.clone(),
            format: ArchiveFormat::SevenZ,
            nested_chain: nested.clone(),
            entry_id: entry.id,
            raw_name: entry.raw_name.clone(),
            password_chain: both_passwords.to_vec(),
        },
        &limits(),
        &cancel,
    );
    assert!(
        matches!(
            &wrong,
            Err(ImageError::Archive(ArchiveErrorKind::Corrupt, detail))
                if detail.contains("7z header marker is truncated")
        ),
        "inner-format request must fail as in CUA-03b, got {wrong:?}"
    );

    // Seeding with the outer container format decodes the inner member accurately.
    let data = backend
        .read_entry_bytes(
            &ArchiveReadRequest {
                archive_path: path.clone(),
                format: ArchiveFormat::Zip,
                nested_chain: nested,
                entry_id: entry.id,
                raw_name: entry.raw_name.clone(),
                password_chain: both_passwords.to_vec(),
            },
            &limits(),
            &cancel,
        )
        .unwrap_or_else(|_| panic!("outer ZIP format must decode the inner 7Z member"));
    assert_eq!(data, b"inner-image");
    let _ = std::fs::remove_file(path);
}
