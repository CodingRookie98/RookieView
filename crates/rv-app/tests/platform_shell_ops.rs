// SPDX-License-Identifier: GPL-3.0-only
//! Platform shell/file operation contracts migrated from rv-ui: exclusive copy permission
//! preservation, read-only cleanup, non-overwriting move, concurrency, and sibling discovery.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_app::platform::shell_ops::{
    MoveFileError, copy_file_exclusive, copy_file_to_dir, find_sibling_image_folder,
    move_file_without_overwrite, remove_readonly_tolerant,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "rookieview-platform-shell-ops-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap_or_else(|err| panic!("create temp dir: {err}"));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn set_readonly(path: &Path, readonly: bool) {
    let mut permissions = fs::metadata(path)
        .unwrap_or_else(|err| panic!("metadata: {err}"))
        .permissions();
    permissions.set_readonly(readonly);
    fs::set_permissions(path, permissions).unwrap_or_else(|err| panic!("set readonly: {err}"));
}

#[test]
fn copy_file_exclusive_preserves_read_only_attribute_and_contents() {
    let dir = TempDir::new("readonly");
    let src = dir.path().join("src.bin");
    let target = dir.path().join("dest.bin");
    fs::write(&src, b"payload").expect("write src");
    set_readonly(&src, true);

    copy_file_exclusive(&src, &target).expect("copy");
    assert_eq!(fs::read(&target).expect("read target"), b"payload");
    assert!(
        fs::metadata(&target)
            .expect("target meta")
            .permissions()
            .readonly(),
        "copied file must retain the source read-only attribute"
    );

    remove_readonly_tolerant(&target).expect("cleanup target");
    remove_readonly_tolerant(&src).expect("cleanup src");
}

#[test]
fn copy_file_exclusive_keeps_writable_source_writable() {
    let dir = TempDir::new("writable");
    let src = dir.path().join("src.bin");
    let target = dir.path().join("dest.bin");
    fs::write(&src, b"payload").expect("write src");

    copy_file_exclusive(&src, &target).expect("copy");
    assert!(
        !fs::metadata(&target)
            .expect("target meta")
            .permissions()
            .readonly(),
        "copied file must stay writable when the source is writable"
    );
}

#[test]
fn copy_file_exclusive_creates_new_target_and_preserves_source() {
    let dir = TempDir::new("copy-ok");
    let src = dir.path().join("src.png");
    let target = dir.path().join("target.png");
    fs::write(&src, b"payload").expect("write src");
    copy_file_exclusive(&src, &target).expect("exclusive copy should succeed");
    assert_eq!(fs::read(&src).expect("read src"), b"payload");
    assert_eq!(fs::read(&target).expect("read target"), b"payload");
}

#[test]
fn copy_file_exclusive_refuses_existing_target_without_overwrite() {
    let dir = TempDir::new("copy-exists");
    let src = dir.path().join("src.png");
    let target = dir.path().join("target.png");
    fs::write(&src, b"source-payload").expect("write src");
    fs::write(&target, b"existing-payload").expect("write target");
    let err = copy_file_exclusive(&src, &target).expect_err("existing target must be refused");
    assert!(
        matches!(err, MoveFileError::TargetExists(ref path) if path == &target),
        "unexpected error: {err:?}"
    );
    assert_eq!(fs::read(&src).expect("read src"), b"source-payload");
    assert_eq!(fs::read(&target).expect("read target"), b"existing-payload");
}

#[test]
fn copy_file_exclusive_missing_source_does_not_create_target() {
    let dir = TempDir::new("copy-missing");
    let src = dir.path().join("missing.png");
    let target = dir.path().join("target.png");
    let err = copy_file_exclusive(&src, &target).expect_err("missing source must fail");
    assert!(
        matches!(err, MoveFileError::Io { .. }),
        "unexpected error: {err:?}"
    );
    assert!(!target.exists(), "failed copy must not leave a target file");
}

#[test]
fn remove_readonly_tolerant_clears_read_only_source_attribute_and_deletes_it() {
    let dir = TempDir::new("readonly-cleanup");
    let src = dir.path().join("readonly-source.png");
    fs::write(&src, b"payload").expect("write src");
    set_readonly(&src, true);
    assert!(
        fs::metadata(&src)
            .expect("src meta")
            .permissions()
            .readonly()
    );

    remove_readonly_tolerant(&src).expect("read-only source must be cleanup-tolerant");
    assert!(
        !src.exists(),
        "read-only source must be removed after cleanup"
    );
}

#[test]
fn copy_file_to_dir_creates_missing_destination_and_returns_target() {
    let dir = TempDir::new("copy-to-dir");
    let src = dir.path().join("photo.png");
    let dest_dir = dir.path().join("nested").join("dest");
    fs::write(&src, b"payload-bytes").expect("write src");

    let copied = copy_file_to_dir(&src, &dest_dir).expect("copy to dir should succeed");
    assert_eq!(copied, dest_dir.join("photo.png"));
    assert!(
        dest_dir.is_dir(),
        "destination directory must be auto-created"
    );
    assert_eq!(fs::read(&copied).expect("read copied"), b"payload-bytes");
    assert_eq!(fs::read(&src).expect("read src"), b"payload-bytes");
}

