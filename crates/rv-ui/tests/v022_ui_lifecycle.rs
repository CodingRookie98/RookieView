// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.2 UI resource-lifecycle contracts: filmstrip RenderImage cache reuse,
//! handle recycling on eviction/hot replacement, and idle thumbnail poll shutdown.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use rv_ui::dialogs::file_navigator_strip::{ThumbnailRenderCache, should_continue_thumbnail_poll};
use rv_ui::shell::ThumbnailFrame;
use rv_ui::ui_actions::ShellUiState;

fn valid_frame(seed: u8) -> ThumbnailFrame {
    ThumbnailFrame {
        width: 2,
        height: 1,
        rgba8: Arc::from([
            seed,
            seed.wrapping_add(1),
            seed.wrapping_add(2),
            255,
            seed.wrapping_add(3),
            seed.wrapping_add(4),
            seed.wrapping_add(5),
            255,
        ]),
    }
}

#[test]
fn thumbnail_cache_reuses_render_image_for_same_frame_pointer() {
    let path = PathBuf::from("album/a.png");
    let frame = valid_frame(10);
    let mut cache = ThumbnailRenderCache::default();
    let mut dropped = Vec::new();
    let first = cache
        .get_or_build(&path, &frame, |old| dropped.push(old))
        .expect("valid thumbnail frame should build a RenderImage");
    let second = cache
        .get_or_build(&path, &frame, |old| dropped.push(old))
        .expect("cached thumbnail frame should reuse its RenderImage");
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(first.id, second.id);
    assert!(dropped.is_empty());
    assert_eq!(cache.len(), 1);
    assert_eq!(
        first.as_bytes(0),
        Some(&[12_u8, 11, 10, 255, 15, 14, 13, 255][..]),
        "RGBA8 pixels must still be converted once to BGRA8"
    );
}

#[test]
fn thumbnail_cache_rebuilds_and_recycles_old_handle_on_hot_replace() {
    let path = PathBuf::from("album/hot.png");
    let old_frame = valid_frame(1);
    let new_frame = valid_frame(2);
    let mut cache = ThumbnailRenderCache::default();
    let old_image = cache
        .get_or_build(&path, &old_frame, |_| {})
        .expect("old frame builds");
    let mut dropped = Vec::new();
    let new_image = cache
        .get_or_build(&path, &new_frame, |old| dropped.push(old))
        .expect("replacement frame rebuilds");
    assert!(!Arc::ptr_eq(&old_image, &new_image));
    assert_ne!(old_image.id, new_image.id);
    assert_eq!(dropped.len(), 1);
    assert!(Arc::ptr_eq(&dropped[0], &old_image));
    assert_eq!(cache.len(), 1);

    let reused = cache
        .get_or_build(&path, &new_frame, |old| dropped.push(old))
        .expect("new frame stays cached");
    assert!(Arc::ptr_eq(&reused, &new_image));
    assert_eq!(reused.id, new_image.id);
    assert_eq!(dropped.len(), 1);
}

#[test]
fn thumbnail_cache_retain_paths_recycles_only_evicted_handles() {
    let paths = [
        PathBuf::from("album/a.png"),
        PathBuf::from("album/b.png"),
        PathBuf::from("album/c.png"),
    ];
    let frames = [valid_frame(1), valid_frame(2), valid_frame(3)];
    let mut cache = ThumbnailRenderCache::default();
    let mut images = Vec::new();
    for (path, frame) in paths.iter().zip(frames.iter()) {
        images.push(
            cache
                .get_or_build(path, frame, |_| {})
                .expect("valid frame builds"),
        );
    }

    let mut dropped = Vec::new();
    cache.retain_paths(&[paths[1].clone(), paths[2].clone()], |old| {
        dropped.push(old)
    });
    assert_eq!(cache.len(), 2);
    assert_eq!(dropped.len(), 1);
    assert!(Arc::ptr_eq(&dropped[0], &images[0]));

    let kept_b = cache
        .get_or_build(&paths[1], &frames[1], |old| dropped.push(old))
        .expect("kept b remains cached");
    let kept_c = cache
        .get_or_build(&paths[2], &frames[2], |old| dropped.push(old))
        .expect("kept c remains cached");
    assert!(Arc::ptr_eq(&kept_b, &images[1]));
    assert!(Arc::ptr_eq(&kept_c, &images[2]));
    assert_eq!(dropped.len(), 1);

    let rebuilt_a = cache
        .get_or_build(&paths[0], &frames[0], |old| dropped.push(old))
        .expect("evicted path rebuilds on return");
    assert!(!Arc::ptr_eq(&rebuilt_a, &images[0]));
    assert_ne!(rebuilt_a.id, images[0].id);
    assert_eq!(cache.len(), 3);
    assert_eq!(dropped.len(), 1);
}

#[test]
fn thumbnail_cache_clear_with_recycles_all_remaining_handles_once() {
    let paths = [PathBuf::from("album/a.png"), PathBuf::from("album/b.png")];
    let frames = [valid_frame(4), valid_frame(5)];
    let mut cache = ThumbnailRenderCache::default();
    let mut images = Vec::new();
    for (path, frame) in paths.iter().zip(frames.iter()) {
        images.push(
            cache
                .get_or_build(path, frame, |_| {})
                .expect("valid frame builds"),
        );
    }

    let mut dropped = Vec::new();
    cache.clear_with(|old| dropped.push(old));
    assert!(cache.is_empty());
    assert_eq!(cache.len(), 0);
    assert_eq!(dropped.len(), 2);
    assert!(Arc::ptr_eq(&dropped[0], &images[0]));
    assert!(Arc::ptr_eq(&dropped[1], &images[1]));

    let mut second_clear = Vec::new();
    cache.clear_with(|old| second_clear.push(old));
    assert!(second_clear.is_empty());
}

#[test]
fn thumbnail_poll_stops_when_every_window_path_is_ready_or_failed() {
    let paths = vec![
        PathBuf::from("album/a.png"),
        PathBuf::from("album/b.png"),
        PathBuf::from("album/c.png"),
    ];
    let frames = BTreeMap::from([
        (paths[0].clone(), valid_frame(1)),
        (paths[1].clone(), valid_frame(2)),
    ]);
    let failures = BTreeSet::from([paths[2].clone()]);
    assert!(!should_continue_thumbnail_poll(&paths, &frames, &failures));

    let no_failures = BTreeSet::new();
    assert!(should_continue_thumbnail_poll(
        &paths,
        &frames,
        &no_failures
    ));

    let partial_frames = BTreeMap::from([(paths[0].clone(), valid_frame(1))]);
    assert!(should_continue_thumbnail_poll(
        &[paths[1].clone(), paths[2].clone()],
        &partial_frames,
        &no_failures,
    ));
    assert!(!should_continue_thumbnail_poll(
        &[],
        &partial_frames,
        &no_failures
    ));

    let invalid = ThumbnailFrame {
        width: 2,
        height: 2,
        rgba8: Arc::from([0_u8; 4]),
    };
    let invalid_frames = BTreeMap::from([(paths[0].clone(), invalid)]);
    assert!(should_continue_thumbnail_poll(
        &[paths[0].clone()],
        &invalid_frames,
        &no_failures,
    ));
}

#[test]
fn shell_ui_state_stays_a_pure_cloneable_value() {
    fn assert_clone_partial_eq<T: Clone + PartialEq>() {}
    assert_clone_partial_eq::<ShellUiState>();
    let state = ShellUiState::default();
    assert_eq!(state.clone(), state);
}
