// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::path::PathBuf;

use rv_core::{
    AppConfig, Command, DocumentList, Effect, ImageError, LoadId, LoadState, PageSlot, ReadingMode,
    ViewerSession,
};

use super::support::{TempDir, make_image, make_list};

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
    assert_eq!(snap.document.file_name.as_deref(), Some("001.png"));
    assert_eq!(
        snap.document.secondary_file_name.as_deref(),
        Some("002.png")
    );
    assert_eq!(
        snap.document.metadata.map(|m| m.file_name.as_str()),
        Some("001.png")
    );
    assert_eq!(
        snap.document
            .secondary_metadata
            .map(|m| m.file_name.as_str()),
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
    assert_eq!(snap0.document.spread_group_index, Some(0));
    assert_eq!(snap0.document.spread_group_count, 4);
    assert_eq!(snap0.document.spread_position, Some((1, 4)));
    assert_eq!(snap0.document.secondary_file_name, None);

    session.dispatch(Command::NavNext);
    let snap1 = session.snapshot();
    assert_eq!(snap1.document.spread_group_index, Some(1));
    assert_eq!(snap1.document.spread_group_count, 4);
    assert_eq!(snap1.document.file_name.as_deref(), Some("02.png"));
    assert_eq!(
        snap1.document.secondary_file_name.as_deref(),
        Some("03.bmp")
    );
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
    assert!(session.snapshot().document.metadata.is_none());
    assert!(session.snapshot().document.secondary_metadata.is_none());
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
    assert_eq!(snap.document.file_name.as_deref(), Some("01.jpg"));
    assert_eq!(snap.document.secondary_file_name.as_deref(), Some("02.png"));
    assert_eq!(
        snap.document.metadata.map(|m| m.file_name.as_str()),
        Some("01.jpg")
    );
    assert_eq!(
        snap.document
            .secondary_metadata
            .map(|m| m.file_name.as_str()),
        Some("02.png")
    );
}
