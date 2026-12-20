// SPDX-License-Identifier: GPL-3.0-only
//! v0.1.1 UI interaction contracts: GPS map URL, scrubber geometry, photo-folder move helper,
//! and BL-012 narrow-window EXIF clearance.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

use fluent_bundle::FluentValue;
use rv_core::{DocumentList, ViewerSession};
use rv_ui::i18n::{SUPPORTED_LOCALES, Translator};
use rv_ui::{
    MoveFileError, ShellUiState, move_file_without_overwrite, open_map_url, scrubber_fill_fraction,
    scrubber_hit_test, scrubber_index_from_x, scrubber_jump_needed, top_banner_exif_clearance,
    update_notice_exif_clearance, update_notice_reserved_height,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "rookieview-rv-ui-v011-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        if let Err(err) = fs::create_dir_all(&path) {
            panic!("create temp dir failed: {err}");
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

#[test]
fn open_map_url_formats_valid_coordinates_to_six_decimals() {
    assert_eq!(
        open_map_url(35.6762, 139.6503).as_deref(),
        Some(
            "https://www.openstreetmap.org/?mlat=35.676200&mlon=139.650300#map=15/35.676200/139.650300"
        )
    );
    assert_eq!(
        open_map_url(1.23456789, -2.98765432).as_deref(),
        Some(
            "https://www.openstreetmap.org/?mlat=1.234568&mlon=-2.987654#map=15/1.234568/-2.987654"
        )
    );
    let north_east = open_map_url(90.0, 180.0).unwrap_or_default();
    assert!(
        north_east.contains("mlat=90.000000&mlon=180.000000#map=15/90.000000/180.000000"),
        "unexpected boundary URL: {north_east}"
    );
    let south_west = open_map_url(-90.0, -180.0).unwrap_or_default();
    assert!(
        south_west.contains("mlat=-90.000000&mlon=-180.000000#map=15/-90.000000/-180.000000"),
        "unexpected boundary URL: {south_west}"
    );
}

#[test]
fn open_map_url_rejects_out_of_range_or_non_finite_coordinates() {
    for (lat, lon) in [
        (90.0001, 0.0),
        (-90.0001, 0.0),
        (0.0, 180.0001),
        (0.0, -180.0001),
        (f64::NAN, 0.0),
        (0.0, f64::NAN),
        (f64::INFINITY, 0.0),
        (0.0, f64::NEG_INFINITY),
    ] {
        assert_eq!(open_map_url(lat, lon), None, "lat={lat}, lon={lon}");
    }
}

#[test]
fn scrubber_index_from_x_maps_rounded_clamped_positions() {
    assert_eq!(scrubber_index_from_x(24.0, 24.0, 400.0, 5), Some(0));
    assert_eq!(scrubber_index_from_x(424.0, 24.0, 400.0, 5), Some(4));
    assert_eq!(scrubber_index_from_x(0.0, 24.0, 400.0, 5), Some(0));
    assert_eq!(scrubber_index_from_x(500.0, 24.0, 400.0, 5), Some(4));
    // 174px is halfway between the centers of index 1 and index 2; rounding goes up.
    assert_eq!(scrubber_index_from_x(174.0, 24.0, 400.0, 5), Some(2));
    assert_eq!(scrubber_index_from_x(173.9, 24.0, 400.0, 5), Some(1));
    assert_eq!(scrubber_index_from_x(100.0, 24.0, 400.0, 1), Some(0));
}

#[test]
fn scrubber_index_from_x_rejects_empty_or_degenerate_tracks() {
    assert_eq!(scrubber_index_from_x(50.0, 24.0, 400.0, 0), None);
    assert_eq!(scrubber_index_from_x(50.0, 24.0, 0.0, 3), None);
    assert_eq!(scrubber_index_from_x(50.0, 24.0, -10.0, 3), None);
    assert_eq!(scrubber_index_from_x(f32::NAN, 24.0, 400.0, 3), None);
    assert_eq!(scrubber_index_from_x(50.0, f32::INFINITY, 400.0, 3), None);
    assert_eq!(scrubber_index_from_x(50.0, 24.0, f32::NAN, 3), None);
    assert_eq!(scrubber_index_from_x(f32::INFINITY, 24.0, 400.0, 3), None);
}

#[test]
fn scrubber_fill_fraction_is_monotonic_and_clamped() {
    assert_eq!(scrubber_fill_fraction(0, 0), 0.0);
    assert_eq!(scrubber_fill_fraction(0, 4), 0.0);
    assert!((scrubber_fill_fraction(1, 4) - 1.0 / 3.0).abs() < 1e-6);
    assert!((scrubber_fill_fraction(2, 4) - 2.0 / 3.0).abs() < 1e-6);
    assert_eq!(scrubber_fill_fraction(3, 4), 1.0);
    assert_eq!(scrubber_fill_fraction(99, 4), 1.0);
    assert_eq!(scrubber_fill_fraction(0, 1), 0.0);
}

#[test]
fn scrubber_fill_right_edge_maps_back_to_the_same_index() {
    let (track_left, track_width) = (24.0_f32, 400.0_f32);
    for len in [2_usize, 3, 4, 5, 10] {
        for index in 0..len {
            let fill = scrubber_fill_fraction(index, len);
            assert!(
                (0.0..=1.0).contains(&fill),
                "len={len}, index={index}, fill={fill}"
            );
            let edge_x = track_left + track_width * fill;
            assert_eq!(
                scrubber_index_from_x(edge_x, track_left, track_width, len),
                Some(index),
                "fill right edge must map back to the same index (len={len}, index={index})"
            );
        }
    }
    // Explicit len=4 contract from the review.
    assert_eq!(scrubber_fill_fraction(0, 4), 0.0);
    let mid_fill = scrubber_fill_fraction(2, 4);
    assert!((mid_fill - 0.666_666_7).abs() < 1e-6);
    assert_eq!(
        scrubber_index_from_x(
            track_left + track_width * mid_fill,
            track_left,
            track_width,
            4
        ),
        Some(2)
    );
    assert_eq!(scrubber_fill_fraction(3, 4), 1.0);
    assert_eq!(
        scrubber_index_from_x(track_left + track_width, track_left, track_width, 4),
        Some(3)
    );
}

#[test]
fn scrubber_jump_needed_skips_same_index_dispatches() {
    assert_eq!(scrubber_jump_needed(None, 0), Some(0));
    assert_eq!(scrubber_jump_needed(Some(2), 2), None);
    assert_eq!(scrubber_jump_needed(Some(2), 3), Some(3));
    assert_eq!(scrubber_jump_needed(Some(0), 0), None);
}

#[test]
fn scrubber_hit_test_covers_only_the_track_band() {
    let (view_w, view_h) = (800.0_f32, 600.0_f32);
    let center_y = 600.0 - 71.0;
    assert!(scrubber_hit_test(400.0, center_y, view_w, view_h));
    assert!(scrubber_hit_test(24.0, 600.0 - 60.0, view_w, view_h));
    assert!(scrubber_hit_test(776.0, 600.0 - 82.0, view_w, view_h));
    assert!(!scrubber_hit_test(10.0, center_y, view_w, view_h));
    assert!(!scrubber_hit_test(790.0, center_y, view_w, view_h));
    assert!(!scrubber_hit_test(400.0, 600.0 - 59.0, view_w, view_h));
    assert!(!scrubber_hit_test(400.0, 600.0 - 83.0, view_w, view_h));
    assert!(!scrubber_hit_test(400.0, center_y, 40.0, view_h));
    assert!(!scrubber_hit_test(f32::NAN, center_y, view_w, view_h));
    assert!(!scrubber_hit_test(400.0, center_y, view_w, f32::NAN));
}

#[test]
fn scrubber_drag_keeps_bottom_bar_visible_and_defaults_are_compatible() {
    let mut ui = ShellUiState::default();
    assert!(!ui.scrubber_dragging);
    assert_eq!(ui.scrubber_last_index, None);

    let list = DocumentList::from_paths(
        vec![PathBuf::from("a.png"), PathBuf::from("b.png")],
        Some(0),
    );
    let (session, _) = ViewerSession::from_document_list(list);
    let snap = session.snapshot();
    assert!(!ui.is_bottom_bar_visible(&snap, false));
    ui.scrubber_dragging = true;
    assert!(
        ui.is_bottom_bar_visible(&snap, false),
        "scrubber drag must keep the bottom bar visible outside the hover zone"
    );
    ui.scrubber_dragging = false;
    assert!(!ui.is_bottom_bar_visible(&snap, false));
}

#[test]
fn move_file_without_overwrite_moves_successfully_and_creates_destination() {
    let dir = TempDir::new("move-success");
    let src_dir = dir.path().join("src");
    let dest_dir = dir.path().join("nested").join("dest");
    fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
    let src = src_dir.join("photo.png");
    fs::write(&src, b"payload-bytes").unwrap_or_else(|err| panic!("write src: {err}"));

    let moved = move_file_without_overwrite(&src, &dest_dir)
        .unwrap_or_else(|err| panic!("move should succeed: {err}"));
    assert_eq!(moved, dest_dir.join("photo.png"));
    assert!(
        !src.exists(),
        "source must disappear after a successful move"
    );
    assert_eq!(
        fs::read(&moved).unwrap_or_else(|err| panic!("read moved: {err}")),
        b"payload-bytes"
    );
    assert!(
        dest_dir.is_dir(),
        "destination directory must be auto-created"
    );
}

#[test]
fn move_file_without_overwrite_refuses_existing_target_and_preserves_source() {
    let dir = TempDir::new("move-exists");
    let src_dir = dir.path().join("src");
    let dest_dir = dir.path().join("dest");
    fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
    fs::create_dir_all(&dest_dir).unwrap_or_else(|err| panic!("create dest dir: {err}"));
    let src = src_dir.join("photo.png");
    let existing = dest_dir.join("photo.png");
    fs::write(&src, b"source-content").unwrap_or_else(|err| panic!("write src: {err}"));
    fs::write(&existing, b"existing-content").unwrap_or_else(|err| panic!("write existing: {err}"));

    let err = match move_file_without_overwrite(&src, &dest_dir) {
        Ok(path) => panic!("expected target-exists error, got {path:?}"),
        Err(err) => err,
    };
    assert!(
        matches!(err, MoveFileError::TargetExists(_)),
        "unexpected error: {err:?}"
    );
    assert!(
        err.to_string().to_lowercase().contains("exists"),
        "error should explain collision: {err}"
    );
    assert!(
        src.exists(),
        "source must be preserved when destination exists"
    );
    assert_eq!(
        fs::read(&src).unwrap_or_else(|err| panic!("read src: {err}")),
        b"source-content"
    );
    assert_eq!(
        fs::read(&existing).unwrap_or_else(|err| panic!("read existing: {err}")),
        b"existing-content"
    );
}

#[test]
fn move_file_without_overwrite_reports_missing_source_as_io_error() {
    let dir = TempDir::new("move-missing");
    let src = dir.path().join("missing.png");
    let dest_dir = dir.path().join("dest");
    let err = match move_file_without_overwrite(&src, &dest_dir) {
        Ok(path) => panic!("expected io error, got {path:?}"),
        Err(err) => err,
    };
    assert!(
        matches!(err, MoveFileError::Io { .. }),
        "unexpected error: {err:?}"
    );
    assert!(!dest_dir.join("missing.png").exists());
}

#[test]
fn concurrent_moves_to_the_same_target_never_overwrite_and_keep_loser_sources() {
    const MOVERS: usize = 8;
    let dir = TempDir::new("move-race");
    let dest_dir = dir.path().join("dest");
    fs::create_dir_all(&dest_dir).unwrap_or_else(|err| panic!("create dest dir: {err}"));
    let mut sources = Vec::new();
    for index in 0..MOVERS {
        let src_dir = dir.path().join(format!("src-{index}"));
        fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
        let src = src_dir.join("photo.png");
        let payload = format!("payload-{index}");
        fs::write(&src, payload.as_bytes()).unwrap_or_else(|err| panic!("write src: {err}"));
        sources.push((src, payload));
    }
    let barrier = Arc::new(Barrier::new(MOVERS));
    let mut handles = Vec::new();
    for (src, payload) in sources.clone() {
        let dest_dir = dest_dir.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            let result = move_file_without_overwrite(&src, &dest_dir);
            (payload, result)
        }));
    }
    let mut winners = Vec::new();
    let mut loser_count = 0_usize;
    for handle in handles {
        let (payload, result) = handle
            .join()
            .unwrap_or_else(|_| panic!("mover thread panicked"));
        match result {
            Ok(path) => {
                assert_eq!(path, dest_dir.join("photo.png"));
                winners.push(payload);
            }
            Err(MoveFileError::TargetExists(_)) => loser_count += 1,
            Err(other) => panic!("unexpected concurrent move error: {other:?}"),
        }
    }
    assert_eq!(winners.len(), 1, "exactly one concurrent mover must win");
    assert_eq!(loser_count, MOVERS - 1);
    let target = dest_dir.join("photo.png");
    let target_content =
        fs::read_to_string(&target).unwrap_or_else(|err| panic!("read winning target: {err}"));
    assert_eq!(target_content, winners[0]);
    for (src, payload) in sources {
        if payload == winners[0] {
            assert!(!src.exists(), "winner source must be removed");
        } else {
            assert_eq!(
                fs::read_to_string(&src).unwrap_or_else(|err| panic!("read loser source: {err}")),
                payload,
                "loser source must be preserved byte-for-byte"
            );
        }
    }
}

