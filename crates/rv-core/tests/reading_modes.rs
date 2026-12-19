// SPDX-License-Identifier: GPL-3.0-only
//! Behavioral contract tests for v0.1.0 reading modes, navigation boundary policies,
//! fine/wide-range zoom, animation & slideshow ticks, dual-page LoadId fencing, overlays,
//! bookmarks, sorting, and update state.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rv_core::{
    AppConfig, Command, DecodedImage, DocumentList, Effect, FitPolicy, FormatKind, ImageError,
    LoadId, LoadState, MAX_ZOOM, MIN_ZOOM, NavBoundaryPolicy, NavOutcome, OsdHint, OverlayState,
    PageSlot, ReadingMode, ResampleFilterKind, SortOrder, UpdateChannel, UpdateInfo, UpdateState,
    ViewerSession, ViewportState,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_nanos(),
            Err(err) => panic!("system clock should be after Unix epoch: {err}"),
        };
        let path = std::env::temp_dir().join(format!(
            "rookieview-rv-core-v103-{label}-{}-{id}-{nanos}",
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

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_image(width: u32, height: u32) -> Arc<DecodedImage> {
    let pixel_count = (width as usize) * (height as usize) * 4;
    Arc::new(DecodedImage {
        width,
        height,
        rgba8: vec![0; pixel_count],
        format: FormatKind::Png,
    })
}

fn make_list(names: &[&str], current: Option<usize>) -> DocumentList {
    let paths = names.iter().map(PathBuf::from).collect();
    DocumentList::from_paths(paths, current)
}

#[test]
fn dual_page_cover_separate_pairs_zero_alone_then_odd_even() {
    let mut list = make_list(&["0.png", "1.png", "2.png", "3.png", "4.png"], Some(0));
    let mode = ReadingMode::DualLtr {
        cover_separate: true,
    };

    assert_eq!(list.spread_indices(mode), Some((0, None)));
    assert_eq!(list.spread_position(mode), Some((1, 3)));

    assert_eq!(list.jump(1), Some(PathBuf::from("1.png").as_path()));
    assert_eq!(list.spread_indices(mode), Some((1, Some(2))));
    assert_eq!(list.spread_position(mode), Some((2, 3)));

    assert_eq!(list.jump(2), Some(PathBuf::from("2.png").as_path()));
    assert_eq!(list.spread_indices(mode), Some((1, Some(2))));
    assert_eq!(list.spread_position(mode), Some((2, 3)));

    assert_eq!(list.jump(3), Some(PathBuf::from("3.png").as_path()));
    assert_eq!(list.spread_indices(mode), Some((3, Some(4))));
    assert_eq!(list.spread_position(mode), Some((3, 3)));

    // Trailing odd page in a 4-page list with cover_separate = true.
    let mut four = make_list(&["0.png", "1.png", "2.png", "3.png"], Some(3));
    assert_eq!(four.spread_indices(mode), Some((3, None)));
    assert_eq!(four.spread_position(mode), Some((3, 3)));
    four.jump(0);
    assert_eq!(four.spread_indices(mode), Some((0, None)));

    // When cover_separate == false, pairs start at (0, Some(1)), (2, Some(3)), (4, None).
    let no_cover = ReadingMode::DualLtr {
        cover_separate: false,
    };
    assert_eq!(list.jump(0), Some(PathBuf::from("0.png").as_path()));
    assert_eq!(list.spread_indices(no_cover), Some((0, Some(1))));
    assert_eq!(list.jump(4), Some(PathBuf::from("4.png").as_path()));
    assert_eq!(list.spread_indices(no_cover), Some((4, None)));
}

#[test]
fn dual_page_rtl_swaps_left_and_right_slots() {
    let mut list = make_list(&["0.png", "1.png", "2.png", "3.png", "4.png"], Some(0));

    let rtl_cover = ReadingMode::DualRtl {
        cover_separate: true,
    };
    assert_eq!(list.spread_indices(rtl_cover), Some((0, None)));
    list.jump(1);
    assert_eq!(list.spread_indices(rtl_cover), Some((2, Some(1))));
    list.jump(3);
    assert_eq!(list.spread_indices(rtl_cover), Some((4, Some(3))));

    let rtl_no_cover = ReadingMode::DualRtl {
        cover_separate: false,
    };
    list.jump(0);
    assert_eq!(list.spread_indices(rtl_no_cover), Some((1, Some(0))));
    list.jump(2);
    assert_eq!(list.spread_indices(rtl_no_cover), Some((3, Some(2))));
    list.jump(4);
    assert_eq!(list.spread_indices(rtl_no_cover), Some((4, None)));
}

#[test]
fn nav_stop_with_hint_emits_boundary_osd_without_redecoding() {
    let list = make_list(&["a.png", "b.png"], Some(0));
    let (mut session, init_effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Effect::Decode { id: id_a, .. } = init_effects[0] else {
        panic!("expected initial Decode");
    };
    assert!(session.on_decoded(id_a, Ok(make_image(800, 600))));

    // At first item, NavPrev in StopWithHint emits BoundaryFirst OSD and NO Decode effect.
    let prev_effects = session.dispatch(Command::NavPrev);
    assert!(
        !prev_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { .. }))
    );
    assert!(prev_effects.contains(&Effect::ShowOsd(OsdHint::BoundaryFirst)));
    assert_eq!(session.snapshot().osd_hint, Some(&OsdHint::BoundaryFirst));
    assert!(matches!(
        session.snapshot().state,
        LoadState::Ready { id, .. } if *id == id_a
    ));
    assert_eq!(session.snapshot().position, Some((1, 2)));

    // Move to last item and decode it.
    let next_effects = session.dispatch(Command::NavNext);
    let Some(Effect::Decode { id: id_b, .. }) = next_effects
        .iter()
        .find(|e| matches!(e, Effect::Decode { .. }))
    else {
        panic!("expected Decode for b.png");
    };
    assert!(session.on_decoded(*id_b, Ok(make_image(640, 480))));
    assert_eq!(session.snapshot().osd_hint, None);

    // At last item, NavNext emits BoundaryLast OSD and NO Decode effect.
    let end_effects = session.dispatch(Command::NavNext);
    assert!(
        !end_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { .. }))
    );
    assert!(end_effects.contains(&Effect::ShowOsd(OsdHint::BoundaryLast)));
    assert_eq!(session.snapshot().osd_hint, Some(&OsdHint::BoundaryLast));
    assert!(matches!(
        session.snapshot().state,
        LoadState::Ready { id, .. } if *id == *id_b
    ));
}

