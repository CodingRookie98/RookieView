// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 T-1 pure-std domain contract tests: slideshow repeat/shuffle/transition,
//! in-memory images, Windows filename validation, rename state updates, and editor config.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rv_core::{
    AppConfig, BookmarkEntry, Command, DEFAULT_SLIDESHOW_INTERVAL_SECS, DecodedImage, DocumentList,
    Effect, FormatKind, ImageAdjustments, LoadState, OsdHint, RenameFilenameError, SlideshowState,
    SlideshowTransition, SortOrder, ViewMode, ViewerSession, validate_rename_filename,
};

fn make_list(names: &[&str], current: Option<usize>) -> DocumentList {
    let paths = names.iter().map(PathBuf::from).collect();
    DocumentList::from_paths(paths, current)
}

fn make_image(width: u32, height: u32) -> Arc<DecodedImage> {
    let rgba8 = vec![0; (width as usize) * (height as usize) * 4];
    Arc::new(DecodedImage::from_rgba8(
        width,
        height,
        rgba8,
        FormatKind::Png,
    ))
}

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "expected {expected}, got {actual}"
    );
}

fn current_index(session: &ViewerSession) -> usize {
    match session.snapshot().document.current_index {
        Some(index) => index,
        None => panic!("expected an active document index"),
    }
}

fn collect_ticks(session: &mut ViewerSession, ticks: usize) -> Vec<usize> {
    let mut visited = vec![current_index(session)];
    for _ in 0..ticks {
        let _ = session.dispatch(Command::SlideshowTick);
        visited.push(current_index(session));
    }
    visited
}

fn shuffled_session(seed: u64) -> ViewerSession {
    let config = AppConfig {
        slideshow_repeat: true,
        slideshow_shuffle: true,
        slideshow_transition: SlideshowTransition::Fade,
        ..AppConfig::default()
    };
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        make_list(&["e.png", "d.png", "c.png", "b.png", "a.png"], Some(0)),
        config,
    );
    session.set_slideshow_seed(seed);
    session
}

#[test]
fn slideshow_transition_variants_and_config_defaults_cover_v040() {
    assert_eq!(SlideshowTransition::default(), SlideshowTransition::None);
    let transitions = [
        SlideshowTransition::None,
        SlideshowTransition::Fade,
        SlideshowTransition::Slide,
        SlideshowTransition::Flip,
    ];
    for (index, left) in transitions.iter().enumerate() {
        for right in &transitions[index + 1..] {
            assert_ne!(left, right);
        }
    }

    let cfg = AppConfig::default();
    assert_eq!(cfg.slideshow_interval_secs, 3);
    assert_eq!(cfg.slideshow_interval_secs, DEFAULT_SLIDESHOW_INTERVAL_SECS);
    assert!(!cfg.slideshow_repeat);
    assert!(!cfg.slideshow_shuffle);
    assert_eq!(cfg.slideshow_transition, SlideshowTransition::None);
    assert_eq!(cfg.external_editor_path, None);

    let state = SlideshowState::default();
    assert!(!state.active);
    assert!(!state.repeat);
    assert!(!state.shuffle);
    assert_eq!(state.transition, SlideshowTransition::None);
    assert!(state.shuffle_deck.is_empty());
    assert_eq!(state.shuffle_cursor, 0);
}

