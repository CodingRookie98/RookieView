// SPDX-License-Identifier: GPL-3.0-only
//! BL-064 contracts: ViewerSession collapses paired RAW+JPEG companions in DocumentList
//! according to `group_paired_files` and `grouping_preference`.

use std::path::{Path, PathBuf};

use rv_core::{
    AppConfig, BookmarkEntry, Command, DocumentList, Effect, GroupingPreference, SortOrder,
    ViewerSession,
};

fn paths(items: &[&str]) -> Vec<PathBuf> {
    items.iter().map(PathBuf::from).collect()
}

fn sample_paths() -> Vec<PathBuf> {
    paths(&[
        "album/a.jpg",
        "album/pair.cr2",
        "album/pair.jpg",
        "album/z.png",
    ])
}

#[test]
fn session_collapses_paired_companions_on_open_and_skips_them_during_navigation() {
    let cfg = AppConfig {
        group_paired_files: true,
        grouping_preference: GroupingPreference::JpegFirst,
        ..AppConfig::default()
    };
    let (mut session, effects) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(sample_paths(), Some(0)),
        cfg,
    );
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::Decode { path, .. },
            Effect::ExtractMetadata { .. }
        ] if path == Path::new("album/a.jpg")
    ));

    let snap = session.snapshot();
    assert_eq!(
        snap.document.files,
        paths(&["album/a.jpg", "album/pair.jpg", "album/z.png"]).as_slice()
    );
    assert_eq!(snap.position, Some((1, 3)));

    let _ = session.dispatch(Command::NavNext);
    let snap = session.snapshot();
    assert_eq!(
        snap.document.current_path,
        Some(Path::new("album/pair.jpg"))
    );
    assert_eq!(snap.position, Some((2, 3)));

    let _ = session.dispatch(Command::NavNext);
    let snap = session.snapshot();
    assert_eq!(snap.document.current_path, Some(Path::new("album/z.png")));
    assert_eq!(snap.position, Some((3, 3)));

    let _ = session.dispatch(Command::NavPrev);
    let snap = session.snapshot();
    assert_eq!(
        snap.document.current_path,
        Some(Path::new("album/pair.jpg"))
    );
    assert_eq!(snap.position, Some((2, 3)));
}

#[test]
fn opening_hidden_companion_directly_selects_group_primary_and_hides_companion() {
    let cfg = AppConfig {
        group_paired_files: true,
        grouping_preference: GroupingPreference::JpegFirst,
        ..AppConfig::default()
    };
    // Index 1 is `album/pair.cr2`, which is hidden under JpegFirst.
    let (session, effects) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(sample_paths(), Some(1)),
        cfg,
    );
    assert!(
        effects.iter().any(
            |eff| matches!(eff, Effect::Decode { path, .. } if path == Path::new("album/pair.jpg"))
        ),
        "opening hidden pair.cr2 must decode primary pair.jpg, got {effects:?}"
    );
    let snap = session.snapshot();
    assert_eq!(
        snap.document.files,
        paths(&["album/a.jpg", "album/pair.jpg", "album/z.png"]).as_slice()
    );
    assert_eq!(
        snap.document.current_path,
        Some(Path::new("album/pair.jpg"))
    );
    assert_eq!(snap.document.current_index, Some(1));
}

#[test]
fn switching_preference_and_toggling_grouping_reprojects_list_and_reloads_when_primary_changes() {
    let cfg = AppConfig {
        group_paired_files: true,
        grouping_preference: GroupingPreference::JpegFirst,
        ..AppConfig::default()
    };
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(sample_paths(), Some(2)),
        cfg,
    );
    assert_eq!(
        session.snapshot().document.current_path,
        Some(Path::new("album/pair.jpg"))
    );

    // Switch to RawFirst while on pair.jpg -> primary switches to pair.cr2 + re-decodes.
    let pref_effects =
        session.dispatch(Command::SetGroupingPreference(GroupingPreference::RawFirst));
    assert!(pref_effects.contains(&Effect::PersistConfig));
    assert!(
        pref_effects.iter().any(
            |eff| matches!(eff, Effect::Decode { path, .. } if path == Path::new("album/pair.cr2"))
        ),
        "expected Decode for album/pair.cr2, got {pref_effects:?}"
    );

    let snap = session.snapshot();
    assert_eq!(
        snap.document.files,
        paths(&["album/a.jpg", "album/pair.cr2", "album/z.png"]).as_slice()
    );
    assert_eq!(
        snap.document.current_path,
        Some(Path::new("album/pair.cr2"))
    );
    assert_eq!(snap.document.current_index, Some(1));

    // Disable grouping -> restores full 4-item source list while keeping pair.cr2 selected.
    let toggle_off = session.dispatch(Command::SetGroupPairedFiles(false));
    assert_eq!(toggle_off, vec![Effect::PersistConfig]);
    let snap = session.snapshot();
    assert_eq!(snap.document.files, sample_paths().as_slice());
    assert_eq!(
        snap.document.current_path,
        Some(Path::new("album/pair.cr2"))
    );
    assert_eq!(snap.document.current_index, Some(1));
}

#[test]
fn sort_order_and_apply_config_and_bookmark_jump_stay_consistent_with_source_files() {
    let cfg = AppConfig {
        group_paired_files: true,
        grouping_preference: GroupingPreference::JpegFirst,
        ..AppConfig::default()
    };
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(sample_paths(), Some(0)),
        cfg,
    );

    assert_eq!(
        session.dispatch(Command::SetSortOrder(SortOrder::NameDesc)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().document.files,
        paths(&["album/z.png", "album/pair.jpg", "album/a.jpg"]).as_slice()
    );

    // Turning off grouping preserves NameDesc sort order across all 4 files.
    let _ = session.dispatch(Command::SetGroupPairedFiles(false));
    assert_eq!(
        session.snapshot().document.files,
        paths(&[
            "album/z.png",
            "album/pair.jpg",
            "album/pair.cr2",
            "album/a.jpg"
        ])
        .as_slice()
    );

    // apply_config re-projects when grouping flags change on an active list.
    session.apply_config(AppConfig {
        group_paired_files: true,
        grouping_preference: GroupingPreference::RawFirst,
        ..AppConfig::default()
    });
    assert_eq!(
        session.snapshot().document.files,
        paths(&["album/z.png", "album/pair.cr2", "album/a.jpg"]).as_slice()
    );

    // JumpBookmark targeting collapsed companion pair.jpg maps to visible primary pair.cr2
    // without losing the 3-item folder list.
    session.set_bookmarks(vec![BookmarkEntry {
        path: PathBuf::from("album/pair.jpg"),
        label: Some("pair.jpg".to_owned()),
        added_unix_secs: 1,
    }]);
    let jump_effects = session.dispatch(Command::JumpBookmark(0));
    assert!(
        jump_effects.iter().any(
            |eff| matches!(eff, Effect::Decode { path, .. } if path == Path::new("album/pair.cr2"))
        ),
        "bookmark jump on collapsed companion should decode visible primary pair.cr2, got {jump_effects:?}"
    );
    let snap = session.snapshot();
    assert_eq!(snap.document.files.len(), 3);
    assert_eq!(
        snap.document.current_path,
        Some(Path::new("album/pair.cr2"))
    );
}
