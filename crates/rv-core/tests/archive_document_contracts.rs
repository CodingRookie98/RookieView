// SPDX-License-Identifier: GPL-3.0-only
//! Wave 1B archive document-list, grouping, sorting, and session safety tests.

use std::path::{Path, PathBuf};

use rv_core::{
    AppConfig, ArchiveEntryId, ArchiveFormat, ArchiveGroupMode, Command, DocumentList, DocumentRef,
    Effect, ImageError, NaturalComparator, NaturalSortMode, NavBoundaryPolicy, NavOutcome,
    SortOrder, UnicodeNaturalComparator, ViewerSession,
};

fn member(archive: &str, chain: &[u64], id: u64, name: &str, parent: &str) -> DocumentRef {
    member_with_meta(archive, chain, id, name, parent, Some(100), Some(1_000))
}

fn member_with_meta(
    archive: &str,
    chain: &[u64],
    id: u64,
    name: &str,
    parent: &str,
    size_hint: Option<u64>,
    modified_unix_secs: Option<i64>,
) -> DocumentRef {
    DocumentRef::ArchiveMember {
        archive_path: PathBuf::from(archive),
        nested_chain: chain.iter().copied().map(ArchiveEntryId).collect(),
        entry_id: ArchiveEntryId(id),
        raw_name: name.as_bytes().to_vec(),
        display_name: name.to_owned(),
        logical_parent: parent.to_owned(),
        archive_format: ArchiveFormat::Zip,
        size_hint,
        modified_unix_secs,
        is_encrypted: false,
    }
}

fn archive_list() -> DocumentList {
    DocumentList::from_documents(
        vec![
            member("book.cbz", &[], 1, "001.jpg", ""),
            member("book.cbz", &[], 2, "002.jpg", ""),
            member("outer.cbz", &[9], 3, "003.jpg", "inner.cb7"),
        ],
        Some(0),
    )
}

#[test]
fn archive_document_list_navigation_never_exposes_disk_paths() {
    let mut list = archive_list();
    assert!(list.is_archive_session());
    assert_eq!(list.current_path(), None);
    assert!(list.docs().iter().all(DocumentRef::is_archive_member));
    assert_eq!(list.len(), 3);
    assert_eq!(list.position(), Some((1, 3)));
    assert_eq!(
        list.current_doc().map(DocumentRef::display_name),
        Some("001.jpg")
    );

    assert_eq!(
        list.next_doc().map(DocumentRef::display_name),
        Some("002.jpg")
    );
    assert_eq!(
        list.prev_doc().map(DocumentRef::display_name),
        Some("001.jpg")
    );
    assert_eq!(
        list.step_doc(-1).map(DocumentRef::display_name),
        Some("003.jpg")
    );
    assert_eq!(
        list.jump_doc(0).map(DocumentRef::display_name),
        Some("001.jpg")
    );
    assert_eq!(list.jump(0), None);
}

#[test]
fn archive_document_list_boundary_policy_wraps_and_stops_without_fake_paths() {
    let mut stopping = archive_list();
    let outcome = stopping.prev_with(NavBoundaryPolicy::StopWithHint);
    assert_eq!(outcome, NavOutcome::HitFirst);
    assert_eq!(stopping.current_index(), Some(0));
    let _ = stopping.step_with(1, NavBoundaryPolicy::StopWithHint);
    let _ = stopping.step_with(1, NavBoundaryPolicy::StopWithHint);
    let outcome = stopping.step_with(1, NavBoundaryPolicy::StopWithHint);
    assert_eq!(outcome, NavOutcome::HitLast);
    assert_eq!(stopping.current_index(), Some(2));

    let mut wrapping = archive_list();
    let outcome = wrapping.prev_with(NavBoundaryPolicy::Wrap);
    assert!(
        matches!(outcome, NavOutcome::MovedDocument(ref doc) if doc.display_name() == "003.jpg")
    );
    assert_eq!(wrapping.current_index(), Some(2));
}