#[test]
fn v040_commands_update_session_and_persist_config() {
    let mut session = ViewerSession::with_config(AppConfig::default());

    let effects = session.dispatch(Command::SetSlideshowRepeat(true));
    assert_eq!(
        effects,
        vec![
            Effect::ShowOsd(OsdHint::SlideshowRepeatChanged(true)),
            Effect::PersistConfig,
        ]
    );
    assert!(session.config().slideshow_repeat);
    assert!(session.snapshot().playback.slideshow.repeat);
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::SlideshowRepeatChanged(true))
    );
    assert!(session.config_for_persistence().slideshow_repeat);

    let effects = session.dispatch(Command::SetSlideshowShuffle(true));
    assert_eq!(
        effects,
        vec![
            Effect::ShowOsd(OsdHint::SlideshowShuffleChanged(true)),
            Effect::PersistConfig,
        ]
    );
    assert!(session.config().slideshow_shuffle);
    assert!(session.snapshot().playback.slideshow.shuffle);

    let effects = session.dispatch(Command::SetSlideshowTransition(SlideshowTransition::Flip));
    assert_eq!(
        effects,
        vec![
            Effect::ShowOsd(OsdHint::SlideshowTransitionChanged(
                SlideshowTransition::Flip
            )),
            Effect::PersistConfig,
        ]
    );
    assert_eq!(
        session.config().slideshow_transition,
        SlideshowTransition::Flip
    );
    assert_eq!(
        session.snapshot().playback.slideshow.transition,
        SlideshowTransition::Flip
    );

    let editor = PathBuf::from("C:/Tools/editor.exe");
    let effects = session.dispatch(Command::SetExternalEditorPath(Some(editor.clone())));
    assert_eq!(effects, vec![Effect::PersistConfig]);
    assert_eq!(session.config().external_editor_path, Some(editor.clone()));
    assert_eq!(
        session.config_for_persistence().external_editor_path,
        Some(editor)
    );

    let effects = session.dispatch(Command::SetExternalEditorPath(Some(PathBuf::new())));
    assert_eq!(effects, vec![Effect::PersistConfig]);
    assert_eq!(session.config().external_editor_path, None);

    let effects = session.dispatch(Command::SetExternalEditorPath(None));
    assert_eq!(effects, vec![Effect::PersistConfig]);
    assert_eq!(session.config().external_editor_path, None);
}

#[test]
fn slideshow_start_persists_interval_only_when_it_changes() {
    let config = AppConfig::default();
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png", "b.png"], Some(0)),
        config,
    );

    let effects = session.dispatch(Command::SlideshowStart { interval_secs: 5 });
    assert_eq!(
        effects,
        vec![
            Effect::ScheduleSlideshowTick { interval_ms: 5000 },
            Effect::PersistConfig,
        ]
    );
    assert_eq!(session.config().slideshow_interval_secs, 5);
    assert_eq!(session.config_for_persistence().slideshow_interval_secs, 5);
    assert_eq!(session.snapshot().playback.slideshow.interval_secs, 5);

    let effects = session.dispatch(Command::SlideshowStart { interval_secs: 5 });
    assert_eq!(
        effects,
        vec![Effect::ScheduleSlideshowTick { interval_ms: 5000 }]
    );

    let effects = session.dispatch(Command::SlideshowStart { interval_secs: 25 });
    assert_eq!(
        effects,
        vec![
            Effect::ScheduleSlideshowTick { interval_ms: 9000 },
            Effect::PersistConfig,
        ]
    );
    assert_eq!(session.config().slideshow_interval_secs, 9);

    let (mut default_session, _) =
        ViewerSession::from_document_list(make_list(&["a.png"], Some(0)));
    assert_eq!(
        default_session.dispatch(Command::SlideshowStart { interval_secs: 3 }),
        vec![Effect::ScheduleSlideshowTick { interval_ms: 3000 }]
    );
}