#[test]
fn update_notice_clearance_shifts_exif_only_when_notice_visible_and_narrow() {
    assert_eq!(update_notice_exif_clearance(640.0, false), 0.0);
    assert_eq!(update_notice_exif_clearance(320.0, false), 0.0);
    assert_eq!(update_notice_exif_clearance(641.0, true), 0.0);
    assert_eq!(update_notice_exif_clearance(1280.0, true), 0.0);
    assert_eq!(update_notice_exif_clearance(f32::NAN, true), 0.0);

    let narrow_640 = update_notice_exif_clearance(640.0, true);
    let reserved_640 = update_notice_reserved_height(640.0);
    assert!(narrow_640 > 0.0);
    assert_eq!(narrow_640, reserved_640);
    assert!(reserved_640 >= 36.0);
    assert!(
        update_notice_reserved_height(300.0) >= 100.0,
        "very narrow notice needs room for three wrapped rows"
    );
    assert!(update_notice_reserved_height(320.0) >= reserved_640);
    assert!(update_notice_exif_clearance(320.0, true) >= narrow_640);
    // EXIF base top offset is top_chrome + 12 while the notice starts at top_chrome + 8.
    let notice_top = 8.0;
    let exif_top_with_clearance = 12.0 + narrow_640;
    assert!(
        exif_top_with_clearance >= notice_top + reserved_640,
        "EXIF overlay must start below the reserved update-notice band"
    );
}

