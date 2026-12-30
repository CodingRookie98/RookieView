// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.0 E-3 UI contracts: Meta Information modal model, thumbnail strip logic,
//! paired-file group badges, grouped delete confirmation, and bilingual FTL keys.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use fluent_bundle::FluentValue;
use rv_core::{
    AppConfig, DecodedImage, DeleteMode, DocumentList, Effect, FormatKind, ImageDecoder,
    ImageError, ImageMetadata, ViewerSession,
};
use rv_ui::chrome::osd_toast_right_inset;
use rv_ui::delete_flow::{
    DeleteDialog, DeletePlan, DeleteTarget, confirm_delete_dialog, grouped_delete_file_names,
    open_delete_dialog, plan_delete_command_with_links,
};
use rv_ui::dialogs::file_navigator_strip::{
    FILE_NAV_STRIP_REQUEST_MARGIN, StripTileStatus, compute_strip_window, strip_layout,
    strip_request_paths, strip_request_range, strip_tile_status_with_failure, strip_tile_style,
    strip_tile_style_with_failure,
};
use rv_ui::dialogs::group_labels::{
    PairedIndex, companions_with_fallback, linked_companions_for_path, linked_operation_file_names,
    paired_badge_for_path, scan_paired_candidates, scan_paired_dirs,
};
use rv_ui::dialogs::meta_info::{
    META_SECTION_EXIF, META_SECTION_FILE, META_SECTION_IMAGE, META_SECTION_NOTES,
    build_meta_information, format_meta_information_clipboard_text, meta_modal_size,
    meta_path_for_log,
};
use rv_ui::i18n::Translator;
use rv_ui::shell::{
    HostPlatform, NoopHostPlatform, NoopTelemetry, ShellConfig, ThumbnailFrame, ThumbnailProvider,
};
use rv_ui::ui_actions::ShellUiState;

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
            "rookieview-rv-ui-e3-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap_or_else(|err| panic!("create temp dir: {err}"));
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

struct StubDecoder;

impl ImageDecoder for StubDecoder {
    fn decode_path(&self, _path: &Path) -> Result<DecodedImage, ImageError> {
        Err(ImageError::Unsupported("stub".into()))
    }

    fn decode_bytes(
        &self,
        _bytes: &[u8],
        _declared: Option<FormatKind>,
    ) -> Result<DecodedImage, ImageError> {
        Err(ImageError::Unsupported("stub".into()))
    }
}

fn full_metadata() -> ImageMetadata {
    ImageMetadata {
        file_name: "cover.jpg".to_owned(),
        file_size_bytes: 1536,
        modified_unix_secs: Some(1_700_000_000),
        width: Some(1600),
        height: Some(1200),
        format: Some(FormatKind::Jpeg),
        camera_make: Some("Canon".to_owned()),
        camera_model: Some("EOS R5".to_owned()),
        software: Some("Firmware 1.8".to_owned()),
        taken_at: Some("2026:12:17 12:00:00".to_owned()),
        exposure_time: Some("1/250".to_owned()),
        f_number: Some("f/2.8".to_owned()),
        iso: Some(100),
        focal_length: Some("50mm".to_owned()),
        gps_lat_lon: Some((35.6762, 139.6503)),
        artist: Some("Jane Doe".to_owned()),
        copyright: Some("(c) 2026 Jane Doe".to_owned()),
        lens_model: Some("RF 24-70mm F2.8 L IS USM".to_owned()),
        exposure_program: Some("Aperture priority".to_owned()),
        metering_mode: Some("Multi-segment".to_owned()),
        flash: Some("No flash".to_owned()),
        white_balance: Some("Auto".to_owned()),
        color_space: Some("sRGB".to_owned()),
        bit_depth: Some(14),
        pixel_format: Some("RGB".to_owned()),
        orientation: Some(6),
        gain_map: None,
    }
}

fn session_with_metadata(meta: Option<ImageMetadata>) -> ViewerSession {
    let list = DocumentList::from_paths(vec![PathBuf::from("album/cover.jpg")], Some(0));
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Some(meta) = meta else {
        return session;
    };
    let id = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::ExtractMetadata { id, .. } => Some(*id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("expected ExtractMetadata effect: {effects:?}"));
    assert!(session.on_metadata(id, meta));
    session
}

