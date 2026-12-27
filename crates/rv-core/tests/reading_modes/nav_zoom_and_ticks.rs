// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use rv_core::{
    AppConfig, Command, Effect, FitPolicy, LoadState, MAX_ZOOM, MIN_ZOOM, OsdHint, PageSlot,
    ReadingMode, ViewerSession, ViewportState,
};

use super::support::{make_image, make_list};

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
    assert!(session.snapshot().playback.animation.playing);
    assert_eq!(session.snapshot().playback.animation.current_frame, 0);

    let step_effects = session.dispatch(Command::AnimNextFrame);
    assert_eq!(session.snapshot().playback.animation.current_frame, 1);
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
        vec![
            Effect::ScheduleSlideshowTick { interval_ms: 9000 },
            Effect::PersistConfig,
        ]
    );
    assert!(session.snapshot().playback.slideshow.active);
    assert_eq!(session.snapshot().playback.slideshow.interval_secs, 9);

    // SlideshowTick advances while staying active.
    let tick_effects = session.dispatch(Command::SlideshowTick);
    assert!(
        tick_effects.iter().any(
            |e| matches!(e, Effect::Decode { path, .. } if path == &PathBuf::from("next.png"))
        )
    );
    assert!(tick_effects.contains(&Effect::ScheduleSlideshowTick { interval_ms: 9000 }));
    assert!(session.snapshot().playback.slideshow.active);

    // Manual navigation stops both slideshow and animation ticks cleanly.
    let nav_effects = session.dispatch(Command::NavNext);
    assert!(
        nav_effects.iter().any(
            |e| matches!(e, Effect::Decode { path, .. } if path == &PathBuf::from("third.png"))
        )
    );
    assert!(!session.snapshot().playback.slideshow.active);
    assert!(!session.snapshot().playback.animation.playing);
    assert!(!session.snapshot().playback.animation.is_animated);

    // Any stale tick arriving after navigation is a clean no-op.
    assert!(session.dispatch(Command::SlideshowTick).is_empty());
    assert!(session.dispatch(Command::AnimNextFrame).is_empty());
    assert!(session.on_anim_tick(id1).is_empty());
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
    assert!(!session.snapshot().playback.animation.playing);
    session.dispatch(Command::AnimLastFrame);
    assert_eq!(session.snapshot().playback.animation.current_frame, 4);
    session.dispatch(Command::AnimPrevFrame);
    assert_eq!(session.snapshot().playback.animation.current_frame, 3);
    session.dispatch(Command::AnimFirstFrame);
    assert_eq!(session.snapshot().playback.animation.current_frame, 0);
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
    assert!(session.snapshot().chrome.mini_title);
    assert!(session.snapshot().chrome.hide_chrome);
    assert!(session.snapshot().chrome.lock_hover_bar);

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
        vec![
            Effect::ScheduleSlideshowTick { interval_ms: 1000 },
            Effect::PersistConfig,
        ]
    );
    assert_eq!(session.snapshot().playback.slideshow.interval_secs, 1);

    let tick1 = session.dispatch(Command::SlideshowTick);
    assert!(tick1.contains(&Effect::ScheduleSlideshowTick { interval_ms: 1000 }));
    let tick2 = session.dispatch(Command::SlideshowTick);
    assert!(tick2.contains(&Effect::ScheduleSlideshowTick { interval_ms: 1000 }));
    let tick3 = session.dispatch(Command::SlideshowTick);
    assert_eq!(tick3, vec![Effect::ShowOsd(OsdHint::BoundaryLast)]);
    assert!(!session.snapshot().playback.slideshow.active);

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
    assert_eq!(session.snapshot().document.reading_mode, toggled_mode);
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
    assert!(session.snapshot().playback.animation.playing);
    assert!(session.snapshot().playback.slideshow.active);

    // Hitting HitFirst or out-of-range NavJump does not move pages, so active ticks stay running.
    let boundary = session.dispatch(Command::NavPrev);
    assert_eq!(boundary, vec![Effect::ShowOsd(OsdHint::BoundaryFirst)]);
    assert!(session.snapshot().playback.animation.playing);
    assert!(session.snapshot().playback.slideshow.active);

    assert!(session.dispatch(Command::NavJump(999)).is_empty());
    assert!(session.snapshot().playback.animation.playing);
    assert!(session.snapshot().playback.slideshow.active);

    // Actual navigation (Moved) stops active ticks cleanly.
    let moved = session.dispatch(Command::NavNext);
    assert!(moved.iter().any(|e| matches!(e, Effect::Decode { .. })));
    assert!(!session.snapshot().playback.animation.playing);
    assert!(!session.snapshot().playback.slideshow.active);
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