#[test]
fn archive_member_same_display_name_differs_by_entry_id_and_never_collapses() {
    let docs = vec![
        member("book.cbz", &[], 10, "001.jpg", "same"),
        member("book.cbz", &[], 11, "001.jpg", "same"),
    ];
    let list = DocumentList::from_documents(docs, Some(0));
    assert_eq!(list.len(), 2);
    assert_ne!(
        list.doc_at(0).map(DocumentRef::cache_key),
        list.doc_at(1).map(DocumentRef::cache_key)
    );
    assert_eq!(
        list.current_doc().map(DocumentRef::display_name),
        Some("001.jpg")
    );
}

#[test]
fn archive_grouping_does_not_pair_or_collapse_archive_members() {
    let docs = vec![
        member_with_meta("book.cbz", &[], 1, "same.jpg", "", Some(5), Some(10)),
        member_with_meta("book.cbz", &[], 2, "same.cr2", "", Some(5), Some(10)),
        member_with_meta("book.cbz", &[], 3, "same.psd", "", Some(5), Some(10)),
        member_with_meta("book.cbz", &[], 4, "same.clip", "", Some(5), Some(10)),
    ];
    let pairs = rv_core::group_documents(&docs);
    assert!(pairs.is_empty());
    let (list, index) = rv_core::collapse_paired_documents(
        &docs,
        docs.first(),
        rv_core::GroupingPreference::JpegFirst,
    );
    assert_eq!(list.len(), 4);
    assert_eq!(index, Some(0));
}

#[test]
fn archive_member_sorting_uses_header_metadata_and_preserves_current_cache_key() {
    let docs = vec![
        member_with_meta("book.cbz", &[], 10, "img10.jpg", "", Some(30), Some(3_000)),
        member_with_meta("book.cbz", &[], 2, "img2.jpg", "", Some(10), Some(1_000)),
        member_with_meta("book.cbz", &[], 3, "img3.jpg", "", Some(20), Some(2_000)),
        member_with_meta("book.cbz", &[], 4, "missing.jpg", "", None, None),
    ];
    let mut list = DocumentList::from_documents(docs, Some(1));
    let selected_key = list.current_doc().map(DocumentRef::cache_key);
    let comparator = UnicodeNaturalComparator;
    list.sort_documents_with_meta(
        SortOrder::SizeAsc,
        NaturalSortMode::ExplorerLogical,
        ArchiveGroupMode::Mixed,
        &comparator,
        None,
    );
    assert_eq!(list.current_doc().map(DocumentRef::cache_key), selected_key);
    let names: Vec<_> = list.docs().iter().map(DocumentRef::display_name).collect();
    assert_eq!(
        names,
        vec!["img2.jpg", "img3.jpg", "img10.jpg", "missing.jpg"]
    );

    list.sort_documents_with_meta(
        SortOrder::SizeDesc,
        NaturalSortMode::ExplorerLogical,
        ArchiveGroupMode::Mixed,
        &comparator,
        None,
    );
    assert_eq!(
        list.current_doc().map(DocumentRef::display_name),
        Some("img2.jpg")
    );
    let names_desc: Vec<_> = list.docs().iter().map(DocumentRef::display_name).collect();
    assert_eq!(
        names_desc,
        vec!["img10.jpg", "img3.jpg", "img2.jpg", "missing.jpg"]
    );

    list.sort_documents_with_meta(
        SortOrder::ModifiedAsc,
        NaturalSortMode::ExplorerLogical,
        ArchiveGroupMode::Mixed,
        &comparator,
        None,
    );
    assert_eq!(
        list.current_doc().map(DocumentRef::display_name),
        Some("img2.jpg")
    );
}