#[test]
fn find_sibling_image_folder_walks_natural_order_and_skips_empty_dirs() {
    let dir = TempDir::new("siblings");
    let album_a = dir.path().join("album-2");
    let album_b = dir.path().join("album-10");
    let empty = dir.path().join("album-11");
    fs::create_dir_all(&album_a).expect("create album-2");
    fs::create_dir_all(&album_b).expect("create album-10");
    fs::create_dir_all(&empty).expect("create album-11");
    let current = album_a.join("current.png");
    fs::write(&current, b"png").expect("write current");
    fs::write(album_b.join("other.png"), b"png").expect("write sibling image");

    assert_eq!(
        find_sibling_image_folder(&current, true),
        Some(album_b.clone()),
        "natural sort must walk album-2 -> album-10 and skip the empty album-11"
    );
    assert_eq!(find_sibling_image_folder(&current, false), None);
    let from_b = album_b.join("other.png");
    assert_eq!(find_sibling_image_folder(&from_b, false), Some(album_a));
    assert_eq!(
        find_sibling_image_folder(&from_b, true),
        None,
        "empty sibling directories must be skipped"
    );
}

#[test]
fn move_file_without_overwrite_moves_successfully_and_creates_destination() {
    let dir = TempDir::new("move-success");
    let src_dir = dir.path().join("src");
    let dest_dir = dir.path().join("nested").join("dest");
    fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
    let src = src_dir.join("photo.png");
    fs::write(&src, b"payload-bytes").unwrap_or_else(|err| panic!("write src: {err}"));

    let moved = move_file_without_overwrite(&src, &dest_dir)
        .unwrap_or_else(|err| panic!("move should succeed: {err}"));
    assert_eq!(moved, dest_dir.join("photo.png"));
    assert!(
        !src.exists(),
        "source must disappear after a successful move"
    );
    assert_eq!(
        fs::read(&moved).unwrap_or_else(|err| panic!("read moved: {err}")),
        b"payload-bytes"
    );
    assert!(
        dest_dir.is_dir(),
        "destination directory must be auto-created"
    );
}

#[test]
fn move_file_without_overwrite_refuses_existing_target_and_preserves_source() {
    let dir = TempDir::new("move-exists");
    let src_dir = dir.path().join("src");
    let dest_dir = dir.path().join("dest");
    fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
    fs::create_dir_all(&dest_dir).unwrap_or_else(|err| panic!("create dest dir: {err}"));
    let src = src_dir.join("photo.png");
    let existing = dest_dir.join("photo.png");
    fs::write(&src, b"source-content").unwrap_or_else(|err| panic!("write src: {err}"));
    fs::write(&existing, b"existing-content").unwrap_or_else(|err| panic!("write existing: {err}"));

    let err = match move_file_without_overwrite(&src, &dest_dir) {
        Ok(path) => panic!("expected target-exists error, got {path:?}"),
        Err(err) => err,
    };
    assert!(
        matches!(err, MoveFileError::TargetExists(_)),
        "unexpected error: {err:?}"
    );
    assert!(
        err.to_string().to_lowercase().contains("exists"),
        "error should explain collision: {err}"
    );
    assert!(
        src.exists(),
        "source must be preserved when destination exists"
    );
    assert_eq!(
        fs::read(&src).unwrap_or_else(|err| panic!("read src: {err}")),
        b"source-content"
    );
    assert_eq!(
        fs::read(&existing).unwrap_or_else(|err| panic!("read existing: {err}")),
        b"existing-content"
    );
}

#[test]
fn move_file_without_overwrite_reports_missing_source_as_io_error() {
    let dir = TempDir::new("move-missing");
    let src = dir.path().join("missing.png");
    let dest_dir = dir.path().join("dest");
    let err = match move_file_without_overwrite(&src, &dest_dir) {
        Ok(path) => panic!("expected io error, got {path:?}"),
        Err(err) => err,
    };
    assert!(
        matches!(err, MoveFileError::Io { .. }),
        "unexpected error: {err:?}"
    );
    assert!(!dest_dir.join("missing.png").exists());
}

#[test]
fn concurrent_moves_to_the_same_target_never_overwrite_and_keep_loser_sources() {
    const MOVERS: usize = 8;
    let dir = TempDir::new("move-race");
    let dest_dir = dir.path().join("dest");
    fs::create_dir_all(&dest_dir).unwrap_or_else(|err| panic!("create dest dir: {err}"));
    let mut sources = Vec::new();
    for index in 0..MOVERS {
        let src_dir = dir.path().join(format!("src-{index}"));
        fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
        let src = src_dir.join("photo.png");
        let payload = format!("payload-{index}");
        fs::write(&src, payload.as_bytes()).unwrap_or_else(|err| panic!("write src: {err}"));
        sources.push((src, payload));
    }
    let barrier = Arc::new(Barrier::new(MOVERS));
    let mut handles = Vec::new();
    for (src, payload) in sources.clone() {
        let dest_dir = dest_dir.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            let result = move_file_without_overwrite(&src, &dest_dir);
            (payload, result)
        }));
    }
    let mut winners = Vec::new();
    let mut loser_count = 0_usize;
    for handle in handles {
        let (payload, result) = handle
            .join()
            .unwrap_or_else(|_| panic!("mover thread panicked"));
        match result {
            Ok(path) => {
                assert_eq!(path, dest_dir.join("photo.png"));
                winners.push(payload);
            }
            Err(MoveFileError::TargetExists(_)) => loser_count += 1,
            Err(other) => panic!("unexpected concurrent move error: {other:?}"),
        }
    }
    assert_eq!(winners.len(), 1, "exactly one concurrent mover must win");
    assert_eq!(loser_count, MOVERS - 1);
    let target = dest_dir.join("photo.png");
    let target_content =
        fs::read_to_string(&target).unwrap_or_else(|err| panic!("read winning target: {err}"));
    assert_eq!(target_content, winners[0]);
    for (src, payload) in sources {
        if payload == winners[0] {
            assert!(!src.exists(), "winner source must be removed");
        } else {
            assert_eq!(
                fs::read_to_string(&src).unwrap_or_else(|err| panic!("read loser source: {err}")),
                payload,
                "loser source must be preserved byte-for-byte"
            );
        }
    }
}