#[test]
fn slideshow_shuffle_is_deterministic_cycles_without_duplicates_and_keeps_sort_order() {
    let deck_a = SlideshowState::shuffled_deck(8, 3, 42);
    let deck_b = SlideshowState::shuffled_deck(8, 3, 42);
    assert_eq!(deck_a, deck_b);
    assert_eq!(deck_a.first(), Some(&3));
    let mut sorted_deck = deck_b;
    sorted_deck.sort_unstable();
    assert_eq!(sorted_deck, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    assert_ne!(
        SlideshowState::shuffled_deck(8, 0, 1),
        SlideshowState::shuffled_deck(8, 0, 2)
    );

    let seed = 0x5EED_1234_u64;
    let mut session = shuffled_session(seed);
    let start = session.dispatch(Command::SlideshowStart { interval_secs: 4 });
    assert!(start.contains(&Effect::ScheduleSlideshowTick { interval_ms: 4000 }));
    {
        let snap = session.snapshot();
        let state = snap.playback.slideshow;
        assert!(state.active);
        assert!(state.repeat);
        assert!(state.shuffle);
        assert_eq!(state.transition, SlideshowTransition::Fade);
        assert_eq!(state.shuffle_deck.len(), 5);
        assert_eq!(state.shuffle_deck.first(), Some(&0));
        assert_eq!(state.shuffle_cursor, 0);
    }
    let files_before = session.snapshot().document.files.to_vec();
    let sort_before = session.snapshot().document.sort_order;
    assert_eq!(sort_before, SortOrder::NameAsc);

    let visited = collect_ticks(&mut session, 12);
    assert_eq!(visited.len(), 13);
    for &index in &visited {
        assert!(index < 5, "unexpected slide index {index}");
    }
    for pair in visited.windows(2) {
        assert_ne!(pair[0], pair[1], "adjacent slides must never repeat");
    }
    for cycle in 0..2 {
        let mut chunk = visited[cycle * 5..cycle * 5 + 5].to_vec();
        chunk.sort_unstable();
        assert_eq!(
            chunk,
            vec![0, 1, 2, 3, 4],
            "cycle {cycle} must visit each slide once"
        );
    }
    assert_eq!(visited[4], visited[4]);
    assert_ne!(
        visited[4], visited[5],
        "repeat wrap must not duplicate the last slide"
    );
    assert_ne!(
        visited[9], visited[10],
        "repeat wrap must not duplicate the last slide"
    );
    assert!(session.snapshot().playback.slideshow.active);

    let replay = shuffled_session(seed);
    let mut replay = replay;
    let _ = replay.dispatch(Command::SlideshowStart { interval_secs: 4 });
    let replay_visited = collect_ticks(&mut replay, 12);
    assert_eq!(
        visited, replay_visited,
        "same seed must yield the same deck order"
    );
    assert_eq!(session.snapshot().document.files, files_before.as_slice());
    assert_eq!(session.snapshot().document.sort_order, sort_before);
    assert_eq!(replay.snapshot().document.files, files_before.as_slice());
}

#[test]
fn slideshow_repeat_and_shuffle_stop_and_single_item_rules() {
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png", "b.png", "c.png"], Some(0)),
        AppConfig::default(),
    );
    let _ = session.dispatch(Command::SlideshowStart { interval_secs: 2 });
    let first = session.dispatch(Command::SlideshowTick);
    assert!(first.contains(&Effect::ScheduleSlideshowTick { interval_ms: 2000 }));
    assert_eq!(current_index(&session), 1);
    let _ = session.dispatch(Command::SlideshowTick);
    assert_eq!(current_index(&session), 2);
    let stop = session.dispatch(Command::SlideshowTick);
    assert_eq!(stop, vec![Effect::ShowOsd(OsdHint::BoundaryLast)]);
    assert!(!session.snapshot().playback.slideshow.active);

    let (mut sequential, _) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png", "b.png", "c.png"], Some(0)),
        AppConfig {
            slideshow_repeat: true,
            ..AppConfig::default()
        },
    );
    let _ = sequential.dispatch(Command::SlideshowStart { interval_secs: 1 });
    let visited = collect_ticks(&mut sequential, 6);
    assert_eq!(visited, vec![0, 1, 2, 0, 1, 2, 0]);
    assert!(sequential.snapshot().playback.slideshow.active);
    assert!(
        sequential
            .snapshot()
            .playback
            .slideshow
            .shuffle_deck
            .is_empty()
    );

    let (mut shuffled, _) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png", "b.png", "c.png", "d.png"], Some(0)),
        AppConfig {
            slideshow_shuffle: true,
            ..AppConfig::default()
        },
    );
    shuffled.set_slideshow_seed(777);
    let _ = shuffled.dispatch(Command::SlideshowStart { interval_secs: 4 });
    let mut visited = vec![current_index(&shuffled)];
    for _ in 0..3 {
        let _ = shuffled.dispatch(Command::SlideshowTick);
        visited.push(current_index(&shuffled));
    }
    let mut sorted = visited.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1, 2, 3]);
    let stop = shuffled.dispatch(Command::SlideshowTick);
    assert_eq!(stop, vec![Effect::ShowOsd(OsdHint::BoundaryLast)]);
    assert!(!shuffled.snapshot().playback.slideshow.active);

    let (mut single, _) = ViewerSession::from_document_list_with_config(
        make_list(&["only.png"], Some(0)),
        AppConfig {
            slideshow_repeat: true,
            ..AppConfig::default()
        },
    );
    let _ = single.dispatch(Command::SlideshowStart { interval_secs: 2 });
    let effects = single.dispatch(Command::SlideshowTick);
    assert_eq!(
        effects,
        vec![Effect::ScheduleSlideshowTick { interval_ms: 2000 }]
    );
    assert!(single.snapshot().playback.slideshow.active);
    assert_eq!(current_index(&single), 0);
}