#[test]
fn archive_group_modes_keep_folders_and_containers_together() {
    let docs = vec![
        member("z.cbz", &[], 1, "b.jpg", ""),
        member("a.cbz", &[], 2, "a2.jpg", ""),
        member("a.cbz", &[], 3, "a10.jpg", ""),
        DocumentRef::Disk(PathBuf::from("loose.jpg")),
    ];
    let comparator = UnicodeNaturalComparator;

    let mut mixed = DocumentList::from_documents(docs.clone(), Some(3));
    mixed.sort_documents_with_meta(
        SortOrder::NameAsc,
        NaturalSortMode::ExplorerLogical,
        ArchiveGroupMode::Mixed,
        &comparator,
        None,
    );
    assert_eq!(
        mixed.doc_at(0).map(DocumentRef::display_name),
        Some("a2.jpg")
    );

    let mut grouped = DocumentList::from_documents(docs.clone(), Some(3));
    grouped.sort_documents_with_meta(
        SortOrder::NameAsc,
        NaturalSortMode::ExplorerLogical,
        ArchiveGroupMode::ArchiveGrouping,
        &comparator,
        None,
    );
    let containers: Vec<_> = grouped
        .docs()
        .iter()
        .map(|doc| doc.container_path().to_string_lossy().into_owned())
        .collect();
    assert_eq!(containers[0], "a.cbz");
    assert_eq!(containers[1], "a.cbz");
    assert_eq!(containers[2], "z.cbz");
    assert_eq!(containers[3], "loose.jpg");
    assert_eq!(
        grouped.current_doc().and_then(DocumentRef::as_disk_path),
        Some(Path::new("loose.jpg"))
    );

    let mut folders_first = DocumentList::from_documents(docs, Some(3));
    folders_first.sort_documents_with_meta(
        SortOrder::NameAsc,
        NaturalSortMode::ExplorerLogical,
        ArchiveGroupMode::FoldersAndArchivesFirst,
        &comparator,
        None,
    );
    assert_eq!(
        folders_first.doc_at(0).and_then(DocumentRef::as_disk_path),
        Some(Path::new("loose.jpg"))
    );
    assert!(folders_first.current_index().is_some());
}

#[test]
fn archive_sort_uses_comparator_mode_and_never_reads_disk_for_members() {
    #[derive(Debug)]
    struct ReverseComparator;
    impl NaturalComparator for ReverseComparator {
        fn compare(&self, left: &str, right: &str, _mode: NaturalSortMode) -> std::cmp::Ordering {
            right.cmp(left)
        }
    }
    let comparator = ReverseComparator;
    let mut list = archive_list();
    list.sort_documents_with_meta(
        SortOrder::NameAsc,
        NaturalSortMode::Unicode,
        ArchiveGroupMode::Mixed,
        &comparator,
        None,
    );
    let names: Vec<_> = list.docs().iter().map(DocumentRef::display_name).collect();
    assert_eq!(names, vec!["003.jpg", "002.jpg", "001.jpg"]);
}

#[test]
fn viewer_session_archive_open_emits_typed_decode_effects_only() {
    let mut session = ViewerSession::with_config(AppConfig::default());
    session.dispatch(Command::SetPhotoFolders(vec![PathBuf::from("dest")]));
    session.dispatch(Command::SetExternalEditorPath(Some(PathBuf::from(
        "editor.exe",
    ))));
    let docs = archive_list().docs().to_vec();
    let effects = session.open_documents(docs, Some(0));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::DecodeArchiveMember { .. }))
    );
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Decode { .. }))
    );
    let snap = session.snapshot();
    assert!(snap.document.is_archive_session);
    assert_eq!(snap.document.current_path, None);
    assert_eq!(
        snap.document.current_doc.map(DocumentRef::display_name),
        Some("001.jpg")
    );
    assert_eq!(snap.document.documents.len(), 3);
    assert!(snap.document.files.is_empty());
    assert_eq!(
        snap.document.title_path.as_deref(),
        Some("book.cbz \u{203a} 001.jpg")
    );
}