#[test]
fn zoom_fine_1pct_and_range_5_to_12000_percent() {
    assert!((MIN_ZOOM - 0.05).abs() < 1e-6);
    assert!((MAX_ZOOM - 120.0).abs() < 1e-6);

    let mut vp = ViewportState::new();
    vp.set_viewport_size(1000.0, 800.0);
    vp.set_image(1000, 800);
    vp.actual_size();
    assert!((vp.zoom() - 1.0).abs() < 1e-6);

    assert!(vp.zoom_fine_pct(1, 500.0, 400.0));
    assert!((vp.zoom() - 1.01).abs() < 1e-5);
    assert!(vp.zoom_fine_pct(-2, 500.0, 400.0));
    assert!((vp.zoom() - 0.99).abs() < 1e-5);

    // Clamp lower bound at 5% (0.05) and upper bound at 12000% (120.0).
    assert!(vp.zoom_to(0.01, 500.0, 400.0));
    assert!((vp.zoom() - 0.05).abs() < 1e-6);
    assert!(!vp.zoom_fine_pct(-1, 500.0, 400.0));

    assert!(vp.zoom_to(200.0, 500.0, 400.0));
    assert!((vp.zoom() - 120.0).abs() < 1e-5);
    assert!(!vp.zoom_fine_pct(1, 500.0, 400.0));

    // Also test via ViewerSession commands.
    let list = make_list(&["z.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Decode");
    };
    session.dispatch(Command::ViewResize {
        width: 1000.0,
        height: 800.0,
    });
    assert!(session.on_decoded(id, Ok(make_image(1000, 800))));
    session.dispatch(Command::ViewActualSize);
    session.dispatch(Command::ViewZoomFine {
        delta_pct: 1,
        cursor_x: 500.0,
        cursor_y: 400.0,
    });
    assert!((session.snapshot().viewport.zoom() - 1.01).abs() < 1e-5);
    session.dispatch(Command::ViewZoomTo(120.0));
    assert!((session.snapshot().viewport.zoom() - 120.0).abs() < 1e-4);
}

