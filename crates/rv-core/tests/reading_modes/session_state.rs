// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use rv_core::{
    AppConfig, Command, DocumentList, Effect, LoadId, NavBoundaryPolicy, NavOutcome, OverlayState,
    ReadingMode, ResampleFilterKind, SortOrder, UpdateChannel, UpdateInfo, UpdateState,
    ViewerSession,
};

use super::support::{TempDir, make_image, make_list};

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
    assert_eq!(session.snapshot().chrome.overlay, OverlayState::Exif);
    session.dispatch(Command::OpenContextMenu { x: 12.0, y: 34.0 });
    assert_eq!(
        session.snapshot().chrome.overlay,
        OverlayState::ContextMenu { x: 12.0, y: 34.0 }
    );
    session.dispatch(Command::CloseOverlays);
    assert_eq!(session.snapshot().chrome.overlay, OverlayState::None);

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
    assert!(session.snapshot().chrome.always_on_top);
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
        session.snapshot().config.resample_filter,
        ResampleFilterKind::Bilinear
    );

    assert_eq!(
        session.dispatch(Command::CheckForUpdates { manual: true }),
        vec![Effect::FetchUpdateManifest { manual: true }]
    );
    assert_eq!(session.snapshot().update.state, &UpdateState::Checking);
    session.on_update_state(UpdateState::Available(UpdateInfo {
        version: "0.2.0".into(),
        channel: UpdateChannel::Stable,
        release_notes_url: "https://example.invalid".into(),
        assets: BTreeMap::new(),
        notes: None,
    }));
    assert!(!session.snapshot().update.notice_dismissed);
    session.dispatch(Command::DismissUpdateNotice);
    assert!(session.snapshot().update.notice_dismissed);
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
    assert_eq!(snap.document.folder_name.as_deref(), Some("MangaVol1"));
    assert_eq!(snap.document.current_path, Some(p1.as_path()));
    assert_eq!(snap.document.files.len(), 2);
    assert_eq!(snap.document.current_index, Some(0));
    assert!(snap.chrome.exif_visible);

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
    assert_eq!(
        snap2.document.secondary_file_name.as_deref(),
        Some("002.png")
    );
    assert_eq!(
        snap2
            .document
            .secondary_metadata
            .map(|m| m.file_name.as_str()),
        Some("002.png")
    );

    // OpenContextMenu / CloseOverlays do not clobber independent exif_visible state.
    session.dispatch(Command::OpenContextMenu { x: 1.0, y: 2.0 });
    assert!(session.snapshot().chrome.exif_visible);
    session.dispatch(Command::CloseOverlays);
    assert!(session.snapshot().chrome.exif_visible);
    session.dispatch(Command::ToggleExifOverlay);
    assert!(!session.snapshot().chrome.exif_visible);

    // OpenPaths opens multi-file list cleanly.
    let open_effects = session.dispatch(Command::OpenPaths(vec![p2, p1]));
    assert!(
        open_effects
            .iter()
            .any(|e| matches!(e, Effect::Decode { .. }))
    );
    assert_eq!(
        session.snapshot().document.file_name.as_deref(),
        Some("002.png")
    );
    assert_eq!(session.snapshot().position, Some((1, 2)));
}