#[test]
fn viewer_session_archive_blocks_disk_mutations_and_persists_sort_and_group_modes() {
    let mut session = ViewerSession::with_config(AppConfig::default());
    session.dispatch(Command::SetPhotoFolders(vec![PathBuf::from("dest")]));
    session.dispatch(Command::SetExternalEditorPath(Some(PathBuf::from(
        "editor.exe",
    ))));
    let _ = session.open_documents(archive_list().docs().to_vec(), Some(0));

    for cmd in [
        Command::DeleteCurrent {
            permanent_override: true,
        },
        Command::CopyToPhotoFolder(1),
        Command::MoveToPhotoFolder(1),
        Command::SetSortOrder(SortOrder::NameDesc),
    ] {
        let effects = session.dispatch(cmd);
        assert!(!effects.iter().any(|effect| matches!(
            effect,
            Effect::DeleteCurrent { .. }
                | Effect::CopyFileToFolder { .. }
                | Effect::MoveFileToFolder { .. }
        )));
    }
    let rename_effects = session.apply_rename_result("book.cbz", "renamed.cbz");
    assert!(rename_effects.is_empty());

    let effects = session.dispatch(Command::SetNaturalSortMode(NaturalSortMode::Unicode));
    assert!(effects.contains(&Effect::PersistConfig));
    assert_eq!(session.config().natural_sort_mode, NaturalSortMode::Unicode);
    let effects = session.dispatch(Command::SetArchiveGroupMode(
        ArchiveGroupMode::ArchiveGrouping,
    ));
    assert!(effects.contains(&Effect::PersistConfig));
    assert_eq!(
        session.config().archive_group_mode,
        ArchiveGroupMode::ArchiveGrouping
    );
}

#[test]
fn viewer_session_archive_metadata_and_navigation_stay_typed() {
    let mut session = ViewerSession::with_config(AppConfig::default());
    let effects = session.open_documents(archive_list().docs().to_vec(), Some(1));
    let Some(Effect::DecodeArchiveMember { id, doc }) = effects.first() else {
        panic!("expected archive decode effect");
    };
    assert_eq!(doc.display_name(), "002.jpg");
    assert_eq!(
        session
            .snapshot()
            .document
            .current_doc
            .map(DocumentRef::display_name),
        Some("002.jpg")
    );
    let _ = id;

    let nav_effects = session.dispatch(Command::NavNext);
    assert!(matches!(
        nav_effects.first(),
        Some(Effect::DecodeArchiveMember { .. })
    ));
    assert_eq!(
        session
            .snapshot()
            .document
            .current_doc
            .map(DocumentRef::display_name),
        Some("003.jpg")
    );

    let exif_effects = session.dispatch(Command::ToggleExifOverlay);
    assert!(
        !exif_effects
            .iter()
            .any(|effect| matches!(effect, Effect::ExtractMetadata { .. }))
    );
}

#[allow(dead_code)]
fn _assert_send_sync<T: Send + Sync>() {}

#[allow(dead_code)]
fn _assert_archive_backend_object_safe(backend: &dyn rv_core::ArchiveSessionBackend) {
    let _ = backend;
}

#[test]
fn viewer_session_with_open_list_sorted_uses_injected_comparator() {
    #[derive(Debug)]
    struct ReverseComparator;
    impl NaturalComparator for ReverseComparator {
        fn compare(&self, left: &str, right: &str, _mode: NaturalSortMode) -> std::cmp::Ordering {
            right.cmp(left)
        }
    }

    let mut session = ViewerSession::with_config(AppConfig::default());
    session.set_natural_comparator(std::sync::Arc::new(ReverseComparator));
    let list = DocumentList::from_documents(
        vec![
            DocumentRef::Disk(PathBuf::from("page_01.jpg")),
            DocumentRef::Disk(PathBuf::from("page_02.jpg")),
            DocumentRef::Disk(PathBuf::from("page_10.jpg")),
        ],
        Some(0),
    );
    let _ = session.with_open_list_sorted(list);
    let names: Vec<_> = session
        .snapshot()
        .document
        .documents
        .iter()
        .map(DocumentRef::display_name)
        .collect();
    assert_eq!(names, vec!["page_10.jpg", "page_02.jpg", "page_01.jpg"]);
}