fn row_value(
    sections: &[rv_ui::dialogs::meta_info::MetaSection],
    section: &str,
    label: &str,
) -> Option<String> {
    sections
        .iter()
        .find(|s| s.key == section)
        .and_then(|s| s.rows.iter().find(|row| row.label == label))
        .map(|row| row.value.clone())
}

#[test]
fn meta_information_builds_four_sections_with_every_full_field() {
    let session = session_with_metadata(Some(full_metadata()));
    let tr = Translator::new("en");
    let snap = session.snapshot();
    let sections = build_meta_information(&snap, &tr);

    let keys: Vec<&str> = sections.iter().map(|s| s.key).collect();
    assert_eq!(
        keys,
        vec![
            META_SECTION_FILE,
            META_SECTION_IMAGE,
            META_SECTION_EXIF,
            META_SECTION_NOTES
        ]
    );
    assert_eq!(sections[0].title, tr.t("meta-section-file"));
    assert_eq!(sections[1].title, tr.t("meta-section-image"));
    assert_eq!(sections[2].title, tr.t("meta-section-exif"));
    assert_eq!(sections[3].title, tr.t("meta-section-notes"));

    let file = |key: &str| row_value(&sections, META_SECTION_FILE, &tr.t(key));
    assert_eq!(file("meta-label-file-name"), Some("cover.jpg".to_owned()));
    assert_eq!(
        file("meta-label-file-path"),
        Some("album/cover.jpg".to_owned())
    );
    assert_eq!(file("meta-label-file-size"), Some("1.5 KB".to_owned()));
    assert_eq!(
        file("meta-label-file-modified"),
        Some("2023-11-14 22:13:20 UTC".to_owned())
    );

    let image = |key: &str| row_value(&sections, META_SECTION_IMAGE, &tr.t(key));
    assert_eq!(
        image("meta-label-dimensions"),
        Some("1600 x 1200".to_owned())
    );
    assert_eq!(image("meta-label-format"), Some("JPEG".to_owned()));
    assert_eq!(image("meta-label-bit-depth"), Some("14-bit".to_owned()));
    assert_eq!(image("meta-label-pixel-format"), Some("RGB".to_owned()));
    assert_eq!(image("meta-label-color-space"), Some("sRGB".to_owned()));
    assert_eq!(image("meta-label-orientation"), Some("6".to_owned()));

    let exif = |key: &str| row_value(&sections, META_SECTION_EXIF, &tr.t(key));
    assert_eq!(exif("meta-label-camera-make"), Some("Canon".to_owned()));
    assert_eq!(exif("meta-label-camera-model"), Some("EOS R5".to_owned()));
    assert_eq!(
        exif("meta-label-lens-model"),
        Some("RF 24-70mm F2.8 L IS USM".to_owned())
    );
    assert_eq!(exif("meta-label-software"), Some("Firmware 1.8".to_owned()));
    assert_eq!(
        exif("meta-label-taken"),
        Some("2026:12:17 12:00:00".to_owned())
    );
    assert_eq!(exif("meta-label-exposure"), Some("1/250".to_owned()));
    assert_eq!(exif("meta-label-aperture"), Some("f/2.8".to_owned()));
    assert_eq!(exif("meta-label-iso"), Some("100".to_owned()));
    assert_eq!(exif("meta-label-focal"), Some("50mm".to_owned()));
    assert_eq!(
        exif("meta-label-exposure-program"),
        Some("Aperture priority".to_owned())
    );
    assert_eq!(
        exif("meta-label-metering-mode"),
        Some("Multi-segment".to_owned())
    );
    assert_eq!(exif("meta-label-flash"), Some("No flash".to_owned()));
    assert_eq!(exif("meta-label-white-balance"), Some("Auto".to_owned()));

    let notes = |key: &str| row_value(&sections, META_SECTION_NOTES, &tr.t(key));
    assert_eq!(notes("meta-label-artist"), Some("Jane Doe".to_owned()));
    assert_eq!(
        notes("meta-label-copyright"),
        Some("(c) 2026 Jane Doe".to_owned())
    );
    assert_eq!(
        notes("meta-label-gps"),
        Some("35.676200, 139.650300".to_owned())
    );

    // Every declared label in the four groups is present exactly once.
    assert_eq!(sections[0].rows.len(), 4);
    assert_eq!(sections[1].rows.len(), 6);
    assert_eq!(sections[2].rows.len(), 13);
    assert_eq!(sections[3].rows.len(), 3);
}