#[test]
fn slideshow_option_toggles_apply_to_an_active_slideshow() {
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png", "b.png", "c.png", "d.png"], Some(0)),
        AppConfig {
            slideshow_repeat: true,
            ..AppConfig::default()
        },
    );
    session.set_slideshow_seed(1234);
    let _ = session.dispatch(Command::SlideshowStart { interval_secs: 2 });
    let _ = session.dispatch(Command::SlideshowTick);
    assert_eq!(current_index(&session), 1);

    let _ = session.dispatch(Command::SetSlideshowShuffle(true));
    {
        let state = session.snapshot().playback.slideshow;
        assert!(state.shuffle);
        assert_eq!(state.shuffle_deck.len(), 4);
        assert_eq!(state.shuffle_deck.first(), Some(&1));
        assert_eq!(state.shuffle_cursor, 0);
    }
    let _ = session.dispatch(Command::SlideshowTick);
    let after_shuffle = current_index(&session);
    assert_ne!(after_shuffle, 1);

    let _ = session.dispatch(Command::SetSlideshowShuffle(false));
    {
        let state = session.snapshot().playback.slideshow;
        assert!(!state.shuffle);
        assert!(state.shuffle_deck.is_empty());
    }
    let _ = session.dispatch(Command::SlideshowTick);
    assert_eq!(current_index(&session), (after_shuffle + 1) % 4);
}

