// SPDX-License-Identifier: GPL-3.0-only
//! Pure in-memory navigation and core value-type contract tests (zero disk I/O).

use std::path::PathBuf;

use rv_core::{DocumentList, FormatKind, ImageError, LoadId};

fn sample_paths() -> Vec<PathBuf> {
    vec![
        PathBuf::from("album/img1.png"),
        PathBuf::from("album/img2.jpg"),
        PathBuf::from("album/img3.webp"),
    ]
}

#[test]
fn from_paths_empty_has_no_selection_and_navigation_is_noop() {
    let mut list = DocumentList::from_paths(Vec::new(), Some(0));
    assert!(list.is_empty());
    assert_eq!(list.len(), 0);
    assert_eq!(list.current_index(), None);
    assert_eq!(list.current(), None);
    assert_eq!(list.file_name(), None);
    assert_eq!(list.position(), None);
    assert_eq!(list.next(), None);
    assert_eq!(list.prev(), None);
    assert_eq!(list.first(), None);
    assert_eq!(list.last(), None);
    assert_eq!(list.step(2), None);
    assert_eq!(list.jump(0), None);
}

#[test]
fn from_paths_clamps_missing_or_out_of_range_index_to_zero() {
    let list_none = DocumentList::from_paths(sample_paths(), None);
    assert_eq!(list_none.current_index(), Some(0));
    assert_eq!(list_none.file_name().as_deref(), Some("img1.png"));
    assert_eq!(list_none.position(), Some((1, 3)));

    let list_oob = DocumentList::from_paths(sample_paths(), Some(99));
    assert_eq!(list_oob.current_index(), Some(0));
    assert_eq!(list_oob.file_name().as_deref(), Some("img1.png"));
    assert_eq!(list_oob.position(), Some((1, 3)));

    let list_mid = DocumentList::from_paths(sample_paths(), Some(1));
    assert_eq!(list_mid.current_index(), Some(1));
    assert_eq!(list_mid.file_name().as_deref(), Some("img2.jpg"));
    assert_eq!(list_mid.position(), Some((2, 3)));
}

#[test]
fn from_paths_wrapping_step_and_jump_update_file_name_and_position() {
    let mut list = DocumentList::from_paths(sample_paths(), Some(0));

    assert_eq!(
        list.prev(),
        Some(PathBuf::from("album/img3.webp").as_path())
    );
    assert_eq!(list.file_name().as_deref(), Some("img3.webp"));
    assert_eq!(list.position(), Some((3, 3)));

    assert_eq!(list.next(), Some(PathBuf::from("album/img1.png").as_path()));
    assert_eq!(list.position(), Some((1, 3)));

    assert_eq!(
        list.step(4),
        Some(PathBuf::from("album/img2.jpg").as_path())
    );
    assert_eq!(list.position(), Some((2, 3)));

    assert_eq!(list.jump(99), None);
    assert_eq!(list.position(), Some((2, 3)));

    assert_eq!(
        list.last(),
        Some(PathBuf::from("album/img3.webp").as_path())
    );
    assert_eq!(
        list.first(),
        Some(PathBuf::from("album/img1.png").as_path())
    );
}

#[test]
fn load_id_increments_and_cancelled_error_formats_clearly() {
    let first = LoadId::new(1);
    let second = first.next();
    assert_eq!(first.get(), 1);
    assert_eq!(second.get(), 2);
    assert!(second > first);

    let err = ImageError::Cancelled;
    assert_eq!(err.to_string(), "decode cancelled");
    assert_eq!(
        FormatKind::from_path(PathBuf::from("a.jfif").as_path()),
        Some(FormatKind::Jpeg)
    );
}