#[test]
fn meta_information_tolerates_missing_metadata_and_invalid_gps() {
    let tr = Translator::new("en");
    let missing = tr.t("meta-value-missing");
    assert_eq!(missing, "—");
    assert_eq!(Translator::new("zh-CN").t("meta-value-missing"), "—");

    // No extracted metadata at all: rows remain structured and display the placeholder.
    let session = session_with_metadata(None);
    let snap = session.snapshot();
    assert!(snap.document.metadata.is_none());
    let sections = build_meta_information(&snap, &tr);
    assert_eq!(sections.len(), 4);
    assert_eq!(
        row_value(&sections, META_SECTION_FILE, &tr.t("meta-label-file-name")),
        Some("cover.jpg".to_owned())
    );
    assert_eq!(
        row_value(&sections, META_SECTION_FILE, &tr.t("meta-label-file-path")),
        Some("album/cover.jpg".to_owned())
    );
    assert_eq!(
        row_value(&sections, META_SECTION_FILE, &tr.t("meta-label-file-size")),
        Some(missing.clone())
    );
    for section in &sections[1..] {
        for row in &section.rows {
            assert_eq!(row.value, missing, "missing value for {}", row.label);
        }
    }

    // Partial metadata and non-finite coordinates degrade per-field.
    let partial = ImageMetadata {
        file_name: "partial.jpg".to_owned(),
        width: Some(800),
        height: None,
        format: Some(FormatKind::Png),
        gps_lat_lon: Some((f64::NAN, 0.0)),
        ..ImageMetadata::default()
    };
    let session = session_with_metadata(Some(partial));
    let sections = build_meta_information(&session.snapshot(), &tr);
    assert_eq!(
        row_value(
            &sections,
            META_SECTION_IMAGE,
            &tr.t("meta-label-dimensions")
        ),
        Some(missing.clone())
    );
    assert_eq!(
        row_value(&sections, META_SECTION_IMAGE, &tr.t("meta-label-format")),
        Some("PNG".to_owned())
    );
    assert_eq!(
        row_value(&sections, META_SECTION_NOTES, &tr.t("meta-label-gps")),
        Some(missing)
    );
    assert!(!format_meta_information_clipboard_text(&session.snapshot(), &tr).contains("NaN"));
}

#[test]
fn meta_information_clipboard_text_is_readable_bilingual_and_keeps_path_out_of_logs() {
    let session = session_with_metadata(Some(full_metadata()));
    let snap = session.snapshot();
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        let text = format_meta_information_clipboard_text(&snap, &tr);
        for section_key in [
            "meta-section-file",
            "meta-section-image",
            "meta-section-exif",
            "meta-section-notes",
        ] {
            assert!(
                text.contains(&tr.t(section_key)),
                "clipboard text missing section {section_key} in {code}: {text}"
            );
        }
        assert!(text.contains("cover.jpg"), "{code}: {text}");
        assert!(text.contains("album/cover.jpg"), "{code}: {text}");
        assert!(text.contains("Canon"), "{code}: {text}");
        assert!(text.contains("Jane Doe"), "{code}: {text}");
        assert!(text.contains("35.676200, 139.650300"), "{code}: {text}");
        assert!(
            text.contains("14-bit") || text.contains("14 位"),
            "{code}: {text}"
        );
        assert!(!text.contains('\u{2068}') && !text.contains('\u{2069}'));
    }

    let en = format_meta_information_clipboard_text(&snap, &Translator::new("en"));
    let zh = format_meta_information_clipboard_text(&snap, &Translator::new("zh-CN"));
    assert_ne!(en, zh, "clipboard copy must be localized");

    // The full path is UI/clipboard-only; log formatting never leaks it unless debug logging is on.
    let private = Path::new("C:/Users/private/album/cover.jpg");
    let redacted = meta_path_for_log(private, false);
    assert_eq!(redacted, "<redacted>.jpg");
    assert!(!redacted.contains("private"));
    assert!(!redacted.contains("album"));
    assert_eq!(
        meta_path_for_log(private, true),
        "C:/Users/private/album/cover.jpg"
    );
}

