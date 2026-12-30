// SPDX-License-Identifier: GPL-3.0-only
//! Unit tests for `shell_ops::rename` staging token generation and no-clobber rollback.

use super::*;
use std::collections::HashSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

struct UnitTempDir {
    path: PathBuf,
}

impl UnitTempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_RENAME_STAGING_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "rookieview-shell-ops-unit-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        if let Err(err) = fs::create_dir_all(&path) {
            panic!("create temp dir: {err}");
        }
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for UnitTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn sibling_staging_path_uses_unpredictable_128_bit_hex_tokens() {
    let target = Path::new("album/SecretPhoto.JPG");
    let mut seen = HashSet::new();
    for _ in 0..32 {
        let staged = sibling_staging_path(target);
        assert_eq!(staged.parent(), Some(Path::new("album")));
        let Some(file_name) = staged.file_name().and_then(|n| n.to_str()) else {
            panic!("staging path missing UTF-8 file name: {staged:?}");
        };
        let Some(middle) = file_name
            .strip_prefix(".rv-rename-")
            .and_then(|s| s.strip_suffix(".tmp"))
        else {
            panic!("unexpected staging filename format: {file_name}");
        };
        assert_eq!(middle.len(), 32, "expected 128-bit hex token: {file_name}");
        assert!(
            middle
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "expected lowercase hex token: {file_name}"
        );
        assert!(!file_name.contains("SecretPhoto"), "{file_name}");
        assert!(
            seen.insert(file_name.to_owned()),
            "duplicate token: {file_name}"
        );
    }

    let bare = sibling_staging_path(Path::new("bare.png"));
    assert_eq!(bare.parent(), Some(Path::new(".")));
}

