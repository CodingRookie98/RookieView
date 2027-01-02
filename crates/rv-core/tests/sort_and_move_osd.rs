// SPDX-License-Identifier: GPL-3.0-only
//! Contract tests for v0.1.1 date sort orders, `MoveToPhotoFolder`, and BL-010 OSD reset.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rv_core::ports::DateTakenProvider;
use rv_core::{
    AppConfig, Command, DecodedImage, DocumentList, Effect, FitPolicy, FormatKind, OsdHint,
    SortOrder, ViewMode, ViewerSession,
};

#[derive(Debug, Default)]
struct FakeDateTakenProvider {
    keys: HashMap<PathBuf, i64>,
}

impl FakeDateTakenProvider {
    fn from_entries(entries: &[(&str, i64)]) -> Self {
        let keys = entries
            .iter()
            .map(|(path, key)| (PathBuf::from(*path), *key))
            .collect();
        Self { keys }
    }
}

impl DateTakenProvider for FakeDateTakenProvider {
    fn taken_key(&self, path: &Path) -> Option<i64> {
        self.keys.get(path).copied()
    }
}

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(err) => panic!("system clock should be after Unix epoch: {err}"),
        };
        let path = std::env::temp_dir().join(format!(
            "rookieview-rv-core-v011-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        if let Err(err) = fs::create_dir_all(&path) {
            panic!("create unique temporary directory: {err}");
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

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn make_list(names: &[&str], current: Option<usize>) -> DocumentList {
    DocumentList::from_paths(paths(names), current)
}

fn make_image(width: u32, height: u32) -> Arc<DecodedImage> {
    Arc::new(DecodedImage::from_rgba8(
        width,
        height,
        vec![0; (width as usize) * (height as usize) * 4],
        FormatKind::Png,
    ))
}

#[test]
fn taken_asc_orders_known_keys_ascending_with_missing_last_and_natural_ties() {
    let provider = FakeDateTakenProvider::from_entries(&[
        ("img10.png", 100),
        ("img2.png", 100),
        ("z.png", 50),
    ]);
    let mut list = make_list(
        &[
            "missing10.png",
            "img10.png",
            "z.png",
            "missing2.png",
            "img2.png",
        ],
        Some(1),
    );

    list.sort_by_with_provider(SortOrder::TakenAsc, Some(&provider));

    assert_eq!(
        list.files(),
        paths(&[
            "z.png",
            "img2.png",
            "img10.png",
            "missing2.png",
            "missing10.png",
        ])
        .as_slice()
    );
    assert_eq!(list.current(), Some(Path::new("img10.png")));
    assert_eq!(list.current_index(), Some(2));
}

#[test]
fn taken_desc_orders_known_keys_descending_with_missing_last_and_natural_ties() {
    let provider = FakeDateTakenProvider::from_entries(&[
        ("img10.png", 100),
        ("img2.png", 100),
        ("z.png", 50),
    ]);
    let mut list = make_list(
        &[
            "missing10.png",
            "img10.png",
            "missing2.png",
            "z.png",
            "img2.png",
        ],
        Some(4),
    );

    list.sort_by_with_provider(SortOrder::TakenDesc, Some(&provider));

    assert_eq!(
        list.files(),
        paths(&[
            "img2.png",
            "img10.png",
            "z.png",
            "missing2.png",
            "missing10.png",
        ])
        .as_slice()
    );
    assert_eq!(list.current(), Some(Path::new("img2.png")));
    assert_eq!(list.current_index(), Some(0));
}

#[test]
fn sort_by_delegates_without_provider_and_taken_falls_back_to_natural_order() {
    let provider = FakeDateTakenProvider::from_entries(&[("a.png", 2), ("b.png", 1)]);
    let mut list = make_list(
        &["z.png", "b.png", "img10.png", "a.png", "img2.png"],
        Some(3),
    );

    list.sort_by(SortOrder::TakenAsc);
    assert_eq!(
        list.files(),
        paths(&["a.png", "b.png", "img2.png", "img10.png", "z.png"]).as_slice()
    );
    assert_eq!(list.current(), Some(Path::new("a.png")));
    assert_eq!(list.current_index(), Some(0));

    list.sort_by_with_provider(SortOrder::TakenDesc, Some(&provider));
    assert_eq!(
        list.files(),
        paths(&["a.png", "b.png", "img2.png", "img10.png", "z.png",]).as_slice()
    );
    assert_eq!(list.current(), Some(Path::new("a.png")));
    assert_eq!(list.current_index(), Some(0));
}

#[test]
fn created_asc_and_desc_use_file_times_with_missing_last() {
    let dir = TempDir::new("created-sort");
    let older = dir.path().join("older.png");
    let newer = dir.path().join("newer.png");
    if let Err(err) = fs::write(&older, b"a") {
        panic!("write older fixture: {err}");
    }
    thread::sleep(Duration::from_millis(60));
    if let Err(err) = fs::write(&newer, b"b") {
        panic!("write newer fixture: {err}");
    }
    let missing2 = dir.path().join("missing2.png");
    let missing10 = dir.path().join("missing10.png");

    let mut list = DocumentList::from_paths(
        vec![
            missing10.clone(),
            newer.clone(),
            missing2.clone(),
            older.clone(),
        ],
        Some(1),
    );
    list.sort_by(SortOrder::CreatedAsc);
    assert_eq!(
        list.files(),
        &[
            older.clone(),
            newer.clone(),
            missing2.clone(),
            missing10.clone()
        ]
    );
    assert_eq!(list.current(), Some(newer.as_path()));
    assert_eq!(list.current_index(), Some(1));

    list.sort_by(SortOrder::CreatedDesc);
    assert_eq!(list.files(), &[newer.clone(), older, missing2, missing10]);
    assert_eq!(list.current(), Some(newer.as_path()));
    assert_eq!(list.current_index(), Some(0));
}

#[test]
fn with_open_list_applies_taken_provider_sort_and_preserves_selected_path() {
    let provider = Arc::new(FakeDateTakenProvider::from_entries(&[
        ("b.png", 30),
        ("a.png", 10),
        ("c.png", 20),
    ]));
    let mut session = ViewerSession::with_config(AppConfig::default());
    session.set_date_taken_provider(provider);

    assert_eq!(
        session.dispatch(Command::SetSortOrder(SortOrder::TakenAsc)),
        vec![Effect::PersistConfig]
    );
    let effects = session.with_open_list(make_list(&["b.png", "a.png", "c.png"], Some(0)));
    let Effect::Decode { path, .. } = &effects[0] else {
        panic!("expected Decode effect, got {effects:?}");
    };
    assert_eq!(path, &PathBuf::from("b.png"));

    let snap = session.snapshot();
    assert_eq!(
        snap.document.files,
        paths(&["a.png", "c.png", "b.png"]).as_slice()
    );
    assert_eq!(snap.document.current_index, Some(2));
    assert_eq!(snap.document.file_name.as_deref(), Some("b.png"));
}

#[test]
fn set_sort_order_by_taken_keeps_current_selection() {
    let provider = Arc::new(FakeDateTakenProvider::from_entries(&[
        ("a.png", 30),
        ("b.png", 10),
        ("c.png", 20),
    ]));
    let mut session = ViewerSession::empty();
    session.set_date_taken_provider(provider);
    session.with_open_list(make_list(&["a.png", "b.png", "c.png"], Some(1)));

    assert_eq!(
        session.dispatch(Command::SetSortOrder(SortOrder::TakenAsc)),
        vec![Effect::PersistConfig]
    );
    let snap = session.snapshot();
    assert_eq!(snap.document.sort_order, SortOrder::TakenAsc);
    assert_eq!(
        snap.document.files,
        paths(&["b.png", "c.png", "a.png"]).as_slice()
    );
    assert_eq!(snap.document.file_name.as_deref(), Some("b.png"));
    assert_eq!(snap.document.current_index, Some(0));

    assert_eq!(
        session.dispatch(Command::SetSortOrder(SortOrder::TakenDesc)),
        vec![Effect::PersistConfig]
    );
    let snap = session.snapshot();
    assert_eq!(snap.document.sort_order, SortOrder::TakenDesc);
    assert_eq!(
        snap.document.files,
        paths(&["a.png", "c.png", "b.png"]).as_slice()
    );
    assert_eq!(snap.document.current_path, Some(Path::new("b.png")));
    assert_eq!(snap.document.current_index, Some(2));
}

#[test]
fn move_to_photo_folder_emits_move_effect_only_for_configured_slot_with_current_image() {
    let cfg = AppConfig {
        photo_folders: vec![
            PathBuf::from("C:/Photos/Fav1"),
            PathBuf::from("C:/Photos/Fav2"),
        ],
        ..AppConfig::default()
    };
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        make_list(&["01.png", "02.png"], Some(0)),
        cfg.clone(),
    );

    assert_eq!(
        session.dispatch(Command::MoveToPhotoFolder(1)),
        vec![Effect::MoveFileToFolder {
            src: PathBuf::from("01.png"),
            dest_dir: PathBuf::from("C:/Photos/Fav1"),
        }]
    );

    session.dispatch(Command::NavNext);
    assert_eq!(
        session.dispatch(Command::MoveToPhotoFolder(2)),
        vec![Effect::MoveFileToFolder {
            src: PathBuf::from("02.png"),
            dest_dir: PathBuf::from("C:/Photos/Fav2"),
        }]
    );

    for slot in [0u8, 3, 20, 21, 255] {
        assert!(
            session
                .dispatch(Command::MoveToPhotoFolder(slot))
                .is_empty(),
            "slot {slot} must not emit a move effect"
        );
    }

    let mut empty_session = ViewerSession::with_config(cfg.clone());
    assert!(
        empty_session
            .dispatch(Command::MoveToPhotoFolder(1))
            .is_empty()
    );

    let (mut empty_list_session, _) =
        ViewerSession::from_document_list_with_config(DocumentList::from_paths(vec![], None), cfg);
    assert!(
        empty_list_session
            .dispatch(Command::MoveToPhotoFolder(1))
            .is_empty()
    );
}

#[test]
fn view_fit_and_actual_size_clear_only_zoom_percent_osd_hint() {
    let list = make_list(&["large.png"], Some(0));
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected Decode effect");
    };
    session.dispatch(Command::ViewResize {
        width: 1000.0,
        height: 800.0,
    });
    assert!(session.on_decoded(id, Ok(make_image(4000, 2000))));

    session.dispatch(Command::ViewZoomAt {
        notches: 1.0,
        cursor_x: 500.0,
        cursor_y: 400.0,
    });
    assert!(matches!(
        session.snapshot().osd_hint,
        Some(OsdHint::ZoomPercent(_))
    ));
    session.dispatch(Command::ViewFit);
    assert_eq!(session.snapshot().osd_hint, None);
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Fit);

    session.dispatch(Command::ViewZoomFine {
        delta_pct: 1,
        cursor_x: 500.0,
        cursor_y: 400.0,
    });
    assert!(matches!(
        session.snapshot().osd_hint,
        Some(OsdHint::ZoomPercent(_))
    ));
    session.dispatch(Command::ViewActualSize);
    assert_eq!(session.snapshot().osd_hint, None);
    assert_eq!(session.snapshot().viewport.mode(), ViewMode::Free);

    session.dispatch(Command::SlideshowStart { interval_secs: 2 });
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::SlideshowStarted(2))
    );
    session.dispatch(Command::ViewFit);
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::SlideshowStarted(2))
    );
    session.dispatch(Command::ViewActualSize);
    assert_eq!(
        session.snapshot().osd_hint,
        Some(&OsdHint::SlideshowStarted(2))
    );

    session.dispatch(Command::ViewZoomTo(2.0));
    assert!(matches!(
        session.snapshot().osd_hint,
        Some(OsdHint::ZoomPercent(_))
    ));
    session.dispatch(Command::ViewPanBy { dx: 10.0, dy: 0.0 });
    assert!(matches!(
        session.snapshot().osd_hint,
        Some(OsdHint::ZoomPercent(_))
    ));
    session.dispatch(Command::SetFitPolicy(FitPolicy::FitWidth));
    assert!(matches!(
        session.snapshot().osd_hint,
        Some(OsdHint::ZoomPercent(_))
    ));
}
