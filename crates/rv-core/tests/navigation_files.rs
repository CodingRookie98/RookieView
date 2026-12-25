// SPDX-License-Identifier: GPL-3.0-only
//! Disk-backed directory collection, document-list navigation, and natural ordering tests.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_core::{DocumentList, ImageError, collect_images, natural_cmp};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, AtomicOrdering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_else(|err| panic!("system clock should be after the Unix epoch: {err}"))
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "rookieview-rv-core-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap_or_else(|err| {
            panic!(
                "create unique temporary directory {}: {err}",
                path.display()
            )
        });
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

fn write_file(dir: &Path, name: &str) {
    let path = dir.join(name);
    if let Some(parent) = path.parent()
        && let Err(err) = fs::create_dir_all(parent)
    {
        panic!(
            "create fixture parent directory {}: {err}",
            parent.display()
        );
    }
    if let Err(err) = fs::write(&path, b"fixture") {
        panic!("write fixture file {}: {err}", path.display());
    }
}

fn make_twelve_images(label: &str) -> TempDir {
    let dir = TempDir::new(label);
    for index in 1..=12 {
        write_file(dir.path(), &format!("img{index}.png"));
    }
    dir
}

#[test]
fn natural_cmp_orders_digit_runs_numerically() {
    assert_eq!(natural_cmp("img2", "img10"), Ordering::Less);
    assert_eq!(natural_cmp("img10", "img2"), Ordering::Greater);
    assert_eq!(natural_cmp("img2", "img2"), Ordering::Equal);
    assert_eq!(natural_cmp("a1b2", "a1b10"), Ordering::Less);
    assert_eq!(natural_cmp("a1b10", "a1b2"), Ordering::Greater);
    assert_eq!(natural_cmp("img2.png", "img10.png"), Ordering::Less);
    assert_eq!(
        natural_cmp("n99999999999999999999", "n100000000000000000000"),
        Ordering::Less
    );
}

#[test]
fn natural_cmp_is_case_insensitive_with_stable_tie_break() {
    assert_eq!(natural_cmp("IMG2", "img10"), Ordering::Less);
    assert_eq!(natural_cmp("Photo.PNG", "photo.jpg"), Ordering::Greater);
    assert_eq!(natural_cmp("IMG", "img"), Ordering::Less);
    assert_eq!(natural_cmp("img", "IMG"), Ordering::Greater);
    assert_eq!(
        natural_cmp("img", "IMG").reverse(),
        natural_cmp("IMG", "img")
    );
    assert_eq!(natural_cmp("a-2", "a_2"), Ordering::Less);
}

#[test]
fn natural_cmp_handles_leading_zeros_deterministically() {
    assert_eq!(natural_cmp("img02", "img2"), Ordering::Less);
    assert_eq!(natural_cmp("img2", "img02"), Ordering::Greater);
    assert_eq!(natural_cmp("img002", "img02"), Ordering::Less);
    assert_eq!(natural_cmp("img02", "img002"), Ordering::Greater);
    assert_eq!(natural_cmp("img02", "img10"), Ordering::Less);
    assert_eq!(natural_cmp("a001b", "a1a"), Ordering::Greater);
}

#[test]
fn collect_images_filters_sorts_and_does_not_recurse() {
    let dir = TempDir::new("collect");
    for name in [
        "img10.PNG",
        "img2.png",
        "a1b10.jpg",
        "a1b2.jpeg",
        "IMG1.gif",
        "z.webp",
        "note.txt",
        "no_extension",
    ] {
        write_file(dir.path(), name);
    }
    write_file(dir.path(), "sub/nested.png");
    write_file(dir.path(), "folder.png/nested.png");

    let images = collect_images(dir.path()).expect("collect images");
    let expected: Vec<PathBuf> = [
        "a1b2.jpeg",
        "a1b10.jpg",
        "IMG1.gif",
        "img2.png",
        "img10.PNG",
        "z.webp",
    ]
    .into_iter()
    .map(|name| dir.path().join(name))
    .collect();
    assert_eq!(images, expected);
}

#[test]
fn collect_images_maps_read_failures_to_io() {
    let dir = TempDir::new("collect-io");
    let missing = dir.path().join("missing");
    assert!(matches!(collect_images(&missing), Err(ImageError::Io(_))));

    write_file(dir.path(), "plain.txt");
    let file = dir.path().join("plain.txt");
    assert!(matches!(collect_images(&file), Err(ImageError::Io(_))));
}

#[test]
fn collect_images_includes_v020_and_raw_formats_and_excludes_psb_and_clip() {
    let dir = TempDir::new("collect-v020-formats");
    let included = [
        "a.hdr", "b.exr", "c.dds", "d.jxl", "e.psd", "f.svg", "g.jp2", "h.j2k", "i.j2c", "j.pcx",
        "k.avif", "l.avifs", "n.cr2", "o.nef", "p.dng", "q.arw",
    ];
    let excluded = ["m.psb", "r.clip", "s.txt"];
    for name in included.iter().chain(excluded.iter()) {
        write_file(dir.path(), name);
    }

    let images = match collect_images(dir.path()) {
        Ok(images) => images,
        Err(error) => panic!("collect images failed: {error}"),
    };
    let names: Vec<String> = images
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, included);
}