#[test]
fn paired_group_badges_label_raw_jpeg_and_psd_clip_without_claiming_clip_decodes() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");

    let raw_group = vec![
        PathBuf::from("album/IMG_0001.JPG"),
        PathBuf::from("album/IMG_0001.CR2"),
    ];
    for target in ["album/IMG_0001.JPG", "album/IMG_0001.CR2"] {
        let badge = paired_badge_for_path(&raw_group, Path::new(target), &en)
            .unwrap_or_else(|| panic!("expected raw+jpeg badge for {target}"));
        assert_eq!(badge.label, "JPG + CR2");
        assert!(
            badge.sidecar_note.is_none(),
            "RAW companion is grouping-only, not the .clip sidecar"
        );
    }
    assert_eq!(
        paired_badge_for_path(&raw_group, Path::new("album/other.jpg"), &en),
        None
    );
    assert_eq!(
        paired_badge_for_path(
            &[PathBuf::from("album/solo.jpg")],
            Path::new("album/solo.jpg"),
            &en
        ),
        None
    );

    let clip_group = vec![
        PathBuf::from("art/cover.PSD"),
        PathBuf::from("art/cover.CLIP"),
    ];
    let badge = paired_badge_for_path(&clip_group, Path::new("art/cover.PSD"), &en)
        .unwrap_or_else(|| panic!("expected psd+clip badge"));
    assert_eq!(badge.label, "PSD + CLIP");
    let note = badge
        .sidecar_note
        .unwrap_or_else(|| panic!("PSD + CLIP must flag the .clip companion"));
    assert!(note.contains(".clip"), "{note}");
    assert!(
        note.contains("not supported"),
        ".clip must not be presented as previewable: {note}"
    );

    let zh_badge = paired_badge_for_path(&clip_group, Path::new("art/cover.PSD"), &zh)
        .unwrap_or_else(|| panic!("expected zh badge"));
    assert_eq!(zh_badge.label, "PSD + CLIP");
    let zh_note = zh_badge.sidecar_note.unwrap_or_default();
    assert!(zh_note.contains("暂不支持预览"), "{zh_note}");

    // .clip is never a decodable format; .psd is.
    assert_eq!(FormatKind::from_path(Path::new("art/cover.clip")), None);
    assert_eq!(
        FormatKind::from_path(Path::new("art/cover.PSD")),
        Some(FormatKind::Psd)
    );

    assert_eq!(
        linked_operation_file_names(&raw_group, Path::new("album/IMG_0001.JPG")),
        vec!["IMG_0001.JPG".to_owned(), "IMG_0001.CR2".to_owned()]
    );
    assert_eq!(
        linked_operation_file_names(&clip_group, Path::new("art/cover.PSD")),
        vec!["cover.PSD".to_owned(), "cover.CLIP".to_owned()]
    );
    assert_eq!(
        linked_companions_for_path(&raw_group, Path::new("album/IMG_0001.JPG")),
        vec![PathBuf::from("album/IMG_0001.CR2")]
    );
    assert_eq!(
        linked_companions_for_path(&raw_group, Path::new("album/solo.jpg")),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn paired_candidate_scan_reads_companions_from_the_same_directory() {
    let dir = TempDir::new("scan");
    let jpg = dir.path().join("Photo.JPG");
    let cr2 = dir.path().join("photo.CR2");
    let psd = dir.path().join("art.PSD");
    let clip = dir.path().join("art.CLIP");
    let notes = dir.path().join("notes.txt");
    for path in [&jpg, &cr2, &psd, &clip, &notes] {
        fs::write(path, b"x").unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
    }

    let files = vec![jpg.clone(), psd.clone(), notes.clone()];
    let candidates = scan_paired_candidates(&files);
    for expected in [&jpg, &cr2, &psd, &clip] {
        assert!(
            candidates.contains(expected),
            "scan missing {}: {candidates:?}",
            expected.display()
        );
    }
    assert!(
        !candidates.contains(&notes),
        "unpaired non-image files must not be collected"
    );

    let tr = Translator::new("en");
    let jpg_badge = paired_badge_for_path(&candidates, &jpg, &tr)
        .unwrap_or_else(|| panic!("scanned jpg should pair with cr2"));
    assert_eq!(jpg_badge.label, "JPG + CR2");
    let psd_badge = paired_badge_for_path(&candidates, &psd, &tr)
        .unwrap_or_else(|| panic!("scanned psd should pair with clip"));
    assert_eq!(psd_badge.label, "PSD + CLIP");
    assert!(psd_badge.sidecar_note.is_some());

    assert_eq!(
        linked_companions_for_path(&candidates, &jpg),
        vec![cr2],
        "companion list must never omit the RAW file"
    );
}

#[test]
fn grouped_delete_forces_confirmation_even_when_trash_confirmation_is_disabled() {
    let path = PathBuf::from("album/IMG_0001.JPG");
    let companions = vec![PathBuf::from("album/IMG_0001.CR2")];
    let config = AppConfig {
        group_paired_files: true,
        confirm_delete_to_trash: false,
        delete_mode: DeleteMode::RecycleBin,
        ..AppConfig::default()
    };
    let ui = ShellUiState::default();

    let plan = plan_delete_command_with_links(&ui, Some(&path), &config, false, companions.clone());
    let DeletePlan::Open(dialog) = plan else {
        panic!("grouped delete must open a confirmation dialog, got {plan:?}");
    };
    assert!(matches!(dialog, DeleteDialog::Confirm { .. }));
    assert_eq!(dialog.path(), path.as_path());
    assert_eq!(dialog.mode(), DeleteMode::RecycleBin);
    assert!(
        !dialog.allows_dont_ask(),
        "forced grouped confirmation must not offer a persistent bypass"
    );
    let target = dialog.target().clone();
    assert_eq!(target.linked_companions, companions);
    assert_eq!(
        grouped_delete_file_names(&target),
        vec!["IMG_0001.JPG".to_owned(), "IMG_0001.CR2".to_owned()]
    );

    let mut state = ShellUiState::default();
    assert!(open_delete_dialog(&mut state, dialog));
    let confirmed = confirm_delete_dialog(&mut state).expect("confirm dialog");
    assert_eq!(
        confirmed.target.path,
        PathBuf::from("album/IMG_0001.JPG"),
        "E-3 executes only the primary displayed file; companions stay untouched"
    );
    assert_eq!(confirmed.target.linked_companions, companions);
    assert!(!confirmed.disable_trash_confirmation);

    // With grouping off, the same companions are ignored and no dialog is forced.
    let disabled = AppConfig {
        group_paired_files: false,
        confirm_delete_to_trash: false,
        delete_mode: DeleteMode::RecycleBin,
        ..AppConfig::default()
    };
    let plan =
        plan_delete_command_with_links(&ui, Some(&path), &disabled, false, companions.clone());
    match plan {
        DeletePlan::Execute(target) => {
            assert_eq!(target.path, path);
            assert!(target.linked_companions.is_empty());
        }
        other => panic!("grouping off must preserve silent execute path, got {other:?}"),
    }

    // Permanent deletion still forces confirmation and keeps the companion list.
    let permanent = AppConfig {
        group_paired_files: true,
        confirm_delete_to_trash: false,
        delete_mode: DeleteMode::Permanent,
        ..AppConfig::default()
    };
    let plan = plan_delete_command_with_links(&ui, Some(&path), &permanent, false, companions);
    match plan {
        DeletePlan::Open(DeleteDialog::Confirm { target, .. }) => {
            assert_eq!(target.mode, DeleteMode::Permanent);
            assert_eq!(target.linked_companions.len(), 1);
        }
        other => panic!("permanent grouped delete must confirm, got {other:?}"),
    }

    let detached = DeleteTarget::detached(path, DeleteMode::RecycleBin);
    assert!(detached.linked_companions.is_empty());
}

#[test]
fn strip_window_requests_stay_bounded_and_tile_states_degrade_safely() {
    assert_eq!(compute_strip_window(0, 0), 0..0);
    assert_eq!(compute_strip_window(5, 2), 0..5);
    assert_eq!(compute_strip_window(100, 0), 0..8);
    assert_eq!(compute_strip_window(100, 50), 46..54);
    assert_eq!(compute_strip_window(100, 99), 92..100);
    assert_eq!(compute_strip_window(100, 9999), 92..100);

    let files: Vec<PathBuf> = (0..1000)
        .map(|index| PathBuf::from(format!("album/{index:04}.jpg")))
        .collect();
    let window = compute_strip_window(files.len(), 500);
    assert_eq!(window, 496..504);
    let request_range = strip_request_range(files.len(), &window);
    assert_eq!(request_range, 494..506);
    assert_eq!(request_range.len(), 8 + 2 * FILE_NAV_STRIP_REQUEST_MARGIN);
    let requested = strip_request_paths(&files, &window);
    assert_eq!(requested.len(), request_range.len());
    assert_eq!(requested[0], PathBuf::from("album/0494.jpg"));
    assert_eq!(
        requested[requested.len() - 1],
        PathBuf::from("album/0505.jpg")
    );
    assert!(
        requested.len() < files.len(),
        "strip must never request the whole directory at once"
    );
    assert_eq!(strip_request_range(3, &(0..3)), 0..3);
    assert_eq!(strip_request_range(0, &(0..0)), 0..0);

    let ready_frame = ThumbnailFrame {
        width: 2,
        height: 1,
        rgba8: Arc::from([255_u8, 0, 0, 255, 0, 255, 0, 255]),
    };
    assert!(ready_frame.is_valid());
    let invalid_frame = ThumbnailFrame {
        width: 2,
        height: 2,
        rgba8: Arc::from([0_u8; 4]),
    };
    assert!(!invalid_frame.is_valid());

    let ready_style = strip_tile_style(2, 2, true, Some(&ready_frame));
    assert_eq!(ready_style.status, StripTileStatus::Ready);
    assert!(ready_style.selected);
    assert_eq!(
        strip_tile_style(3, 2, false, Some(&ready_frame)).status,
        StripTileStatus::Ready
    );
    assert_eq!(
        strip_tile_style(1, 2, true, None).status,
        StripTileStatus::Decoding
    );
    assert_eq!(
        strip_tile_style(1, 2, true, Some(&invalid_frame)).status,
        StripTileStatus::Unavailable
    );
    let no_provider = strip_tile_style(0, 2, false, None);
    assert_eq!(no_provider.status, StripTileStatus::Unavailable);
    assert!(!no_provider.selected);

    // Narrow windows keep horizontal scrolling and reserve positive list height.
    let narrow = strip_layout(480.0);
    let regular = strip_layout(1200.0);
    assert!(narrow.narrow);
    assert!(!regular.narrow);
    assert!(narrow.horizontal_scroll);
    assert!(regular.horizontal_scroll);
    assert!(narrow.min_body_height_px > 0.0);
    assert!(narrow.max_body_height_px > narrow.min_body_height_px);
    assert!(
        (narrow.tile_width_px / narrow.tile_height_px - 3.0 / 2.0).abs() < 1e-6,
        "tiles must keep a fixed 3:2 container aspect"
    );
    assert!((regular.tile_width_px / regular.tile_height_px - 3.0 / 2.0).abs() < 1e-6);

    let minimal = ShellConfig::minimal(
        Arc::new(StubDecoder),
        |_t, w, h, b| Ok((w, h, b.to_vec())),
        std::rc::Rc::new(NoopTelemetry),
        "0.2.0",
    );
    assert!(
        minimal.media.thumbnail_pool.is_none(),
        "minimal shell config must default to no thumbnail provider"
    );
    let host: Arc<dyn HostPlatform> = Arc::new(NoopHostPlatform);
    assert!(host.find_sibling_folder(Path::new("a.png"), true).is_none());
    let port: Option<Arc<dyn ThumbnailProvider>> = None;
    assert!(port.is_none(), "ThumbnailProvider must stay object-safe");

    // Explicit failed outcome must render as Unavailable, never as a blank Decoding placeholder.
    assert_eq!(
        strip_tile_status_with_failure(true, None, true),
        StripTileStatus::Unavailable
    );
    assert_eq!(
        strip_tile_status_with_failure(true, Some(&invalid_frame), true),
        StripTileStatus::Unavailable
    );
    assert_eq!(
        strip_tile_status_with_failure(true, Some(&ready_frame), true),
        StripTileStatus::Ready
    );
    let failed_style = strip_tile_style_with_failure(1, 2, true, None, true);
    assert_eq!(failed_style.status, StripTileStatus::Unavailable);
    assert!(!failed_style.selected);
    let ready_style = strip_tile_style_with_failure(2, 2, true, Some(&ready_frame), true);
    assert_eq!(ready_style.status, StripTileStatus::Ready);
    assert!(ready_style.selected);
    assert!(ShellUiState::default().thumbnail_failures.is_empty());
}

#[test]
fn e3_ftl_keys_resolve_in_en_and_zh_with_matching_interpolation() {
    let keys = [
        "meta-dialog-title",
        "meta-section-file",
        "meta-section-image",
        "meta-section-exif",
        "meta-section-notes",
        "meta-label-file-name",
        "meta-label-file-path",
        "meta-label-file-size",
        "meta-label-file-modified",
        "meta-label-dimensions",
        "meta-label-format",
        "meta-label-bit-depth",
        "meta-label-pixel-format",
        "meta-label-color-space",
        "meta-label-orientation",
        "meta-label-camera-make",
        "meta-label-camera-model",
        "meta-label-lens-model",
        "meta-label-software",
        "meta-label-taken",
        "meta-label-exposure",
        "meta-label-aperture",
        "meta-label-iso",
        "meta-label-focal",
        "meta-label-exposure-program",
        "meta-label-metering-mode",
        "meta-label-flash",
        "meta-label-white-balance",
        "meta-label-artist",
        "meta-label-copyright",
        "meta-label-gps",
        "meta-value-missing",
        "meta-copy-all",
        "meta-copied-toast",
        "meta-open-in-map",
        "ctx-meta-info",
        "group-badge-label",
        "group-sidecar-not-previewable",
        "settings-group-paired-label",
        "settings-group-paired-files",
        "settings-group-paired-note",
        "delete-dialog-grouped-title",
        "delete-dialog-grouped-files-label",
        "delete-dialog-grouped-preserve-note",
        "osd-copied-with-companions-skipped",
        "osd-moved-with-companions-skipped",
    ];
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        for key in keys {
            let value = tr.t(key);
            assert_ne!(value, key, "unresolved key {key} in {code}");
            assert!(!value.trim().is_empty(), "empty key {key} in {code}");
            assert!(
                !value.contains('\u{2068}') && !value.contains('\u{2069}'),
                "bidi isolate in {key} ({code})"
            );
        }
        let dimensions = tr.t_args(
            "meta-value-dimensions",
            &[
                ("width", FluentValue::from("1600")),
                ("height", FluentValue::from("1200")),
            ],
        );
        assert!(dimensions.contains("1600") && dimensions.contains("1200"));
        let bit_depth = tr.t_args("meta-value-bit-depth", &[("bits", FluentValue::from("14"))]);
        assert!(bit_depth.contains("14"));
        let badge = tr.t_args(
            "group-badge-label",
            &[
                ("primary", FluentValue::from("JPG")),
                ("companions", FluentValue::from("CR2")),
            ],
        );
        assert_eq!(badge, "JPG + CR2");
        let sidecar = tr.t_args(
            "group-sidecar-not-previewable",
            &[("ext", FluentValue::from(".clip"))],
        );
        assert!(sidecar.contains(".clip"), "{sidecar}");
        for key in [
            "osd-copied-with-companions-skipped",
            "osd-moved-with-companions-skipped",
        ] {
            let text = tr.t_args(
                key,
                &[
                    ("name", FluentValue::from("Photos")),
                    ("names", FluentValue::from("photo.cr2")),
                ],
            );
            assert!(
                text.contains("Photos") && text.contains("photo.cr2"),
                "{key}: {text}"
            );
        }
    }
    for key in [
        "meta-dialog-title",
        "settings-group-paired-files",
        "group-sidecar-not-previewable",
        "delete-dialog-grouped-preserve-note",
    ] {
        let en = Translator::new("en").t(key);
        let zh = Translator::new("zh-CN").t(key);
        assert_ne!(en, zh, "key {key} must be localized in zh-CN");
    }
    let preserve = Translator::new("en").t("delete-dialog-grouped-preserve-note");
    assert!(
        preserve.contains("preserved") || preserve.contains("preserve"),
        "{preserve}"
    );
    assert!(!preserve.contains("E-4"), "{preserve}");
    assert!(
        preserve.contains("RAW") && preserve.contains(".clip"),
        "{preserve}"
    );
    let preserve_zh = Translator::new("zh-CN").t("delete-dialog-grouped-preserve-note");
    assert!(!preserve_zh.contains("E-4"), "{preserve_zh}");
    assert!(preserve_zh.contains("保留"), "{preserve_zh}");
}