#[test]
fn open_memory_image_has_no_path_stops_playback_and_keeps_view_operations() {
    let (mut session, init) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png", "b.png"], Some(0)),
        AppConfig::default(),
    );
    let Effect::Decode { id: old_id, .. } = init[0] else {
        panic!("expected initial Decode effect");
    };
    assert!(session.on_decoded(old_id, Ok(make_image(40, 30))));
    assert!(!session.set_animation_info(old_id, 4, 40).is_empty());
    let _ = session.dispatch(Command::SlideshowStart { interval_secs: 2 });
    let _ = session.dispatch(Command::ViewResize {
        width: 800.0,
        height: 600.0,
    });
    let _ = session.dispatch(Command::SetImageAdjustments(ImageAdjustments {
        brightness: 15.0,
        ..ImageAdjustments::default()
    }));
    let _ = session.dispatch(Command::RotateCw);
    assert!(session.snapshot().playback.slideshow.active);
    assert!(session.snapshot().playback.animation.playing);

    let memory = make_image(400, 300);
    let label = "Clipboard image".to_owned();
    let effects = session.dispatch(Command::OpenMemoryImage {
        image: Arc::clone(&memory),
        label: label.clone(),
    });
    assert!(effects.is_empty());
    {
        let snap = session.snapshot();
        assert!(!snap.playback.slideshow.active);
        assert!(!snap.playback.animation.is_animated);
        assert!(!snap.playback.animation.playing);
        assert_eq!(snap.document.current_path, None);
        assert_eq!(snap.document.file_name.as_deref(), Some(label.as_str()));
        assert_eq!(snap.document.folder_name, None);
        assert!(snap.document.files.is_empty());
        assert_eq!(snap.document.current_index, None);
        assert!(!snap.document.has_list);
        assert_eq!(snap.position, None);
        assert_eq!(snap.document.metadata, None);
        match &snap.state {
            LoadState::Ready { id, image } => {
                assert_ne!(*id, old_id);
                assert!(Arc::ptr_eq(image, &memory));
            }
            other => panic!("expected Ready memory image, got {other:?}"),
        }
        assert!(matches!(snap.secondary_state, LoadState::Empty));
        assert_eq!(snap.effects.adjustments.brightness, 15.0);
    }

    let _ = session.dispatch(Command::ViewZoomTo(2.0));
    approx(session.snapshot().viewport.zoom(), 2.0);
    let _ = session.dispatch(Command::RotateCw);
    assert_eq!(session.snapshot().transform.rotation(), 90);
    assert_eq!(session.snapshot().display_dimensions, Some((300, 400)));
    let _ = session.dispatch(Command::SetImageAdjustments(ImageAdjustments {
        brightness: 25.0,
        contrast: -10.0,
        ..ImageAdjustments::default()
    }));
    assert_eq!(session.snapshot().effects.adjustments.brightness, 25.0);
    let _ = session.dispatch(Command::ViewFit);
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Fit);
    let _ = session.dispatch(Command::FlipHorizontal);
    assert!(session.snapshot().transform.is_flip_horizontal());
    let _ = session.dispatch(Command::ViewZoomTo(1.5));
    approx(session.snapshot().viewport.zoom(), 1.5);
    let _ = session.dispatch(Command::ResetImageAdjustments);
    assert!(session.snapshot().effects.adjustments.is_identity());
    assert!(session.dispatch(Command::SlideshowTick).is_empty());
    assert!(session.dispatch(Command::AnimNextFrame).is_empty());

    let _ = session.dispatch(Command::OpenPath(PathBuf::from("disk.png")));
    let snap = session.snapshot();
    assert_eq!(snap.document.file_name.as_deref(), Some("disk.png"));
    assert_eq!(snap.document.current_path, Some(Path::new("disk.png")));
    assert!(snap.document.has_list);
    assert_eq!(snap.document.current_index, Some(0));
}

#[test]
fn open_memory_image_fences_stale_disk_decodes() {
    let (mut session, init) = ViewerSession::from_document_list_with_config(
        make_list(&["a.png"], Some(0)),
        AppConfig::default(),
    );
    let Effect::Decode { id: pending, .. } = init[0] else {
        panic!("expected initial Decode effect");
    };
    let memory = make_image(20, 10);
    let _ = session.dispatch(Command::OpenMemoryImage {
        image: Arc::clone(&memory),
        label: "Pasted".to_owned(),
    });
    assert!(!session.on_decoded(pending, Ok(make_image(99, 99))));
    assert!(matches!(session.snapshot().state, LoadState::Ready { .. }));
    assert_eq!(
        session.snapshot().document.file_name.as_deref(),
        Some("Pasted")
    );
    assert!(!session.on_secondary_decoded(pending, Ok(make_image(99, 99))));
}