#[test]
fn fallback_staging_token_produces_distinct_128_bit_values() {
    let mut seen = HashSet::new();
    for _ in 0..64 {
        let token = fallback_staging_token();
        assert_ne!(token, [0u8; 16], "fallback token must be non-zero");
        assert_ne!(
            &token[..8],
            &token[8..],
            "fallback token halves must not degenerate to equal values"
        );
        assert!(seen.insert(token), "duplicate fallback token: {token:?}");
    }

    let handles: Vec<_> = (0..2)
        .map(|_| {
            std::thread::spawn(|| {
                (0..16)
                    .map(|_| fallback_staging_token())
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut cross_thread_seen = HashSet::new();
    for handle in handles {
        let tokens = match handle.join() {
            Ok(tokens) => tokens,
            Err(_) => panic!("fallback token worker thread panicked"),
        };
        for token in tokens {
            assert!(
                cross_thread_seen.insert(token),
                "duplicate cross-thread fallback token: {token:?}"
            );
        }
    }
    assert_eq!(cross_thread_seen.len(), 32);
}

#[test]
fn rename_via_staging_retries_past_collisions_without_clobbering() {
    let dir = UnitTempDir::new("staging-retry");
    let src = dir.path().join("photo.jpg");
    let target = dir.path().join("Photo.JPG");
    if let Err(err) = fs::write(&src, b"original-image") {
        panic!("write src: {err}");
    }

    let c0 = dir.path().join(".rv-rename-collision-0.tmp");
    let c1 = dir.path().join(".rv-rename-collision-1.tmp");
    let c2 = dir.path().join(".rv-rename-collision-2.tmp");
    let free = dir.path().join(".rv-rename-free-3.tmp");
    for (idx, path) in [&c0, &c1, &c2].into_iter().enumerate() {
        if let Err(err) = fs::write(path, format!("existing-{idx}")) {
            panic!("write collider: {err}");
        }
    }

    let candidates = [c0.clone(), c1.clone(), c2.clone(), free.clone()];
    let mut attempt = 0usize;
    let result = rename_via_staging_with(
        &src,
        &target,
        |_| {
            let picked = candidates[attempt].clone();
            attempt += 1;
            picked
        },
        rename_no_clobber,
    );
    assert!(result.is_ok(), "expected retry success: {result:?}");
    assert_eq!(attempt, 4);
    assert!(!free.exists(), "staging file must be moved to target");
    assert_eq!(
        fs::read(&target).ok().as_deref(),
        Some(b"original-image".as_slice())
    );
    for (idx, path) in [&c0, &c1, &c2].into_iter().enumerate() {
        assert_eq!(
            fs::read_to_string(path).ok().as_deref(),
            Some(format!("existing-{idx}").as_str()),
            "pre-existing colliding staging file must not be clobbered"
        );
    }
}

#[test]
fn rename_via_staging_aborts_after_bounded_collision_budget() {
    let dir = UnitTempDir::new("staging-budget");
    let src = dir.path().join("photo.jpg");
    let target = dir.path().join("Photo.JPG");
    if let Err(err) = fs::write(&src, b"original-image") {
        panic!("write src: {err}");
    }
    let mut colliders = Vec::new();
    for i in 0..MAX_RENAME_STAGING_ATTEMPTS {
        let path = dir.path().join(format!(".rv-rename-occupied-{i}.tmp"));
        if let Err(err) = fs::write(&path, format!("occupied-{i}")) {
            panic!("write collider: {err}");
        }
        colliders.push(path);
    }

    let mut attempt = 0usize;
    let result = rename_via_staging_with(
        &src,
        &target,
        |_| {
            let picked = colliders[attempt].clone();
            attempt += 1;
            picked
        },
        rename_no_clobber,
    );
    assert_eq!(attempt, MAX_RENAME_STAGING_ATTEMPTS);
    assert!(
        matches!(
            result,
            Err(RenameFileError::Io { ref source, .. })
                if source.kind() == std::io::ErrorKind::AlreadyExists
        ),
        "unexpected exhaustion error: {result:?}"
    );
    assert_eq!(
        fs::read(&src).ok().as_deref(),
        Some(b"original-image".as_slice())
    );
    for (i, path) in colliders.iter().enumerate() {
        assert_eq!(
            fs::read_to_string(path).ok().as_deref(),
            Some(format!("occupied-{i}").as_str())
        );
    }
}

#[test]
fn rename_via_staging_rolls_back_without_clobbering_on_step2_failure() {
    // Case A: step 2 fails while src is free -> staging rolls back cleanly to src.
    let dir = UnitTempDir::new("staging-rollback-clean");
    let src = dir.path().join("photo.jpg");
    let target = dir.path().join("occupied.jpg");
    if let Err(err) = fs::write(&src, b"source-data") {
        panic!("write src: {err}");
    }
    if let Err(err) = fs::write(&target, b"target-data") {
        panic!("write target: {err}");
    }
    let staging = dir.path().join(".rv-rename-rollback-a.tmp");
    let err = rename_via_staging_with(&src, &target, |_| staging.clone(), rename_no_clobber);
    assert!(
        matches!(err, Err(RenameFileError::TargetExists(ref p)) if p == &target),
        "expected TargetExists on step 2: {err:?}"
    );
    assert!(!staging.exists(), "staging must be rolled back to src");
    assert_eq!(
        fs::read(&src).ok().as_deref(),
        Some(b"source-data".as_slice())
    );
    assert_eq!(
        fs::read(&target).ok().as_deref(),
        Some(b"target-data".as_slice())
    );

    // Case B: a racing file appears at src before rollback -> rollback must not clobber it.
    let dir_b = UnitTempDir::new("staging-rollback-race");
    let src_b = dir_b.path().join("photo.jpg");
    let target_b = dir_b.path().join("occupied.jpg");
    let staging_b = dir_b.path().join(".rv-rename-rollback-b.tmp");
    if let Err(err) = fs::write(&src_b, b"source-b") {
        panic!("write src_b: {err}");
    }
    if let Err(err) = fs::write(&target_b, b"target-b") {
        panic!("write target_b: {err}");
    }
    let mut step = 0usize;
    let err_b = rename_via_staging_with(
        &src_b,
        &target_b,
        |_| staging_b.clone(),
        |from, to| {
            step += 1;
            let res = rename_no_clobber(from, to);
            if step == 1 && res.is_ok() {
                // Simulate a racing process creating a new file at src_b before step 2.
                if let Err(write_err) = fs::write(&src_b, b"raced-src") {
                    panic!("write raced src_b: {write_err}");
                }
            }
            res
        },
    );
    assert!(
        matches!(err_b, Err(RenameFileError::Io { ref path, .. }) if path == &staging_b),
        "expected Io reporting stranded staging path on rollback failure: {err_b:?}"
    );
    let msg_b = err_b
        .as_ref()
        .err()
        .map_or_else(String::new, ToString::to_string);
    let staging_str = staging_b.display().to_string();
    let target_str = target_b.display().to_string();
    let src_str = src_b.display().to_string();
    assert!(
        msg_b.contains(&staging_str) && msg_b.contains(&target_str) && msg_b.contains(&src_str),
        "rollback error must surface staging, original target error, and src path: {msg_b}"
    );
    assert_eq!(
        fs::read(&src_b).ok().as_deref(),
        Some(b"raced-src".as_slice()),
        "rollback must never clobber a racing file at src"
    );
    assert_eq!(
        fs::read(&staging_b).ok().as_deref(),
        Some(b"source-b".as_slice()),
        "original file content remains preserved in staging when src is occupied"
    );
    assert_eq!(
        fs::read(&target_b).ok().as_deref(),
        Some(b"target-b".as_slice())
    );

    // Case C: non-TargetExists step-2 + rollback I/O failures preserve both messages and staging.
    let fake_src = dir_b.path().join("orig.png");
    let fake_dst = dir_b.path().join("DEST.PNG");
    let fake_stage = dir_b.path().join(".rv-rename-double-fail.tmp");
    let mut call_idx = 0usize;
    let err_c = rename_via_staging_with(
        &fake_src,
        &fake_dst,
        |_| fake_stage.clone(),
        |from, to| {
            call_idx += 1;
            match call_idx {
                1 => Ok(()),
                2 => Err(RenameFileError::Io {
                    path: to.to_path_buf(),
                    source: std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "step2-denied",
                    ),
                }),
                _ => Err(RenameFileError::Io {
                    path: from.to_path_buf(),
                    source: std::io::Error::other("rollback-locked"),
                }),
            }
        },
    );
    let msg_c = err_c
        .as_ref()
        .err()
        .map_or_else(String::new, ToString::to_string);
    assert!(
        matches!(err_c, Err(RenameFileError::Io { ref path, .. }) if path == &fake_stage),
        "expected Io with stranded staging path: {err_c:?}"
    );
    assert!(
        msg_c.contains("step2-denied")
            && msg_c.contains("rollback-locked")
            && msg_c.contains(&fake_stage.display().to_string()),
        "missing diagnostic details in double-failure message: {msg_c}"
    );
}
