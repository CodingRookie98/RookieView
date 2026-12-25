// SPDX-License-Identifier: GPL-3.0-only
//! Behavioral contract tests for `rv_core::ViewerSession`, `Command`, `Effect`, and `LoadState`.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{
    Command, DecodedImage, DocumentList, Effect, FormatKind, ImageError, ImageTransform, LoadState,
    ViewMode, ViewSnapshot, ViewerSession,
};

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
fn from_document_list_emits_initial_decode_effect_and_enters_loading() {
    let list = make_list(&["a.png", "b.png", "c.png"], Some(1));
    let (session, effects) = ViewerSession::from_document_list(list);

    assert_eq!(effects.len(), 1);
    let Effect::Decode { id, path } = &effects[0] else {
        panic!("expected Effect::Decode, got {effects:?}");
    };
    assert_eq!(path, &PathBuf::from("b.png"));

    let snap: ViewSnapshot<'_> = session.snapshot();
    assert!(matches!(snap.state, LoadState::Loading(load_id) if *load_id == *id));
    assert_eq!(snap.startup_error, None);
    assert_eq!(snap.document.file_name.as_deref(), Some("b.png"));
    assert_eq!(snap.position, Some((2, 3)));
    assert_eq!(snap.display_dimensions, None);
    assert_eq!(snap.transform, ImageTransform::new());
    assert_eq!(snap.viewport.mode(), ViewMode::Fit);
    assert!(snap.document.has_list);
}

#[test]
fn on_decoded_ignores_stale_load_id_after_rapid_navigation() {
    let list = make_list(&["1.png", "2.png", "3.png"], Some(0));
    let (mut session, effects1) = ViewerSession::from_document_list(list);
    let Effect::Decode { id: id1, .. } = effects1[0] else {
        panic!("expected Effect::Decode");
    };

    let effects2 = session.dispatch(Command::NavNext);
    let Effect::Decode { id: id2, .. } = effects2[0] else {
        panic!("expected Effect::Decode");
    };
    let effects3 = session.dispatch(Command::NavNext);
    let Effect::Decode { id: id3, path: p3 } = &effects3[0] else {
        panic!("expected Effect::Decode");
    };

    assert_ne!(id1, id2);
    assert_ne!(id2, *id3);
    assert!(id1 < id2 && id2 < *id3);
    assert_eq!(p3, &PathBuf::from("3.png"));

    // Out-of-order stale results must be ignored and return false.
    assert!(!session.on_decoded(id1, Ok(make_image(100, 100))));
    assert!(!session.on_decoded(id2, Err(ImageError::Decode("stale failure".into()))));

    let snap_still_loading = session.snapshot();
    assert!(matches!(
        snap_still_loading.state,
        LoadState::Loading(current) if *current == *id3
    ));
    assert_eq!(snap_still_loading.display_dimensions, None);

    // Matching LoadId transitions to Ready.
    let img3 = make_image(800, 600);
    assert!(session.on_decoded(*id3, Ok(Arc::clone(&img3))));
    let snap_ready = session.snapshot();
    assert!(matches!(
        snap_ready.state,
        LoadState::Ready { id, image } if *id == *id3 && Arc::ptr_eq(image, &img3)
    ));
    assert_eq!(snap_ready.display_dimensions, Some((800, 600)));

    // Late arrival after already Ready must also be ignored.
    assert!(!session.on_decoded(*id3, Ok(make_image(10, 10))));
    assert_eq!(session.snapshot().display_dimensions, Some((800, 600)));
}