#[test]
fn validate_rename_filename_enforces_windows_rules() {
    for valid in [
        "photo.png",
        "my photo (1).jpg",
        "a..b.png",
        "CONSOLE.png",
        "COM10.png",
        "prn_logo.jpg",
        "图像.png",
        ".hidden",
        "COM0.png",
        "LPT10.png",
        "NULL",
        "CON_1.png",
        "auxiliary.jpg",
        "CONIN.png",
        "CONOUT.png",
        "CONIN$1.png",
        "CONOUT$_backup.png",
        "LPT0.png",
        "COM\u{00B9}0.png",
        "LPT\u{00B2}3.png",
        "COM\u{2074}.png",
        "LPT\u{2074}.png",
    ] {
        assert_eq!(
            validate_rename_filename(valid),
            Ok(()),
            "expected valid filename: {valid}"
        );
    }

    assert_eq!(
        validate_rename_filename(""),
        Err(RenameFilenameError::Empty)
    );
    assert_eq!(
        validate_rename_filename("."),
        Err(RenameFilenameError::DotEntry)
    );
    assert_eq!(
        validate_rename_filename(".."),
        Err(RenameFilenameError::DotEntry)
    );

    for invalid in [
        "a/b.png",
        "a\\b.png",
        "../escape.png",
        "dir/..",
        "C:\\temp\\x.png",
    ] {
        assert_eq!(
            validate_rename_filename(invalid),
            Err(RenameFilenameError::PathSeparator),
            "expected separator rejection: {invalid}"
        );
    }

    for reserved in [
        "CON",
        "con",
        "Con.txt",
        "PRN",
        "prn.log",
        "AUX",
        "NUL",
        "nul.jpg",
        "COM1",
        "com9.txt",
        "COM5.png",
        "LPT1",
        "lpt9",
        "LPT3.jpg",
        "CON .txt",
        "CONIN$",
        "conin$",
        "ConIn$.png",
        "CONIN$ .jpg",
        "CONOUT$",
        "conout$",
        "ConOut$.webp",
        "CONOUT$ .png",
        "COM\u{00B9}",
        "com\u{00B9}",
        "Com\u{00B9}.png",
        "COM\u{00B9} .jpg",
        "COM\u{00B2}",
        "com\u{00B2}.webp",
        "COM\u{00B2} .png",
        "COM\u{00B3}",
        "com\u{00B3}.jpg",
        "COM\u{00B3} .bmp",
        "LPT\u{00B9}",
        "lpt\u{00B9}",
        "Lpt\u{00B9}.png",
        "LPT\u{00B9} .jpg",
        "LPT\u{00B2}",
        "lpt\u{00B2}.webp",
        "LPT\u{00B2} .png",
        "LPT\u{00B3}",
        "lpt\u{00B3}.jpg",
        "LPT\u{00B3} .bmp",
    ] {
        assert_eq!(
            validate_rename_filename(reserved),
            Err(RenameFilenameError::ReservedDeviceName),
            "expected reserved device rejection: {reserved}"
        );
    }

    for (invalid, bad_char) in [
        ("a<b.png", '<'),
        ("a>b.png", '>'),
        ("a:b.png", ':'),
        ("a\"b.png", '"'),
        ("a|b.png", '|'),
        ("a?b.png", '?'),
        ("a*b.png", '*'),
        ("a\u{0}b.png", '\u{0}'),
        ("tab\tname.png", '\t'),
    ] {
        assert_eq!(
            validate_rename_filename(invalid),
            Err(RenameFilenameError::InvalidCharacter(bad_char)),
            "expected invalid character rejection: {invalid:?}"
        );
    }

    for trailing in [
        "photo.",
        "photo ",
        "photo.png.",
        "photo.png ",
        ".. ",
        "name. .",
    ] {
        assert_eq!(
            validate_rename_filename(trailing),
            Err(RenameFilenameError::TrailingDotOrSpace),
            "expected trailing dot/space rejection: {trailing:?}"
        );
    }
}