#[test]
fn from_file_selects_current_image_and_formats_title() {
    let dir = TempDir::new("from-file");
    let path = |name: &str| dir.path().join(name);
    for name in ["img1.png", "img2.png", "img10.png", "note.txt"] {
        write_file(dir.path(), name);
    }

    let mut list =
        DocumentList::from_file(&path("img2.png")).expect("open image in parent directory");
    assert_eq!(list.len(), 3);
    assert!(!list.is_empty());
    assert_eq!(list.current_index(), Some(1));
    assert_eq!(
        list.current().map(Path::to_path_buf),
        Some(path("img2.png"))
    );
    assert_eq!(list.file_name().as_deref(), Some("img2.png"));
    assert_eq!(list.position(), Some((2, 3)));
    let expected = vec![path("img1.png"), path("img2.png"), path("img10.png")];
    assert_eq!(list.files(), expected.as_slice());
    assert_eq!(list.next().map(Path::to_path_buf), Some(path("img10.png")));
    assert_eq!(list.prev().map(Path::to_path_buf), Some(path("img2.png")));
}

#[test]
fn from_file_reports_unsupported_and_io_errors() {
    let dir = TempDir::new("from-file-errors");
    write_file(dir.path(), "note.txt");
    let path = |name: &str| dir.path().join(name);

    assert!(matches!(
        DocumentList::from_file(&path("note.txt")),
        Err(ImageError::Unsupported(_))
    ));
    assert!(matches!(
        DocumentList::from_file(&path("missing/note.txt")),
        Err(ImageError::Unsupported(_))
    ));
    assert!(matches!(
        DocumentList::from_file(&path("missing.png")),
        Err(ImageError::Io(_))
    ));
    assert!(matches!(
        DocumentList::from_file(&path("missing-dir/img.png")),
        Err(ImageError::Io(_))
    ));
}

#[test]
fn navigation_wraps_and_first_last_work() {
    let dir = make_twelve_images("navigation-wrap");
    let path = |name: &str| dir.path().join(name);
    let mut list = DocumentList::from_dir(dir.path()).expect("build list");

    assert_eq!(list.len(), 12);
    assert_eq!(list.current_index(), Some(0));
    assert_eq!(
        list.current().map(Path::to_path_buf),
        Some(path("img1.png"))
    );
    assert_eq!(list.next().map(Path::to_path_buf), Some(path("img2.png")));
    assert_eq!(list.current_index(), Some(1));
    assert_eq!(list.prev().map(Path::to_path_buf), Some(path("img1.png")));
    assert_eq!(list.prev().map(Path::to_path_buf), Some(path("img12.png")));
    assert_eq!(list.current_index(), Some(11));
    assert_eq!(list.next().map(Path::to_path_buf), Some(path("img1.png")));
    assert_eq!(list.last().map(Path::to_path_buf), Some(path("img12.png")));
    assert_eq!(list.current_index(), Some(11));
    assert_eq!(list.first().map(Path::to_path_buf), Some(path("img1.png")));
    assert_eq!(list.current_index(), Some(0));
}

#[test]
fn step_wraps_by_modulo_and_jump_keeps_state_on_out_of_range() {
    let dir = make_twelve_images("navigation-step");
    let path = |name: &str| dir.path().join(name);
    let mut list = DocumentList::from_dir(dir.path()).expect("build list");

    assert_eq!(list.file_name().as_deref(), Some("img1.png"));
    assert_eq!(list.position(), Some((1, 12)));
    assert_eq!(
        list.step(10).map(Path::to_path_buf),
        Some(path("img11.png"))
    );
    assert_eq!(list.current_index(), Some(10));
    assert_eq!(list.file_name().as_deref(), Some("img11.png"));
    assert_eq!(list.position(), Some((11, 12)));
    assert_eq!(list.step(10).map(Path::to_path_buf), Some(path("img9.png")));
    assert_eq!(list.current_index(), Some(8));
    assert_eq!(
        list.step(-10).map(Path::to_path_buf),
        Some(path("img11.png"))
    );
    assert_eq!(list.current_index(), Some(10));
    assert_eq!(
        list.step(-10).map(Path::to_path_buf),
        Some(path("img1.png"))
    );
    assert_eq!(list.current_index(), Some(0));
    assert_eq!(list.step(0).map(Path::to_path_buf), Some(path("img1.png")));

    assert_eq!(list.jump(5).map(Path::to_path_buf), Some(path("img6.png")));
    assert_eq!(list.current_index(), Some(5));
    assert_eq!(list.file_name().as_deref(), Some("img6.png"));
    assert_eq!(list.position(), Some((6, 12)));
    assert_eq!(list.jump(12), None);
    assert_eq!(list.current_index(), Some(5));
    assert_eq!(list.jump(usize::MAX), None);
    assert_eq!(
        list.current().map(Path::to_path_buf),
        Some(path("img6.png"))
    );
}

#[test]
fn single_image_list_wraps_to_itself() {
    let dir = TempDir::new("navigation-single");
    write_file(dir.path(), "only.webp");
    let only = dir.path().join("only.webp");
    let mut list = DocumentList::from_dir(dir.path()).expect("build single-image list");

    assert_eq!(list.len(), 1);
    assert_eq!(list.next().map(Path::to_path_buf), Some(only.clone()));
    assert_eq!(list.prev().map(Path::to_path_buf), Some(only.clone()));
    assert_eq!(list.step(10).map(Path::to_path_buf), Some(only.clone()));
    assert_eq!(list.step(-10).map(Path::to_path_buf), Some(only.clone()));
    assert_eq!(list.jump(0).map(Path::to_path_buf), Some(only));
}

#[test]
fn empty_directory_navigation_is_safe() {
    let dir = TempDir::new("navigation-empty");
    let mut list = DocumentList::from_dir(dir.path()).expect("build empty list");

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
    assert_eq!(list.step(10), None);
    assert_eq!(list.step(-10), None);
    assert_eq!(list.step(0), None);
    assert_eq!(list.jump(0), None);
    assert_eq!(list.current_index(), None);
    assert!(list.files().is_empty());
}