#[test]
fn navigation_resets_transform_viewport_and_clears_error_on_recovery() {
    let list = make_list(&["bad.png", "good.png", "third.png"], Some(1));
    let (mut session, effects1) = ViewerSession::from_document_list(list);
    let Effect::Decode { id: id1, .. } = effects1[0] else {
        panic!("expected Effect::Decode");
    };

    assert!(
        session
            .dispatch(Command::ViewResize {
                width: 1000.0,
                height: 800.0,
            })
            .is_empty()
    );
    assert!(session.on_decoded(id1, Ok(make_image(2000, 1000))));
    session.dispatch(Command::RotateCw);
    session.dispatch(Command::FlipHorizontal);
    session.dispatch(Command::ViewActualSize);
    session.dispatch(Command::ViewPanBy { dx: 50.0, dy: 30.0 });
    assert_ne!(session.snapshot().transform, ImageTransform::new());
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Free);

    // Navigate to bad.png -> resets transform & viewport immediately.
    let effects_prev = session.dispatch(Command::NavPrev);
    let Effect::Decode { id: id_bad, path } = &effects_prev[0] else {
        panic!("expected Effect::Decode");
    };
    assert_eq!(path, &PathBuf::from("bad.png"));
    let snap_loading_bad = session.snapshot();
    assert_eq!(snap_loading_bad.transform, ImageTransform::new());
    assert_eq!(snap_loading_bad.viewport.mode(), ViewMode::Fit);
    assert_eq!(snap_loading_bad.viewport.image_size(), (0, 0));

    // Decode fails -> Failed state, empty viewport image size, list preserved.
    assert!(session.on_decoded(*id_bad, Err(ImageError::Decode("corrupt".into()))));
    let snap_failed = session.snapshot();
    assert!(matches!(snap_failed.state, LoadState::Failed { id, .. } if *id == *id_bad));
    assert_eq!(snap_failed.display_dimensions, None);
    assert_eq!(snap_failed.viewport.image_size(), (0, 0));
    assert_eq!(snap_failed.position, Some((1, 3)));

    // Navigate to third.png -> clears Failed state and recovers cleanly.
    let effects_last = session.dispatch(Command::NavLast);
    let Effect::Decode {
        id: id_last,
        path: last_path,
    } = &effects_last[0]
    else {
        panic!("expected Effect::Decode");
    };
    assert_eq!(last_path, &PathBuf::from("third.png"));
    assert!(matches!(
        session.snapshot().state,
        LoadState::Loading(id) if *id == *id_last
    ));

    assert!(session.on_decoded(*id_last, Ok(make_image(1200, 900))));
    let snap_recovered = session.snapshot();
    assert!(matches!(snap_recovered.state, LoadState::Ready { .. }));
    assert_eq!(snap_recovered.display_dimensions, Some((1200, 900)));
    assert_eq!(snap_recovered.viewport.image_size(), (1200, 900));
    assert_eq!(snap_recovered.viewport.viewport_size(), (1000.0, 800.0));
}

#[test]
fn rotate_quarter_turn_updates_viewport_image_dimensions() {
    let list = make_list(&["photo.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Effect::Decode");
    };
    session.dispatch(Command::ViewResize {
        width: 800.0,
        height: 800.0,
    });
    assert!(session.on_decoded(id, Ok(make_image(1600, 800))));
    assert_eq!(session.snapshot().viewport.image_size(), (1600, 800));
    assert_eq!(session.snapshot().display_dimensions, Some((1600, 800)));

    assert!(session.dispatch(Command::RotateCw).is_empty());
    assert_eq!(session.snapshot().viewport.image_size(), (800, 1600));
    assert_eq!(session.snapshot().display_dimensions, Some((800, 1600)));
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Fit);
    assert!((session.snapshot().viewport.zoom() - 0.5).abs() < 1e-4);

    assert!(session.dispatch(Command::RotateCcw).is_empty());
    assert_eq!(session.snapshot().viewport.image_size(), (1600, 800));
    assert_eq!(session.snapshot().display_dimensions, Some((1600, 800)));
}

#[test]
fn flip_and_rotate_emit_no_decode_effect_and_update_snapshot_transform() {
    let list = make_list(&["photo.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Effect::Decode");
    };
    assert!(session.on_decoded(id, Ok(make_image(400, 200))));

    assert!(session.dispatch(Command::FlipHorizontal).is_empty());
    assert!(session.dispatch(Command::FlipVertical).is_empty());
    assert!(session.dispatch(Command::RotateCw).is_empty());

    let snap: ViewSnapshot<'_> = session.snapshot();
    assert!(snap.transform.is_flip_horizontal());
    assert!(snap.transform.is_flip_vertical());
    assert_eq!(snap.transform.rotation(), 90);
    assert_eq!(snap.display_dimensions, Some((200, 400)));

    assert!(session.dispatch(Command::ResetTransform).is_empty());
    let reset_snap = session.snapshot();
    assert_eq!(reset_snap.transform, ImageTransform::new());
    assert_eq!(reset_snap.display_dimensions, Some((400, 200)));
    assert_eq!(reset_snap.viewport.image_size(), (400, 200));
}

#[test]
fn view_zoom_pan_fit_actual_resize_update_viewport_through_commands() {
    let list = make_list(&["large.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Effect::Decode");
    };
    assert!(session.on_decoded(id, Ok(make_image(4000, 2000))));

    assert!(
        session
            .dispatch(Command::ViewResize {
                width: 1000.0,
                height: 800.0,
            })
            .is_empty()
    );
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Fit);
    assert!((session.snapshot().viewport.zoom() - 0.25).abs() < 1e-4);

    assert!(session.dispatch(Command::ViewActualSize).is_empty());
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Free);
    assert_eq!(session.snapshot().viewport.zoom(), 1.0);

    let offset_before_pan = session.snapshot().viewport.offset();
    assert!(
        session
            .dispatch(Command::ViewPanBy {
                dx: 100.0,
                dy: -50.0,
            })
            .is_empty()
    );
    assert_ne!(session.snapshot().viewport.offset(), offset_before_pan);

    assert!(
        session
            .dispatch(Command::ViewZoomAt {
                notches: 2.0,
                cursor_x: 500.0,
                cursor_y: 400.0,
            })
            .is_empty()
    );
    assert!(session.snapshot().viewport.zoom() > 1.0);

    assert!(session.dispatch(Command::ViewFit).is_empty());
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Fit);
    assert!((session.snapshot().viewport.zoom() - 0.25).abs() < 1e-4);
}