#[test]
fn archive_member_nav_first_last_and_sort_reload_typed_documents() {
    // Five archive members with distinct header sizes so SizeAsc reorders the list.
    let docs = vec![
        member_with_meta(
            "book.cbz",
            &[],
            1,
            "alpha_01.png",
            "",
            Some(50),
            Some(1_000),
        ),
        member_with_meta(
            "book.cbz",
            &[],
            2,
            "alpha_02.png",
            "",
            Some(10),
            Some(2_000),
        ),
        member_with_meta("book.cbz", &[], 3, "中文_03.png", "", Some(40), Some(3_000)),
        member_with_meta(
            "book.cbz",
            &[],
            4,
            "alpha_04.png",
            "",
            Some(20),
            Some(4_000),
        ),
        member_with_meta(
            "book.cbz",
            &[],
            5,
            "alpha_05.png",
            "",
            Some(30),
            Some(5_000),
        ),
    ];
    let mut session = ViewerSession::with_config(AppConfig::default());
    let open = session.open_documents(docs, Some(0));
    let Some(Effect::DecodeArchiveMember { id: first_id, doc }) = open.first() else {
        panic!("opening archive members must emit a typed decode effect");
    };
    assert_eq!(doc.display_name(), "alpha_01.png");
    let first_id = *first_id;

    // Select the last member ([5/5]).
    let last_effects = session.dispatch(Command::NavLast);
    let Some(Effect::DecodeArchiveMember { id: last_id, doc }) = last_effects.first() else {
        panic!("NavLast on archive members must emit DecodeArchiveMember");
    };
    assert_eq!(doc.display_name(), "alpha_05.png");
    let last_id = *last_id;
    assert_ne!(last_id, first_id);
    let snap = session.snapshot();
    assert_eq!(snap.position, Some((5, 5)));
    assert_eq!(
        snap.document.current_doc.map(DocumentRef::display_name),
        Some("alpha_05.png")
    );

    // Re-sort by size: alpha_02(10) < alpha_04(20) < alpha_05(30) < 中文_03(40) < alpha_01(50).
    let sort_effects = session.dispatch(Command::SetSortOrder(SortOrder::SizeAsc));
    assert!(
        !sort_effects
            .iter()
            .any(|effect| matches!(effect, Effect::DecodeArchiveMember { .. })),
        "re-sort pinned the same primary archive member; no reload is required"
    );
    let snap = session.snapshot();
    assert_eq!(
        snap.document.current_doc.map(DocumentRef::display_name),
        Some("alpha_05.png")
    );
    let names: Vec<_> = snap
        .document
        .documents
        .iter()
        .map(DocumentRef::display_name)
        .collect();
    assert_eq!(
        names,
        vec![
            "alpha_02.png",
            "alpha_04.png",
            "alpha_05.png",
            "中文_03.png",
            "alpha_01.png"
        ]
    );
    assert_eq!(
        snap.position,
        Some((3, 5)),
        "current archive member follows its cache key after re-sort"
    );

    // NavFirst on archive members must reload the first typed document with a fresh LoadId.
    let first_effects = session.dispatch(Command::NavFirst);
    let Some(Effect::DecodeArchiveMember { id: new_id, doc }) = first_effects.first() else {
        panic!("NavFirst on archive members must emit DecodeArchiveMember");
    };
    assert_eq!(doc.display_name(), "alpha_02.png");
    let new_id = *new_id;
    assert_ne!(new_id, last_id, "NavFirst must allocate a fresh LoadId");
    let snap = session.snapshot();
    assert_eq!(snap.position, Some((1, 5)));
    assert_eq!(
        snap.document.current_doc.map(DocumentRef::display_name),
        Some("alpha_02.png")
    );

    // A stale decode result for the previous LoadId must be rejected.
    let stale = session.on_decoded(last_id, Err(ImageError::Cancelled));
    assert!(!stale, "stale archive decode must be ignored");
    assert_eq!(
        session.snapshot().position,
        Some((1, 5)),
        "stale decode must not change the document selection"
    );

    // NavLast must also reload archive members through the typed path: from position 1/5 it
    // jumps to the last member ([5/5]) and emits a fresh decode for that document.
    let last_again = session.dispatch(Command::NavLast);
    let Some(Effect::DecodeArchiveMember { id: end_id, doc }) = last_again.first() else {
        panic!("NavLast on archive members must emit DecodeArchiveMember");
    };
    assert_eq!(doc.display_name(), "alpha_01.png");
    assert_ne!(*end_id, new_id);
    assert_eq!(session.snapshot().position, Some((5, 5)));
}