#[test]
fn slideshow_and_animation_ticks_stop_cleanly_on_navigation() {
    let list = make_list(&["anim.gif", "next.png", "third.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id: id1, .. } = effects[0] else {
        panic!("expected Decode");
    };
    assert!(session.on_decoded(id1, Ok(make_image(320, 240))));

    let anim_effects = session.set_animation_info(id1, 4, 8);
    assert_eq!(
        anim_effects,
        vec![Effect::ScheduleAnimTick {
            id: id1,
            delay_ms: 16
        }]
    );
    assert!(session.snapshot().animation.playing);
    assert_eq!(session.snapshot().animation.current_frame, 0);

    let step_effects = session.dispatch(Command::AnimNextFrame);
    assert_eq!(session.snapshot().animation.current_frame, 1);
    assert_eq!(
        step_effects,
        vec![Effect::ScheduleAnimTick {
            id: id1,
            delay_ms: 16
        }]
    );

    // Start slideshow with out-of-range interval -> clamped to 9s.
    let ss_effects = session.dispatch(Command::SlideshowStart { interval_secs: 25 });
    assert_eq!(
        ss_effects,
        vec![Effect::ScheduleSlideshowTick { interval_ms: 9000 }]
    );
    assert!(session.snapshot().slideshow.active);
    assert_eq!(session.snapshot().slideshow.interval_secs, 9);

    // SlideshowTick advances while staying active.
    let tick_effects = session.dispatch(Command::SlideshowTick);
    assert!(
        tick_effects.iter().any(
            |e| matches!(e, Effect::Decode { path, .. } if path == &PathBuf::from("next.png"))
        )
    );
    assert!(tick_effects.contains(&Effect::ScheduleSlideshowTick { interval_ms: 9000 }));
    assert!(session.snapshot().slideshow.active);

    // Manual navigation stops both slideshow and animation ticks cleanly.
    let nav_effects = session.dispatch(Command::NavNext);
    assert!(
        nav_effects.iter().any(
            |e| matches!(e, Effect::Decode { path, .. } if path == &PathBuf::from("third.png"))
        )
    );
    assert!(!session.snapshot().slideshow.active);
    assert!(!session.snapshot().animation.playing);
    assert!(!session.snapshot().animation.is_animated);

    // Any stale tick arriving after navigation is a clean no-op.
    assert!(session.dispatch(Command::SlideshowTick).is_empty());
    assert!(session.dispatch(Command::AnimNextFrame).is_empty());
    assert!(session.on_anim_tick(id1).is_empty());
}

#[test]
fn stale_secondary_page_load_id_is_discarded_in_dual_mode() {
    let list = make_list(&["0.png", "1.png", "2.png", "3.png", "4.png"], Some(1));
    let (mut session, _) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());

    let dual_effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualLtr {
        cover_separate: true,
    }));
    let decode_ids: Vec<(LoadId, PathBuf)> = dual_effects
        .iter()
        .filter_map(|e| match e {
            Effect::Decode { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(decode_ids.len(), 2);
    assert_eq!(decode_ids[0].1, PathBuf::from("1.png"));
    assert_eq!(decode_ids[1].1, PathBuf::from("2.png"));
    let (old_primary, old_secondary) = (decode_ids[0].0, decode_ids[1].0);

    // Navigate to next spread (3.png, 4.png) before old_secondary finishes.
    let next_effects = session.dispatch(Command::NavNext);
    let next_ids: Vec<(LoadId, PathBuf)> = next_effects
        .iter()
        .filter_map(|e| match e {
            Effect::Decode { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(next_ids.len(), 2);
    assert_eq!(next_ids[0].1, PathBuf::from("3.png"));
    assert_eq!(next_ids[1].1, PathBuf::from("4.png"));
    let (new_primary, new_secondary) = (next_ids[0].0, next_ids[1].0);

    // Stale secondary result MUST be discarded!
    assert!(!session.on_secondary_decoded(old_secondary, Ok(make_image(100, 100))));
    assert!(!session.on_decoded_slot(
        PageSlot::Secondary,
        old_secondary,
        Err(ImageError::Decode("stale failure".into())),
    ));
    assert!(!session.on_decoded_slot(
        PageSlot::Secondary,
        new_secondary,
        Err(ImageError::Cancelled),
    ));
    assert!(!session.on_decoded(old_primary, Ok(make_image(100, 100))));
    assert!(matches!(
        session.snapshot().secondary_state,
        LoadState::Loading(id) if *id == new_secondary
    ));

    // Matching primary & secondary LoadIds succeed.
    assert!(session.on_decoded(new_primary, Ok(make_image(800, 1000))));
    assert!(session.on_secondary_decoded(new_secondary, Ok(make_image(800, 1000))));
    assert!(matches!(
        session.snapshot().state,
        LoadState::Ready { id, .. } if *id == new_primary
    ));
    assert!(matches!(
        session.snapshot().secondary_state,
        LoadState::Ready { id, .. } if *id == new_secondary
    ));
    assert_eq!(session.snapshot().display_dimensions, Some((1600, 1000)));
}

#[test]
fn fit_policies_and_stretch_small_behave_accurately() {
    let mut vp = ViewportState::new();
    vp.set_viewport_size(1000.0, 500.0);
    vp.set_image(200, 100);

    // stretch_small = false prevents upscaling small images in Fit policies.
    vp.set_stretch_small(false);
    assert!((vp.zoom() - 1.0).abs() < 1e-6);

    vp.set_stretch_small(true);
    assert!((vp.zoom() - 5.0).abs() < 1e-6);

    // FitWidth on tall image: 2000x4000 inside 1000x500 -> zoom = 0.5.
    vp.set_image(2000, 4000);
    vp.set_fit_policy(FitPolicy::FitWidth);
    assert!((vp.zoom() - 0.5).abs() < 1e-6);

    // FitHeight on wide image: 2000x1000 inside 1000x500 -> zoom = 0.5.
    vp.set_image(2000, 1000);
    vp.set_fit_policy(FitPolicy::FitHeight);
    assert!((vp.zoom() - 0.5).abs() < 1e-6);
}

#[test]
fn document_list_boundary_sort_and_neighbor_paths_are_deterministic() {
    let mut list = make_list(&["a.png", "b.jpg", "c.webp", "d.bmp"], Some(0));
    assert_eq!(
        list.prev_with(NavBoundaryPolicy::StopWithHint),
        NavOutcome::HitFirst
    );
    assert_eq!(
        list.next_with(NavBoundaryPolicy::StopWithHint),
        NavOutcome::Moved(PathBuf::from("b.jpg"))
    );
    assert_eq!(
        list.neighbor_paths(2),
        vec![
            PathBuf::from("c.webp"),
            PathBuf::from("a.png"),
            PathBuf::from("d.bmp"),
        ]
    );

    list.jump(3);
    assert_eq!(
        list.next_with(NavBoundaryPolicy::StopWithHint),
        NavOutcome::HitLast
    );

    // Sorting preserves current file selection.
    list.sort_by(SortOrder::NameDesc);
    assert_eq!(list.current(), Some(PathBuf::from("d.bmp").as_path()));
    assert_eq!(list.current_index(), Some(0));

    list.sort_by(SortOrder::TypeAsc);
    assert_eq!(list.current(), Some(PathBuf::from("d.bmp").as_path()));
    assert_eq!(
        list.files(),
        &[
            PathBuf::from("d.bmp"),
            PathBuf::from("b.jpg"),
            PathBuf::from("a.png"),
            PathBuf::from("c.webp"),
        ]
    );

    // Real temp files for size & modified sorting.
    let dir = TempDir::new("sort-meta");
    let p_small = dir.path().join("small.png");
    let p_large = dir.path().join("large.png");
    if let Err(err) = fs::write(&p_small, b"12") {
        panic!("write small: {err}");
    }
    thread::sleep(Duration::from_millis(20));
    if let Err(err) = fs::write(&p_large, b"12345678") {
        panic!("write large: {err}");
    }

    let mut meta_list = DocumentList::from_paths(vec![p_large.clone(), p_small.clone()], Some(0));
    meta_list.sort_by(SortOrder::SizeAsc);
    assert_eq!(meta_list.files(), &[p_small.clone(), p_large.clone()]);
    assert_eq!(meta_list.current(), Some(p_large.as_path()));

    meta_list.sort_by(SortOrder::ModifiedDesc);
    assert_eq!(meta_list.files(), &[p_large, p_small]);
}

#[test]
fn overlays_bookmarks_photo_folders_prefetch_and_update_state_work() {
    let cfg = AppConfig {
        photo_folders: vec![PathBuf::from("C:/Photos/Fav1")],
        ..AppConfig::default()
    };
    let list = make_list(&["01.png", "02.png", "03.png"], Some(0));
    let (mut session, init_effects) = ViewerSession::from_document_list_with_config(list, cfg);

    let Effect::Decode { id: id1, .. } = init_effects[0] else {
        panic!("expected Decode");
    };
    assert!(init_effects.contains(&Effect::ExtractMetadata {
        id: id1,
        path: PathBuf::from("01.png"),
    }));

    // Prefetch neighbors emitted on decode success.
    let (changed, decode_effects) = session.on_decoded_with_effects(id1, Ok(make_image(100, 100)));
    assert!(changed);
    assert_eq!(
        decode_effects,
        vec![Effect::PrefetchNeighbors(vec![
            PathBuf::from("02.png"),
            PathBuf::from("03.png"),
        ])]
    );

    // Overlays.
    session.dispatch(Command::ToggleExifOverlay);
    assert_eq!(session.snapshot().overlay, OverlayState::Exif);
    session.dispatch(Command::OpenContextMenu { x: 12.0, y: 34.0 });
    assert_eq!(
        session.snapshot().overlay,
        OverlayState::ContextMenu { x: 12.0, y: 34.0 }
    );
    session.dispatch(Command::CloseOverlays);
    assert_eq!(session.snapshot().overlay, OverlayState::None);

    // Bookmarks & Photo folders.
    let bm_effects = session.dispatch(Command::AddBookmark);
    assert_eq!(bm_effects, vec![Effect::PersistBookmarks]);
    assert_eq!(session.snapshot().bookmarks.len(), 1);
    assert_eq!(
        session.snapshot().bookmarks[0].path,
        PathBuf::from("01.png")
    );

    let copy_effects = session.dispatch(Command::CopyToPhotoFolder(1));
    assert_eq!(
        copy_effects,
        vec![Effect::CopyFileToFolder {
            src: PathBuf::from("01.png"),
            dest_dir: PathBuf::from("C:/Photos/Fav1"),
        }]
    );
    assert!(session.dispatch(Command::CopyToPhotoFolder(0)).is_empty());
    assert!(session.dispatch(Command::CopyToPhotoFolder(21)).is_empty());

    let rm_effects = session.dispatch(Command::RemoveBookmark(0));
    assert_eq!(rm_effects, vec![Effect::PersistBookmarks]);
    assert!(session.snapshot().bookmarks.is_empty());

    // App/window & update commands.
    assert_eq!(session.dispatch(Command::CloseApp), vec![Effect::ExitApp]);
    assert_eq!(
        session.dispatch(Command::OpenNewWindow(Some(PathBuf::from("02.png")))),
        vec![Effect::SpawnWindow(Some(PathBuf::from("02.png")))]
    );
    assert_eq!(
        session.dispatch(Command::ToggleAlwaysOnTop),
        vec![Effect::SetAlwaysOnTop(true)]
    );
    assert!(session.snapshot().always_on_top);
    assert_eq!(
        session.dispatch(Command::NavNextFolder),
        vec![Effect::OpenSiblingFolder { next: true }]
    );
    assert_eq!(
        session.dispatch(Command::NavPrevFolder),
        vec![Effect::OpenSiblingFolder { next: false }]
    );
    assert!(
        session
            .dispatch(Command::SetResampleFilter(ResampleFilterKind::Bilinear))
            .is_empty()
    );
    assert_eq!(
        session.snapshot().resample_filter,
        ResampleFilterKind::Bilinear
    );

    assert_eq!(
        session.dispatch(Command::CheckForUpdates { manual: true }),
        vec![Effect::FetchUpdateManifest { manual: true }]
    );
    assert_eq!(session.snapshot().update_state, &UpdateState::Checking);
    session.on_update_state(UpdateState::Available(UpdateInfo {
        version: "0.2.0".into(),
        channel: UpdateChannel::Stable,
        release_notes_url: "https://example.invalid".into(),
        assets: BTreeMap::new(),
        notes: None,
    }));
    assert!(!session.snapshot().update_notice_dismissed);
    session.dispatch(Command::DismissUpdateNotice);
    assert!(session.snapshot().update_notice_dismissed);
}

#[test]
fn animation_frame_stepping_slideshow_boundary_and_chrome_toggles_work() {
    let list = make_list(&["0.gif", "1.png", "2.png"], Some(0));
    let (mut session, init_effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Effect::Decode { id: id0, .. } = init_effects[0] else {
        panic!("expected Decode");
    };
    assert!(session.on_decoded(id0, Ok(make_image(200, 200))));
    // drain_effects receives queued PrefetchNeighbors from on_decoded.
    assert_eq!(
        session.drain_effects(),
        vec![Effect::PrefetchNeighbors(vec![
            PathBuf::from("1.png"),
            PathBuf::from("2.png"),
        ])]
    );
    assert!(session.drain_effects().is_empty());

    // Animation frame stepping & pause/resume.
    assert!(!session.set_animation_info(id0, 5, 50).is_empty());
    assert!(session.dispatch(Command::AnimTogglePlay).is_empty());
    assert!(!session.snapshot().animation.playing);
    session.dispatch(Command::AnimLastFrame);
    assert_eq!(session.snapshot().animation.current_frame, 4);
    session.dispatch(Command::AnimPrevFrame);
    assert_eq!(session.snapshot().animation.current_frame, 3);
    session.dispatch(Command::AnimFirstFrame);
    assert_eq!(session.snapshot().animation.current_frame, 0);
    let resume = session.dispatch(Command::AnimTogglePlay);
    assert_eq!(
        resume,
        vec![Effect::ScheduleAnimTick {
            id: id0,
            delay_ms: 50
        }]
    );

    // Chrome toggles.
    session.dispatch(Command::ToggleMiniTitle);
    session.dispatch(Command::ToggleHideChrome);
    session.dispatch(Command::ToggleLockHoverBar);
    assert!(session.snapshot().mini_title);
    assert!(session.snapshot().hide_chrome);
    assert!(session.snapshot().lock_hover_bar);

    // Bookmark jump inside existing list and DualRtl cover toggle.
    session.dispatch(Command::AddBookmark);
    session.dispatch(Command::NavLast);
    assert_eq!(session.snapshot().position, Some((3, 3)));
    let jump_effects = session.dispatch(Command::JumpBookmark(0));
    assert!(
        jump_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { path, .. } if path == &PathBuf::from("0.gif")))
    );
    assert_eq!(session.snapshot().position, Some((1, 3)));

    // Slideshow interval 0 clamps to 1s, and stops cleanly on BoundaryLast.
    let start = session.dispatch(Command::SlideshowStart { interval_secs: 0 });
    assert_eq!(
        start,
        vec![Effect::ScheduleSlideshowTick { interval_ms: 1000 }]
    );
    assert_eq!(session.snapshot().slideshow.interval_secs, 1);

    let tick1 = session.dispatch(Command::SlideshowTick);
    assert!(tick1.contains(&Effect::ScheduleSlideshowTick { interval_ms: 1000 }));
    let tick2 = session.dispatch(Command::SlideshowTick);
    assert!(tick2.contains(&Effect::ScheduleSlideshowTick { interval_ms: 1000 }));
    let tick3 = session.dispatch(Command::SlideshowTick);
    assert_eq!(tick3, vec![Effect::ShowOsd(OsdHint::BoundaryLast)]);
    assert!(!session.snapshot().slideshow.active);

    // SlideshowStop when active emits SlideshowStopped hint.
    session.dispatch(Command::SlideshowStart { interval_secs: 3 });
    assert!(session.dispatch(Command::SlideshowStop).is_empty());
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::SlideshowStopped)
    );

    // ReadingMode DualRtl + ToggleCoverSeparate reloads spread and preserves ReadingModeChanged OSD.
    let rtl_mode = ReadingMode::DualRtl {
        cover_separate: true,
    };
    let rtl_effects = session.dispatch(Command::SetReadingMode(rtl_mode));
    assert!(
        rtl_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { .. }))
    );
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::ReadingModeChanged(rtl_mode))
    );

    let toggled_mode = ReadingMode::DualRtl {
        cover_separate: false,
    };
    let toggled_effects = session.dispatch(Command::ToggleCoverSeparate);
    assert_eq!(session.snapshot().reading_mode, toggled_mode);
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::ReadingModeChanged(toggled_mode))
    );
    assert!(
        toggled_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { .. }))
    );
}

