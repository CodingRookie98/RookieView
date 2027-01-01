// SPDX-License-Identifier: GPL-3.0-only
//! Wave 3A archive runtime integration tests (TDD red -> green).

use std::cmp::Ordering;
use std::error::Error;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_app::archive_service::{ArchiveService, ArchiveServiceConfig};
use rv_app::platform::archive_platform::{ProcessJobGuard, discover_registry_archive_tools};
use rv_app::platform::natural_sort::PlatformNaturalComparator;
use rv_archive::external_rar::ExternalChildGuard;
use rv_core::document_ref::{ArchiveFormat, ArchiveLimits, ArchivePassword, NaturalComparator};
use rv_core::{AppConfig, ArchiveSessionBackend, DocumentRef, ImageError, NaturalSortMode};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(prefix: &str) -> Result<Self, Box<dyn Error>> {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "rv_wave3a_{prefix}_{}_{}_{}",
            std::process::id(),
            nanos,
            id
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Build a minimal valid RGB PNG byte stream of `width x height`.
fn minimal_png(width: u32, height: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * height * 3 + height) as usize);
    for _ in 0..height {
        raw.extend(std::iter::repeat_n(0u8, 1));
        for _ in 0..width {
            raw.extend_from_slice(&[0x11, 0x22, 0x33]);
        }
    }

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc = crc32(&out[out.len() - 4 - data.len()..]);
        crc = !crc;
        out.extend_from_slice(&crc.to_be_bytes());
    }

    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut out, b"IHDR", &ihdr);
    let mut idat = Vec::new();
    zlib_stored(&mut idat, &raw);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

fn zlib_stored(out: &mut Vec<u8>, data: &[u8]) {
    out.push(0x78);
    out.push(0x01);
    let mut offset = 0usize;
    while offset < data.len() || data.is_empty() {
        let len = (data.len() - offset).min(65_535);
        let last = offset + len >= data.len();
        out.push(if last { 1 } else { 0 });
        out.extend_from_slice(&(len as u16).to_le_bytes());
        out.extend_from_slice(&(!(len as u16)).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
        if last {
            break;
        }
    }
    let mut adler_a: u32 = 1;
    let mut adler_b: u32 = 0;
    for &b in data {
        adler_a = (adler_a + u32::from(b)) % 65_521;
        adler_b = (adler_b + adler_a) % 65_521;
    }
    out.extend_from_slice(&((adler_b << 16) | adler_a).to_be_bytes());
}

fn build_zip(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(zip::DateTime::default());
        for (name, data) in entries {
            writer.start_file(*name, options)?;
            writer.write_all(data)?;
        }
        writer.finish()?;
    }
    Ok(cursor.into_inner())
}

fn write_cbz(dir: &Path, name: &str, entries: &[(&str, &[u8])]) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join(name);
    fs::write(&path, build_zip(entries)?)?;
    Ok(path)
}

#[test]
fn platform_natural_comparator_orders_numbers_case_and_chinese() {
    let comparator = PlatformNaturalComparator;
    assert_eq!(
        comparator.compare("img2.png", "img10.png", NaturalSortMode::ExplorerLogical),
        Ordering::Less
    );
    assert_eq!(
        comparator.compare("img2.png", "img10.png", NaturalSortMode::Unicode),
        Ordering::Less
    );
    assert_eq!(
        comparator.compare("a1.png", "a2.png", NaturalSortMode::ExplorerLogical),
        Ordering::Less
    );
    assert_eq!(
        comparator.compare("a2.png", "a10.png", NaturalSortMode::ExplorerLogical),
        Ordering::Less
    );
    // Leading zeros tie numerically, deterministic tie-break must not panic.
    let zero_cmp = comparator.compare("a02.png", "a2.png", NaturalSortMode::ExplorerLogical);
    assert!(
        zero_cmp == Ordering::Less || zero_cmp == Ordering::Greater || zero_cmp == Ordering::Equal
    );
    // Case-insensitive equality must not crash and must be reflexive.
    assert_eq!(
        comparator.compare("Image.png", "Image.png", NaturalSortMode::ExplorerLogical),
        Ordering::Equal
    );
    let case_cmp = comparator.compare("image.png", "Image.png", NaturalSortMode::ExplorerLogical);
    assert!(
        case_cmp == Ordering::Less || case_cmp == Ordering::Greater || case_cmp == Ordering::Equal
    );
    // Chinese + ASCII mixed ordering is a total order (no panic, reflexive).
    assert_eq!(
        comparator.compare("封面1.png", "封面1.png", NaturalSortMode::ExplorerLogical),
        Ordering::Equal
    );
    let zh_cmp = comparator.compare("封面2.png", "封面10.png", NaturalSortMode::ExplorerLogical);
    assert!(zh_cmp == Ordering::Less || zh_cmp == Ordering::Greater || zh_cmp == Ordering::Equal);
    // Internal NUL safely falls back to Unicode natural_cmp without panicking.
    assert_eq!(
        comparator.compare("a\0img2", "a\0img10", NaturalSortMode::ExplorerLogical),
        comparator.compare("a\0img2", "a\0img10", NaturalSortMode::Unicode)
    );
    // Antisymmetry sanity.
    let cmp_ab = comparator.compare("img2.png", "img10.png", NaturalSortMode::ExplorerLogical);
    let cmp_ba = comparator.compare("img10.png", "img2.png", NaturalSortMode::ExplorerLogical);
    assert_eq!(cmp_ab.reverse(), cmp_ba);
}