#[test]
fn paired_index_is_order_independent_and_reformats_on_language_switch() {
    let dir = TempDir::new("paired_index");
    let jpg = dir.path().join("photo.jpg");
    let cr2 = dir.path().join("photo.cr2");
    let psd = dir.path().join("art.psd");
    let clip = dir.path().join("art.clip");
    let notes = dir.path().join("notes.txt");
    for path in [&jpg, &cr2, &psd, &clip, &notes] {
        fs::write(path, b"x").unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
    }

    let dirs = BTreeSet::from([dir.path().to_path_buf()]);
    let candidates = scan_paired_dirs(&dirs);
    assert!(!candidates.contains(&notes));
    let mut reversed = candidates.clone();
    reversed.reverse();
    let index = PairedIndex::build(&candidates, dirs.clone());
    let reversed_index = PairedIndex::build(&reversed, dirs.clone());
    assert!(index.is_ready_for_dir(dir.path()));
    assert_eq!(index.dirs_key(), &dirs);

    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let en_badge = index.badge_for_path(&psd, &en).expect("en psd badge");
    let zh_badge = index.badge_for_path(&psd, &zh).expect("zh psd badge");
    assert_eq!(en_badge.label, "PSD + CLIP");
    assert_eq!(zh_badge.label, "PSD + CLIP");
    assert_ne!(en_badge.sidecar_note, zh_badge.sidecar_note);
    assert!(
        en_badge
            .sidecar_note
            .as_deref()
            .is_some_and(|note| note.contains("not supported"))
    );
    assert!(
        zh_badge
            .sidecar_note
            .as_deref()
            .is_some_and(|note| note.contains("暂不支持"))
    );
    assert_eq!(
        index.badge_for_path(&psd, &en),
        reversed_index.badge_for_path(&psd, &en)
    );
    assert_eq!(index.companions_for_path(&jpg), vec![cr2]);
    assert_eq!(index.companions_for_path(&psd), vec![clip]);
    assert!(index.companions_for_path(&notes).is_empty());
    assert_eq!(index.badge_for_path(&psd, &en), Some(en_badge));
}