#[test]
fn top_banner_clearance_handles_both_banners_across_mid_and_narrow_widths() {
    for width in [900.0_f32, 640.0, 480.0, 360.0] {
        assert_eq!(top_banner_exif_clearance(width, false, false), 0.0);
        let notice = top_banner_exif_clearance(width, true, false);
        let whats_new = top_banner_exif_clearance(width, false, true);
        let both = top_banner_exif_clearance(width, true, true);

        assert!(notice > 0.0, "notice needs clearance at {width}px");
        assert!(whats_new > 0.0, "What's New needs clearance at {width}px");
        assert_eq!(both, notice + whats_new);
        if width <= 640.0 {
            assert_eq!(notice, update_notice_exif_clearance(width, true));
        }

        // Both banners start at top_chrome + 8 while EXIF starts at top_chrome + 12.
        assert!(12.0 + both >= 8.0 + notice + whats_new);
        assert!(whats_new >= update_notice_reserved_height(width));
    }

    assert_eq!(top_banner_exif_clearance(1280.0, true, true), 0.0);
    assert_eq!(top_banner_exif_clearance(1280.0, false, true), 0.0);
    assert_eq!(
        top_banner_exif_clearance(640.0, true, true),
        top_banner_exif_clearance(480.0, true, true)
            .min(top_banner_exif_clearance(640.0, true, true))
    );
    assert!(
        top_banner_exif_clearance(360.0, true, true)
            >= top_banner_exif_clearance(480.0, true, true)
    );
    for notice in [false, true] {
        for whats_new in [false, true] {
            assert_eq!(top_banner_exif_clearance(f32::NAN, notice, whats_new), 0.0);
            assert_eq!(
                top_banner_exif_clearance(f32::INFINITY, notice, whats_new),
                0.0
            );
        }
    }
}