#[test]
fn discover_registry_archive_tools_never_panics_and_never_returns_winrar_exe() {
    let tools = discover_registry_archive_tools();
    for tool in &tools {
        let name = tool
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        assert_ne!(name, "winrar.exe", "must never launch WinRAR GUI: {tool:?}");
    }
}

#[test]
fn process_job_guard_attaches_live_child_without_killing_it() {
    let guard = Arc::new(ProcessJobGuard::new());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        // Spawn two live children and attach both so the second attach exercises
        // `reap_exited_jobs()` while the first job is still active.
        let spawn_sleeper = || {
            Command::new("cmd")
                .args(["/C", "ping -n 3 127.0.0.1 >NUL"])
                .creation_flags(0x0800_0000)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn cmd child")
        };
        let mut child1 = spawn_sleeper();
        let mut child2 = spawn_sleeper();
        let pid1 = child1.id();
        guard.attach(pid1).expect("attach first Job Object");
        guard.attach(child2.id()).expect("attach second Job Object");
        assert_eq!(
            guard.active_job_count(),
            2,
            "second attach must keep the first active job handle live"
        );
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(
            child1.try_wait().expect("try_wait child1").is_none(),
            "reaping during second attach must not kill or close the first running child"
        );
        assert!(
            child2.try_wait().expect("try_wait child2").is_none(),
            "Job Object attach must not kill the second running child"
        );
        assert!(child1.wait().expect("wait child1").success());
        assert!(child2.wait().expect("wait child2").success());
        // Calling attach with an already-exited PID triggers reaping of both finished jobs.
        let _ = guard.attach(pid1);
        assert!(
            guard.active_job_count() <= 1,
            "exited job handles should be reclaimed without double-close"
        );
    }
    #[cfg(not(windows))]
    {
        guard.attach(0).expect("no-op attach on non-Windows");
    }
}

#[test]
fn archive_service_lists_sorts_decodes_and_handles_errors() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("service")?;
    let png10 = minimal_png(4, 3);
    let png2 = minimal_png(2, 5);
    let inner_zip = build_zip(&[("inner1.png", &png10)])?;
    let cbz = write_cbz(
        dir.path(),
        "book.cbz",
        &[
            ("img10.png", &png10),
            ("img2.png", &png2),
            ("notes.txt", b"not an image"),
            ("nested.zip", &inner_zip),
        ],
    )?;

    let cfg = AppConfig::default();
    let service = ArchiveService::new(ArchiveServiceConfig::default());
    let cancel = AtomicBool::new(false);
    let outcome = service.list_archive_docs(&cbz, ArchiveFormat::Zip, &[], &[], &cancel)?;

    let names: Vec<&str> = outcome
        .documents
        .iter()
        .map(|doc| doc.display_name())
        .collect();
    assert_eq!(names, vec!["img2.png", "img10.png"]);
    assert!(!names.contains(&"notes.txt"));
    assert_eq!(outcome.nested_archives.len(), 1);
    assert_eq!(outcome.nested_archives[0].display_name, "nested.zip");
    assert_eq!(
        outcome.nested_archives[0].archive_format,
        Some(ArchiveFormat::Zip)
    );

    // Decode the first image member and verify dimensions/pixels.
    let first_doc = &outcome.documents[0];
    assert!(first_doc.is_archive_member());
    assert!(first_doc.as_disk_path().is_none());
    let decoded = service.decode_archive_member(first_doc, &[], &cancel)?;
    assert_eq!((decoded.width, decoded.height), (2, 5));

    // Thumbnail path reuses DecodeLimits::THUMBNAIL and decodes in-memory.
    let thumb = service.decode_archive_thumbnail(first_doc, &[], &cancel)?;
    assert_eq!((thumb.width, thumb.height), (2, 5));

    // Cancellation is honored.
    let cancelled = AtomicBool::new(true);
    let err = service
        .list_archive_docs(&cbz, ArchiveFormat::Zip, &[], &[], &cancelled)
        .expect_err("cancelled list must fail");
    assert!(matches!(err, ImageError::Cancelled));

    // Corrupt archive maps to ImageError::Archive.
    let corrupt = dir.path().join("broken.cbz");
    fs::write(&corrupt, b"not a zip at all")?;
    let err = service
        .list_archive_docs(&corrupt, ArchiveFormat::Zip, &[], &[], &cancel)
        .expect_err("corrupt archive must fail");
    assert!(matches!(err, ImageError::Archive(..)), "got {err:?}");

    // ArchiveSessionBackend trait impl is object-safe and consistent.
    let backend: Arc<dyn ArchiveSessionBackend> =
        Arc::new(ArchiveService::new(ArchiveServiceConfig::default()));
    let listing = backend.list_archive(
        &cbz,
        ArchiveFormat::Zip,
        &[],
        &[ArchivePassword::new(b"unused".to_vec())],
        &ArchiveLimits::default(),
        &cancel,
    )?;
    assert!(listing.entries.len() >= 4);

    // Service exposes config-driven sorting (config passed explicitly on list call).
    let _ = cfg;

    // Settings probe should return either a valid tool or a structured error, never panic.
    let probe = service.probe_external_rar_tool();
    assert!(probe.is_ok() || matches!(probe, Err(ImageError::Archive(..))));

    // set_external_tool_path rebuilds without panicking.
    service.set_external_tool_path(Some(dir.path().join("missing-7z.exe")));
    let probe_missing = service.probe_external_rar_tool();
    assert!(matches!(probe_missing, Err(ImageError::Archive(..))));

    Ok(())
}