#[test]
fn delete_capture_falls_back_to_single_dir_when_index_unready() {
    let dir = TempDir::new("delete_fallback");
    let jpg = dir.path().join("target.jpg");
    let cr2 = dir.path().join("target.cr2");
    fs::write(&jpg, b"x").unwrap_or_else(|error| panic!("write jpg: {error}"));
    fs::write(&cr2, b"x").unwrap_or_else(|error| panic!("write cr2: {error}"));

    assert_eq!(
        companions_with_fallback(&PairedIndex::default(), &jpg, true),
        vec![cr2.clone()]
    );
    assert!(companions_with_fallback(&PairedIndex::default(), &jpg, false).is_empty());

    let dirs = BTreeSet::from([dir.path().to_path_buf()]);
    let ready = PairedIndex::build(&scan_paired_dirs(&dirs), dirs);
    assert!(ready.is_ready_for_dir(dir.path()));
    assert_eq!(companions_with_fallback(&ready, &jpg, true), vec![cr2]);
}

#[test]
fn meta_modal_size_clamps_for_240x180_and_caps_on_large_viewport() {
    assert_eq!(meta_modal_size(240.0, 180.0), (216.0, 156.0));
    assert_eq!(meta_modal_size(1920.0, 1080.0), (620.0, 640.0));
    assert_eq!(meta_modal_size(f32::NAN, f32::INFINITY), (620.0, 640.0));
    assert_eq!(meta_modal_size(0.0, 0.0), (1.0, 1.0));
}

#[test]
fn osd_toast_right_inset_clears_open_top_panel_on_wide_windows() {
    assert_eq!(osd_toast_right_inset(true, 520.0), 324.0);
    assert_eq!(osd_toast_right_inset(true, 1200.0), 324.0);
    assert_eq!(osd_toast_right_inset(true, 519.9), 14.0);
    assert_eq!(osd_toast_right_inset(false, 1200.0), 14.0);
    assert_eq!(osd_toast_right_inset(true, f32::NAN), 14.0);
}