#[test]
fn fullscreen_and_open_dialog_commands_emit_corresponding_effects() {
    let mut session = ViewerSession::empty();

    assert_eq!(
        session.dispatch(Command::RequestOpenFileDialog),
        vec![Effect::OpenFileDialog]
    );
    assert_eq!(
        session.dispatch(Command::ToggleFullscreen),
        vec![Effect::ToggleFullscreen]
    );
    assert_eq!(
        session.dispatch(Command::ExitFullscreen),
        vec![Effect::ExitFullscreen]
    );
}

#[test]
fn empty_session_navigation_is_noop() {
    let mut session = ViewerSession::empty();
    for cmd in [
        Command::NavNext,
        Command::NavPrev,
        Command::NavFirst,
        Command::NavLast,
        Command::NavStep(3),
        Command::NavStep(-2),
        Command::NavJump(0),
    ] {
        assert!(session.dispatch(cmd).is_empty());
    }

    let snap: ViewSnapshot<'_> = session.snapshot();
    assert!(matches!(snap.state, LoadState::Empty));
    assert_eq!(snap.startup_error, None);
    assert_eq!(snap.document.file_name, None);
    assert_eq!(snap.position, None);
    assert_eq!(snap.display_dimensions, None);
    assert!(!snap.document.has_list);

    // Empty DocumentList also stays Empty and ignores navigation.
    let (mut empty_dir_session, effects) =
        ViewerSession::from_document_list(DocumentList::from_paths(vec![], None));
    assert!(effects.is_empty());
    assert!(empty_dir_session.snapshot().document.has_list);
    assert!(matches!(
        empty_dir_session.snapshot().state,
        LoadState::Empty
    ));
    assert!(empty_dir_session.dispatch(Command::NavNext).is_empty());
}

#[test]
fn cancelled_decode_result_is_ignored_without_entering_failed_state() {
    let list = make_list(&["a.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Effect::Decode");
    };

    assert!(!session.on_decoded(id, Err(ImageError::Cancelled)));

    let snap: ViewSnapshot<'_> = session.snapshot();
    assert!(matches!(snap.state, LoadState::Loading(current) if *current == id));
    assert_eq!(snap.startup_error, None);
}

#[test]
fn startup_error_is_reported_in_snapshot_and_cleared_by_open_list_or_path() {
    let mut session = ViewerSession::from_startup_error(ImageError::Unsupported("bad ext".into()));
    let snap: ViewSnapshot<'_> = session.snapshot();
    assert!(matches!(snap.state, LoadState::Empty));
    assert!(snap.startup_error.is_some());
    assert!(!snap.document.has_list);

    let effects = session.dispatch(Command::OpenPath(PathBuf::from("single.png")));
    assert_eq!(effects.len(), 1);
    let Effect::Decode { id: id1, path } = &effects[0] else {
        panic!("expected Effect::Decode");
    };
    assert_eq!(path, &PathBuf::from("single.png"));

    let snap_after_open = session.snapshot();
    assert_eq!(snap_after_open.startup_error, None);
    assert!(snap_after_open.document.has_list);
    assert_eq!(snap_after_open.position, Some((1, 1)));
    assert_eq!(
        snap_after_open.document.file_name.as_deref(),
        Some("single.png")
    );
    assert!(matches!(snap_after_open.state, LoadState::Loading(id) if *id == *id1));

    // Replacing list via with_open_list keeps LoadId monotonic so id1 becomes stale.
    let effects_list = session.with_open_list(make_list(&["x.png", "y.png"], Some(1)));
    let Effect::Decode { id: id2, path: p2 } = &effects_list[0] else {
        panic!("expected Effect::Decode");
    };
    assert!(*id1 < *id2);
    assert_eq!(p2, &PathBuf::from("y.png"));
    assert!(!session.on_decoded(*id1, Ok(make_image(10, 10))));
    assert!(session.on_decoded(*id2, Ok(make_image(20, 30))));
    assert_eq!(session.snapshot().display_dimensions, Some((20, 30)));
}

#[test]
fn out_of_range_jump_and_transform_while_not_ready_are_noops() {
    let list = make_list(&["a.png", "b.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Effect::Decode");
    };

    // Transform while Loading is a no-op.
    assert!(session.dispatch(Command::RotateCw).is_empty());
    assert_eq!(session.snapshot().transform, ImageTransform::new());

    // Out-of-range NavJump is a no-op and preserves current state & LoadId.
    assert!(session.dispatch(Command::NavJump(99)).is_empty());
    assert!(matches!(
        session.snapshot().state,
        LoadState::Loading(current) if *current == id
    ));
    assert_eq!(session.snapshot().position, Some((1, 2)));
}