#[test]
fn document_list_rename_at_preserves_index_and_rejects_invalid_slots() {
    let mut list = make_list(&["a.png", "b.png", "c.png"], Some(1));
    assert!(list.rename_at(1, PathBuf::from("z.png")));
    assert_eq!(
        list.files(),
        &[
            PathBuf::from("a.png"),
            PathBuf::from("z.png"),
            PathBuf::from("c.png"),
        ]
    );
    assert_eq!(list.current_index(), Some(1));
    assert_eq!(list.current(), Some(Path::new("z.png")));
    assert_eq!(list.file_name().as_deref(), Some("z.png"));
    assert_eq!(list.position(), Some((2, 3)));

    let before = list.clone();
    assert!(!list.rename_at(3, PathBuf::from("x.png")));
    assert!(!list.rename_at(0, PathBuf::new()));
    assert_eq!(list, before);
}

#[test]
fn apply_rename_result_preserves_current_index_and_updates_matching_bookmark() {
    let (mut session, init) = ViewerSession::from_document_list_with_config(
        make_list(&["dir/a.png", "dir/b.png", "dir/c.png"], Some(1)),
        AppConfig::default(),
    );
    let Effect::Decode { id, .. } = init[0] else {
        panic!("expected initial Decode effect");
    };
    assert!(session.on_decoded(id, Ok(make_image(100, 50))));
    let _ = session.dispatch(Command::ViewResize {
        width: 500.0,
        height: 400.0,
    });
    let _ = session.dispatch(Command::ViewZoomTo(1.5));
    let zoom_before = session.snapshot().viewport.zoom();
    approx(zoom_before, 1.5);
    session.set_bookmarks(vec![
        BookmarkEntry {
            path: PathBuf::from("dir/a.png"),
            label: Some("first".to_owned()),
            added_unix_secs: 1,
        },
        BookmarkEntry {
            path: PathBuf::from("dir/b.png"),
            label: Some("Bookmark B".to_owned()),
            added_unix_secs: 2,
        },
        BookmarkEntry {
            path: PathBuf::from("other/b.png"),
            label: None,
            added_unix_secs: 3,
        },
    ]);

    let effects = session.apply_rename_result(Path::new("dir/b.png"), Path::new("dir/z.png"));
    assert_eq!(effects, vec![Effect::PersistBookmarks]);
    {
        let snap = session.snapshot();
        assert_eq!(
            snap.document.files,
            [
                PathBuf::from("dir/a.png"),
                PathBuf::from("dir/z.png"),
                PathBuf::from("dir/c.png"),
            ]
            .as_slice()
        );
        assert_eq!(snap.document.current_index, Some(1));
        assert_eq!(snap.document.current_path, Some(Path::new("dir/z.png")));
        assert_eq!(snap.document.file_name.as_deref(), Some("z.png"));
        assert_eq!(snap.position, Some((2, 3)));
        assert!(matches!(snap.state, LoadState::Ready { .. }));
        approx(snap.viewport.zoom(), zoom_before);
        assert_eq!(snap.bookmarks.len(), 3);
        assert_eq!(snap.bookmarks[0].path, PathBuf::from("dir/a.png"));
        assert_eq!(snap.bookmarks[1].path, PathBuf::from("dir/z.png"));
        assert_eq!(snap.bookmarks[1].label.as_deref(), Some("Bookmark B"));
        assert_eq!(snap.bookmarks[2].path, PathBuf::from("other/b.png"));
    }

    assert!(
        session
            .apply_rename_result(Path::new("dir/z.png"), Path::new("dir/z.png"))
            .is_empty()
    );
    assert!(
        session
            .apply_rename_result(Path::new("dir/missing.png"), Path::new("dir/x.png"))
            .is_empty()
    );

    let _ = session.dispatch(Command::SetSortOrder(SortOrder::NameAsc));
    assert_eq!(
        session.snapshot().document.files,
        [
            PathBuf::from("dir/a.png"),
            PathBuf::from("dir/c.png"),
            PathBuf::from("dir/z.png"),
        ]
        .as_slice()
    );
    let effects = session.apply_rename_result(Path::new("dir/c.png"), Path::new("dir/y.png"));
    assert!(effects.is_empty());
    assert_eq!(
        session.snapshot().document.files[1],
        PathBuf::from("dir/y.png")
    );
}