#[test]
fn new_interaction_i18n_keys_resolve_in_en_and_zh_without_bidi_isolates() {
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        for key in [
            "menu-gps",
            "gps-unavailable-toast",
            "panel-sort-taken-asc",
            "panel-sort-taken-desc",
            "panel-sort-created-asc",
            "panel-sort-created-desc",
            "dialog-photofolders-move",
            "dialog-photofolders-open",
            "osd-moved-to-folder",
            "error-move-exists",
            "error-move-failed",
        ] {
            let val = tr.t(key);
            assert_ne!(val, key, "unresolved key {key} in {code}");
            assert!(!val.trim().is_empty(), "empty key {key} in {code}");
            assert!(
                !val.contains('\u{2068}') && !val.contains('\u{2069}'),
                "bidi isolate in {key}/{code}: {val}"
            );
        }
        let moved = tr.t_args(
            "osd-moved-to-folder",
            &[("name", FluentValue::from("Album"))],
        );
        assert!(
            moved.contains("Album"),
            "moved toast missing folder name in {code}: {moved}"
        );
        assert!(!moved.contains('\u{2068}') && !moved.contains('\u{2069}'));
        let failed = tr.t_args(
            "error-move-failed",
            &[("error", FluentValue::from("disk full"))],
        );
        assert!(
            failed.contains("disk full"),
            "move error missing detail in {code}: {failed}"
        );
        assert!(!failed.contains('\u{2068}') && !failed.contains('\u{2069}'));
    }
    assert_eq!(Translator::new("en").t("menu-gps"), "GPS");
}