#[test]
fn boundary_hit_or_noop_jump_preserves_ticks_and_slot_decode_queues_prefetch() {
    let list = make_list(&["0.gif", "1.png", "2.png"], Some(0));
    let (mut session, init_effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Effect::Decode { id: id0, .. } = init_effects[0] else {
        panic!("expected Decode");
    };

    // on_decoded_slot(Primary) also queues PrefetchNeighbors into pending_effects.
    assert!(session.on_decoded_slot(PageSlot::Primary, id0, Ok(make_image(200, 200))));
    assert_eq!(
        session.drain_effects(),
        vec![Effect::PrefetchNeighbors(vec![
            PathBuf::from("1.png"),
            PathBuf::from("2.png"),
        ])]
    );

    assert!(!session.set_animation_info(id0, 4, 40).is_empty());
    assert!(
        !session
            .dispatch(Command::SlideshowStart { interval_secs: 2 })
            .is_empty()
    );
    assert!(session.snapshot().animation.playing);
    assert!(session.snapshot().slideshow.active);

    // Hitting HitFirst or out-of-range NavJump does not move pages, so active ticks stay running.
    let boundary = session.dispatch(Command::NavPrev);
    assert_eq!(boundary, vec![Effect::ShowOsd(OsdHint::BoundaryFirst)]);
    assert!(session.snapshot().animation.playing);
    assert!(session.snapshot().slideshow.active);

    assert!(session.dispatch(Command::NavJump(999)).is_empty());
    assert!(session.snapshot().animation.playing);
    assert!(session.snapshot().slideshow.active);

    // Actual navigation (Moved) stops active ticks cleanly.
    let moved = session.dispatch(Command::NavNext);
    assert!(moved.iter().any(|e| matches!(e, Effect::Decode { .. })));
    assert!(!session.snapshot().animation.playing);
    assert!(!session.snapshot().slideshow.active);
}

#[test]
fn snapshot_exposes_folder_files_secondary_metadata_and_open_paths() {
    let dir = TempDir::new("snapshot-fields");
    let album = dir.path().join("MangaVol1");
    if let Err(err) = fs::create_dir_all(&album) {
        panic!("create album dir: {err}");
    }
    let p1 = album.join("001.png");
    let p2 = album.join("002.png");
    if let Err(err) = fs::write(&p1, b"a").and_then(|()| fs::write(&p2, b"b")) {
        panic!("write album pages: {err}");
    }

    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(vec![p1.clone(), p2.clone()], Some(0)),
        AppConfig::default(),
    );
    let snap = session.snapshot();
    assert_eq!(snap.folder_name.as_deref(), Some("MangaVol1"));
    assert_eq!(snap.current_path, Some(p1.as_path()));
    assert_eq!(snap.files.len(), 2);
    assert_eq!(snap.current_index, Some(0));
    assert!(snap.exif_visible);

    // Dual-page mode emits secondary metadata request and keeps secondary metadata on snapshot.
    let dual_effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualLtr {
        cover_separate: false,
    }));
    let meta_ids: Vec<LoadId> = dual_effects
        .iter()
        .filter_map(|e| match e {
            Effect::ExtractMetadata { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(meta_ids.len(), 2);
    let sec_meta = rv_core::ImageMetadata {
        file_name: "002.png".into(),
        ..rv_core::ImageMetadata::default()
    };
    assert!(session.on_metadata(meta_ids[1], sec_meta));
    let snap2 = session.snapshot();
    assert_eq!(snap2.secondary_file_name.as_deref(), Some("002.png"));
    assert_eq!(
        snap2.secondary_metadata.map(|m| m.file_name.as_str()),
        Some("002.png")
    );

    // OpenContextMenu / CloseOverlays do not clobber independent exif_visible state.
    session.dispatch(Command::OpenContextMenu { x: 1.0, y: 2.0 });
    assert!(session.snapshot().exif_visible);
    session.dispatch(Command::CloseOverlays);
    assert!(session.snapshot().exif_visible);
    session.dispatch(Command::ToggleExifOverlay);
    assert!(!session.snapshot().exif_visible);

    // OpenPaths opens multi-file list cleanly.
    let open_effects = session.dispatch(Command::OpenPaths(vec![p2, p1]));
    assert!(
        open_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { .. }))
    );
    assert_eq!(session.snapshot().file_name.as_deref(), Some("002.png"));
    assert_eq!(session.snapshot().position, Some((1, 2)));
}