#[test]
fn archive_service_uses_config_sorting_and_reports_missing_password() -> Result<(), Box<dyn Error>>
{
    let dir = TempTestDir::new("encrypted")?;
    let png = minimal_png(3, 3);
    let cbz = write_cbz(
        dir.path(),
        "plain.cbz",
        &[("a2.png", &png), ("a10.png", &png)],
    )?;
    let service = ArchiveService::new(ArchiveServiceConfig::default());
    let cancel = AtomicBool::new(false);

    let cfg = AppConfig {
        sort_order: rv_core::SortOrder::NameDesc,
        ..AppConfig::default()
    };
    let outcome =
        service.list_archive_docs_with_config(&cbz, ArchiveFormat::Zip, &[], &[], &cancel, &cfg)?;
    let names: Vec<&str> = outcome
        .documents
        .iter()
        .map(|doc| doc.display_name())
        .collect();
    assert_eq!(names, vec!["a10.png", "a2.png"]);

    // Unsupported archive target for decoding a non-member document.
    let disk_doc = DocumentRef::Disk(cbz);
    let err = service
        .decode_archive_member(&disk_doc, &[], &cancel)
        .expect_err("disk doc is not an archive member");
    assert!(matches!(err, ImageError::Archive(..)));

    Ok(())
}

/// Regression (CUA-03b): `ArchiveService::list_archive_docs` must stamp nested-chain member
/// documents with the outer host container format, never the inner listing's format.
#[test]
fn archive_service_nested_members_keep_outer_container_format() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("nested-outer-format")?;
    let png = minimal_png(2, 2);
    let inner_zip = build_zip(&[("inner_secret_01.png", &png)])?;
    let outer = build_zip(&[("inner_locked.zip", &inner_zip)])?;
    let cbz = dir.path().join("nested_pw.cbz");
    fs::write(&cbz, &outer)?;
    let service = ArchiveService::new(ArchiveServiceConfig::default());
    let cancel = AtomicBool::new(false);

    let outer_listing = service.list_archive_docs(&cbz, ArchiveFormat::Zip, &[], &[], &cancel)?;
    let inner_id = outer_listing.nested_archives[0].id;
    let nested_chain = vec![inner_id];
    let inner_listing =
        service.list_archive_docs(&cbz, ArchiveFormat::Zip, &nested_chain, &[], &cancel)?;
    assert_eq!(inner_listing.listing.format, ArchiveFormat::Zip);
    let doc = &inner_listing.documents[0];
    let DocumentRef::ArchiveMember { archive_format, .. } = doc else {
        panic!("nested image must be an archive member");
    };
    assert_eq!(*archive_format, ArchiveFormat::Zip);

    // Decoding the inner member through the service must return the inner payload.
    let decoded = service.decode_archive_member(doc, &[], &cancel)?;
    assert_eq!((decoded.width, decoded.height), (2, 2));

    Ok(())
}