#[test]
fn locale_sources_are_free_of_legacy_symbol_glyphs() {
    const LEGACY_UI_GLYPHS: &[char] = &[
        '🖼', '📁', '📋', '☰', '✏', 'ⓘ', '✕', '⧉', '↻', '↺', '◀', '▶', '⛶', '⤢', '❐', '□', '✓', '✔',
    ];
    for spec in SUPPORTED_LOCALES {
        for &glyph in LEGACY_UI_GLYPHS {
            assert!(
                !spec.ftl_source.contains(glyph),
                "locale `{}` still contains legacy symbol glyph {glyph:?}",
                spec.code
            );
        }
    }
}

#[test]
fn header_and_transform_labels_are_text_only() {
    for (code, ccw) in [("en", "CCW"), ("zh-CN", "逆时针")] {
        let tr = Translator::new(code);
        assert_eq!(tr.t("menu-hdr-unchecked"), "HDR");
        for key in ["menu-hdr-checked", "ctx-hdr-checked"] {
            let label = tr.t(key);
            assert!(
                label.starts_with("HDR"),
                "{key} in {code} must remain HDR-labelled"
            );
            assert_ne!(
                label, "HDR",
                "{key} in {code} must distinguish the enabled state without glyphs"
            );
        }
        assert_eq!(tr.t("panel-transform-ccw"), ccw);
    }
}