#[test]
fn dual_rtl_keeps_primary_and_secondary_metadata_in_reading_order() {
    let dir = TempDir::new("rtl-meta");
    let p1 = dir.path().join("001.png");
    let p2 = dir.path().join("002.png");
    if let Err(err) = fs::write(&p1, b"a").and_then(|()| fs::write(&p2, b"b")) {
        panic!("write pages: {err}");
    }

    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(vec![p1.clone(), p2.clone()], Some(0)),
        AppConfig::default(),
    );
    let rtl_effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualRtl {
        cover_separate: false,
    }));

    let decode_paths: Vec<PathBuf> = rtl_effects
        .iter()
        .filter_map(|e| match e {
            Effect::Decode { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(decode_paths, vec![p1.clone(), p2.clone()]);

    let meta_reqs: Vec<(LoadId, PathBuf)> = rtl_effects
        .iter()
        .filter_map(|e| match e {
            Effect::ExtractMetadata { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(meta_reqs.len(), 2);
    assert_eq!(meta_reqs[0].1, p1);
    assert_eq!(meta_reqs[1].1, p2);

    assert!(session.on_metadata(
        meta_reqs[0].0,
        rv_core::ImageMetadata {
            file_name: "001.png".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));
    assert!(session.on_metadata(
        meta_reqs[1].0,
        rv_core::ImageMetadata {
            file_name: "002.png".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));

    let snap = session.snapshot();
    assert_eq!(snap.file_name.as_deref(), Some("001.png"));
    assert_eq!(snap.secondary_file_name.as_deref(), Some("002.png"));
    assert_eq!(snap.metadata.map(|m| m.file_name.as_str()), Some("001.png"));
    assert_eq!(
        snap.secondary_metadata.map(|m| m.file_name.as_str()),
        Some("002.png")
    );
}

#[test]
fn cover_separate_spread_group_count_and_cover_has_no_secondary() {
    // 5 images with cover_separate=true -> 3 groups: [0], [1,2], [3,4].
    let list5 = make_list(
        &["01.jpg", "02.png", "03.bmp", "04.webp", "05.gif"],
        Some(0),
    );
    let rtl_cover = ReadingMode::DualRtl {
        cover_separate: true,
    };
    assert_eq!(list5.spread_group_count(rtl_cover), 3);
    assert_eq!(list5.spread_group_index(rtl_cover), Some(0));
    assert_eq!(list5.spread_position(rtl_cover), Some((1, 3)));
    assert_eq!(list5.spread_indices(rtl_cover), Some((0, None)));
    assert_eq!(list5.secondary_file_name(rtl_cover), None);

    // 6 images with cover_separate=true -> 4 groups: [0], [1,2], [3,4], [5].
    let list6 = make_list(
        &["01.jpg", "02.png", "03.bmp", "04.webp", "05.gif", "06.png"],
        Some(0),
    );
    assert_eq!(list6.spread_group_count(rtl_cover), 4);
    assert_eq!(list6.spread_group_index(rtl_cover), Some(0));
    assert_eq!(list6.spread_position(rtl_cover), Some((1, 4)));

    let (mut session, _) =
        ViewerSession::from_document_list_with_config(list6, AppConfig::default());
    session.dispatch(Command::SetReadingMode(rtl_cover));
    let snap0 = session.snapshot();
    assert_eq!(snap0.spread_group_index, Some(0));
    assert_eq!(snap0.spread_group_count, 4);
    assert_eq!(snap0.spread_position, Some((1, 4)));
    assert_eq!(snap0.secondary_file_name, None);

    session.dispatch(Command::NavNext);
    let snap1 = session.snapshot();
    assert_eq!(snap1.spread_group_index, Some(1));
    assert_eq!(snap1.spread_group_count, 4);
    assert_eq!(snap1.file_name.as_deref(), Some("02.png"));
    assert_eq!(snap1.secondary_file_name.as_deref(), Some("03.bmp"));
}

#[test]
fn switching_dual_rtl_to_ltr_with_cover_separate_resyncs_primary_and_secondary_metadata() {
    let dir = TempDir::new("cover-resync");
    let names = ["01.jpg", "02.png", "03.bmp", "04.webp", "05.gif"];
    let paths: Vec<PathBuf> = names
        .iter()
        .map(|n| {
            let p = dir.path().join(n);
            if let Err(err) = fs::write(&p, n.as_bytes()) {
                panic!("write fixture {n}: {err}");
            }
            p
        })
        .collect();

    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(paths.clone(), Some(0)),
        AppConfig::default(),
    );

    let rtl_cover = ReadingMode::DualRtl {
        cover_separate: true,
    };
    let _ = session.dispatch(Command::SetReadingMode(rtl_cover));
    let nav_effects = session.dispatch(Command::NavNext);
    let old_meta_reqs: Vec<(LoadId, PathBuf)> = nav_effects
        .iter()
        .filter_map(|e| match e {
            Effect::ExtractMetadata { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(old_meta_reqs.len(), 2);
    assert_eq!(old_meta_reqs[0].1, paths[1]);
    assert_eq!(old_meta_reqs[1].1, paths[2]);

    assert!(session.on_metadata(
        old_meta_reqs[0].0,
        rv_core::ImageMetadata {
            file_name: "02.png".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));
    assert!(session.on_metadata(
        old_meta_reqs[1].0,
        rv_core::ImageMetadata {
            file_name: "03.bmp".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));

    // Switch DualRtl -> DualLtr keeping cover_separate=true: stale metadata cleared and re-requested.
    let ltr_cover = ReadingMode::DualLtr {
        cover_separate: true,
    };
    let switch_effects = session.dispatch(Command::SetReadingMode(ltr_cover));
    assert!(session.snapshot().metadata.is_none());
    assert!(session.snapshot().secondary_metadata.is_none());
    assert!(!session.on_metadata(
        old_meta_reqs[0].0,
        rv_core::ImageMetadata {
            file_name: "stale".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));
    let new_meta_reqs: Vec<(LoadId, PathBuf)> = switch_effects
        .iter()
        .filter_map(|e| match e {
            Effect::ExtractMetadata { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(new_meta_reqs.len(), 2);
    assert_eq!(new_meta_reqs[0].1, paths[1]);
    assert_eq!(new_meta_reqs[1].1, paths[2]);

    // Switching cover_separate off while current_index=1 (02.png) pairs [01.jpg, 02.png];
    // snapshot.file_name must stay synced with primary (01.jpg), never 02.png + 01.jpg metadata.
    let no_cover_effects = session.dispatch(Command::ToggleCoverSeparate);
    let pair_meta: Vec<(LoadId, PathBuf)> = no_cover_effects
        .iter()
        .filter_map(|e| match e {
            Effect::ExtractMetadata { id, path } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(pair_meta.len(), 2);
    assert_eq!(pair_meta[0].1, paths[0]);
    assert_eq!(pair_meta[1].1, paths[1]);
    assert!(session.on_metadata(
        pair_meta[0].0,
        rv_core::ImageMetadata {
            file_name: "01.jpg".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));
    assert!(session.on_metadata(
        pair_meta[1].0,
        rv_core::ImageMetadata {
            file_name: "02.png".into(),
            ..rv_core::ImageMetadata::default()
        }
    ));
    let snap = session.snapshot();
    assert_eq!(snap.file_name.as_deref(), Some("01.jpg"));
    assert_eq!(snap.secondary_file_name.as_deref(), Some("02.png"));
    assert_eq!(snap.metadata.map(|m| m.file_name.as_str()), Some("01.jpg"));
    assert_eq!(
        snap.secondary_metadata.map(|m| m.file_name.as_str()),
        Some("02.png")
    );
}

#[test]
fn view_zoom_at_emits_zoom_percent_osd_hint() {
    let list = make_list(&["z.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Decode");
    };
    session.dispatch(Command::ViewResize {
        width: 1000.0,
        height: 800.0,
    });
    assert!(session.on_decoded(id, Ok(make_image(1000, 800))));
    session.dispatch(Command::ViewActualSize);
    session.clear_osd_hint();

    session.dispatch(Command::ViewZoomAt {
        notches: 1.0,
        cursor_x: 500.0,
        cursor_y: 400.0,
    });
    let expected_pct = (session.snapshot().viewport.zoom() * 100.0).round() as u32;
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::ZoomPercent(expected_pct))
    );

    // At MAX_ZOOM, further zoom-in is a no-op and does not emit a new OSD hint.
    session.dispatch(Command::ViewZoomTo(MAX_ZOOM));
    session.clear_osd_hint();
    session.dispatch(Command::ViewZoomAt {
        notches: 1.0,
        cursor_x: 500.0,
        cursor_y: 400.0,
    });
    assert_eq!(session.snapshot().osd_hint, None);
}
