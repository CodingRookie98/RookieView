// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.3 T-4 UI & i18n contracts: BL-013 structured bilingual image errors,
//! BL-047 RawFirst grouping preference & index/badge/delete parity, and
//! BL-006 diagnostics export UI & toast/async contracts.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_core::{
    AppConfig, ArchiveErrorKind, Command, DocumentList, Effect, GroupingPreference, ImageError,
    ImageErrorKind, ViewerSession,
};
use rv_ui::dialogs::group_labels::{
    PairedIndex, companions_with_fallback_with_preference,
    linked_companions_for_path_with_preference, linked_operation_file_names_with_preference,
    paired_badge_for_path_with_preference, scan_paired_dirs,
};
use rv_ui::error_format::{
    format_diagnostics_export_error_toast, format_diagnostics_export_toast, format_image_error,
    format_image_error_kind,
};
use rv_ui::i18n::Translator;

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
            "rookieview-rv-ui-v023-t4-{label}-{}-{id}-{nanos}",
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

const ALL_IMAGE_ERROR_KINDS: [ImageErrorKind; 30] = [
    ImageErrorKind::IoNotFound,
    ImageErrorKind::IoPermissionDenied,
    ImageErrorKind::IoOther,
    ImageErrorKind::UnsupportedFormat,
    ImageErrorKind::HeifWicProbeInstalled,
    ImageErrorKind::HeifWicExtensionMissing,
    ImageErrorKind::HeifUnsupportedPlatform,
    ImageErrorKind::RawPluginMissing,
    ImageErrorKind::RawHostTimeout,
    ImageErrorKind::RawHostCrashed,
    ImageErrorKind::TooLargeFile,
    ImageErrorKind::TooLargeDimensions,
    ImageErrorKind::TooLargePixels,
    ImageErrorKind::TooLargeMemory,
    ImageErrorKind::DecodeEmpty,
    ImageErrorKind::DecodeFormatMismatch,
    ImageErrorKind::DecodeCorrupt,
    ImageErrorKind::DecodeUnsupportedVariant,
    ImageErrorKind::Cancelled,
    ImageErrorKind::ArchivePasswordRequired,
    ImageErrorKind::ArchiveWrongPassword,
    ImageErrorKind::ArchiveEncryptedHeader,
    ImageErrorKind::ArchiveNestingLimitExceeded,
    ImageErrorKind::ArchiveBombOrQuotaExceeded,
    ImageErrorKind::ArchiveUnsafeEntryPath,
    ImageErrorKind::ArchiveExternalToolMissing,
    ImageErrorKind::ArchiveExternalToolTooOld,
    ImageErrorKind::ArchiveUnsupportedCompression,
    ImageErrorKind::ArchiveMultiVolumeUnsupported,
    ImageErrorKind::ArchiveCorrupt,
];

const FORBIDDEN_ZH_ERROR_SNIPPETS: [&str; 10] = [
    "decode error:",
    "io error:",
    "unsupported image:",
    "image too large:",
    "decode cancelled",
    "empty image data",
    "format mismatch",
    "timed out",
    "crashed",
    "permission denied",
];

#[test]
fn bl013_all_30_image_error_kinds_localize_naturally_in_en_and_zh_cn() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");

    for kind in ALL_IMAGE_ERROR_KINDS {
        let en_text = format_image_error_kind(kind, &en);
        let zh_text = format_image_error_kind(kind, &zh);
        assert!(
            !en_text.trim().is_empty(),
            "en text for {kind:?} must be non-empty"
        );
        assert!(
            !zh_text.trim().is_empty(),
            "zh-CN text for {kind:?} must be non-empty"
        );
        assert!(
            !en_text.starts_with("error-kind-"),
            "en key unresolved for {kind:?}: {en_text}"
        );
        assert!(
            !zh_text.starts_with("error-kind-"),
            "zh-CN key unresolved for {kind:?}: {zh_text}"
        );
        assert_ne!(
            en_text, zh_text,
            "zh-CN translation for {kind:?} must differ from English"
        );

        let zh_lower = zh_text.to_ascii_lowercase();
        for forbidden in FORBIDDEN_ZH_ERROR_SNIPPETS {
            assert!(
                !zh_lower.contains(forbidden),
                "zh-CN translation for {kind:?} leaked raw English `{forbidden}`: {zh_text}"
            );
        }
    }
}

#[test]
fn bl013_format_image_error_maps_concrete_errors_without_leaking_english_into_zh() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let errors = [
        ImageError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "missing.png",
        )),
        ImageError::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "locked.png",
        )),
        ImageError::Io(std::io::Error::other("disk failure")),
        ImageError::Unsupported("unsupported file extension: .xyz".to_owned()),
        ImageError::Unsupported("HEIF/HEIC WIC codec is installed on this system".to_owned()),
        ImageError::Unsupported("HEIF/HEIC extension not installed".to_owned()),
        ImageError::Unsupported("HEIF/HEIC is unsupported on this platform".to_owned()),
        ImageError::raw_plugin_missing(),
        ImageError::raw_host_timeout(),
        ImageError::raw_host_crashed("segfault"),
        ImageError::TooLarge("file is 200000000 bytes, limit is 67108864".to_owned()),
        ImageError::TooLarge("dimensions exceed edge limit".to_owned()),
        ImageError::TooLarge("pixels exceed 50000000-pixel limit".to_owned()),
        ImageError::TooLarge("memory budget exceeded".to_owned()),
        ImageError::Decode("empty image data".to_owned()),
        ImageError::Decode("format mismatch: expected png".to_owned()),
        ImageError::Decode("corrupt bitstream".to_owned()),
        ImageError::Unsupported("unsupported PSD color mode".to_owned()),
        ImageError::Cancelled,
        ImageError::Archive(
            ArchiveErrorKind::PasswordRequired,
            "password needed".to_owned(),
        ),
        ImageError::Archive(ArchiveErrorKind::WrongPassword, "wrong password".to_owned()),
        ImageError::Archive(
            ArchiveErrorKind::EncryptedHeader,
            "encrypted header".to_owned(),
        ),
        ImageError::Archive(
            ArchiveErrorKind::NestingLimitExceeded,
            "too deep".to_owned(),
        ),
        ImageError::Archive(
            ArchiveErrorKind::BombOrQuotaExceeded,
            "quota exceeded".to_owned(),
        ),
        ImageError::Archive(ArchiveErrorKind::UnsafeEntryPath, "../escape".to_owned()),
        ImageError::Archive(
            ArchiveErrorKind::ExternalToolMissing,
            "missing 7z".to_owned(),
        ),
        ImageError::Archive(ArchiveErrorKind::ExternalToolTooOld, "too old".to_owned()),
        ImageError::Archive(ArchiveErrorKind::UnsupportedCompression, "bzip2".to_owned()),
        ImageError::Archive(
            ArchiveErrorKind::MultiVolumeUnsupported,
            "part 2".to_owned(),
        ),
        ImageError::Archive(ArchiveErrorKind::Corrupt, "bad crc".to_owned()),
    ];

    for err in &errors {
        let en_msg = format_image_error(err, &en);
        let zh_msg = format_image_error(err, &zh);
        assert!(!en_msg.trim().is_empty());
        assert!(!zh_msg.trim().is_empty());
        assert_ne!(en_msg, zh_msg);
        let zh_lower = zh_msg.to_ascii_lowercase();
        for forbidden in FORBIDDEN_ZH_ERROR_SNIPPETS {
            assert!(
                !zh_lower.contains(forbidden),
                "zh-CN formatted error `{zh_msg}` leaked `{forbidden}` for {err:?}"
            );
        }
    }
}

#[test]
fn bl047_grouping_preference_switches_badge_order_and_linked_delete_lists() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let dir = TempDir::new("raw_first");
    let jpg = dir.path().join("IMG_0100.JPG");
    let cr2 = dir.path().join("IMG_0100.CR2");
    let dng = dir.path().join("IMG_0100.DNG");
    let psd = dir.path().join("cover.PSD");
    let clip = dir.path().join("cover.clip");
    for path in [&jpg, &cr2, &dng, &psd, &clip] {
        if let Err(err) = fs::write(path, b"x") {
            panic!("write test fixture {}: {err}", path.display());
        }
    }

    let dirs = BTreeSet::from([dir.path().to_path_buf()]);
    let candidates = scan_paired_dirs(&dirs);

    // Badge preference on Raw+Jpeg pair
    let two_files = vec![jpg.clone(), cr2.clone()];
    let Some(badge_jpeg) =
        paired_badge_for_path_with_preference(&two_files, &jpg, GroupingPreference::JpegFirst, &en)
    else {
        panic!("missing JpegFirst badge");
    };
    let Some(badge_raw) =
        paired_badge_for_path_with_preference(&two_files, &jpg, GroupingPreference::RawFirst, &en)
    else {
        panic!("missing RawFirst badge");
    };
    assert_eq!(badge_jpeg.label, "JPG + CR2");
    assert_eq!(badge_raw.label, "CR2 + JPG");

    // PSD + CLIP remains PSD-first regardless of preference
    let Some(psd_badge_raw) =
        paired_badge_for_path_with_preference(&candidates, &psd, GroupingPreference::RawFirst, &zh)
    else {
        panic!("missing Psd+Clip badge");
    };
    assert_eq!(psd_badge_raw.label, "PSD + CLIP");

    // Linked operation file order reflects JpegFirst vs RawFirst
    assert_eq!(
        linked_operation_file_names_with_preference(
            &two_files,
            &jpg,
            GroupingPreference::JpegFirst
        ),
        vec!["IMG_0100.JPG".to_owned(), "IMG_0100.CR2".to_owned()]
    );
    assert_eq!(
        linked_operation_file_names_with_preference(&two_files, &jpg, GroupingPreference::RawFirst),
        vec!["IMG_0100.CR2".to_owned(), "IMG_0100.JPG".to_owned()]
    );

    // PairedIndex stores preference and drives badge_for_path & companions_with_fallback
    let idx_jpeg = PairedIndex::build_with_preference(
        &candidates,
        dirs.clone(),
        GroupingPreference::JpegFirst,
    );
    let idx_raw =
        PairedIndex::build_with_preference(&candidates, dirs, GroupingPreference::RawFirst);

    assert_eq!(idx_jpeg.preference(), GroupingPreference::JpegFirst);
    assert_eq!(idx_raw.preference(), GroupingPreference::RawFirst);

    let Some(idx_jpeg_badge) = idx_jpeg.badge_for_path(&jpg, &en) else {
        panic!("missing jpeg index badge");
    };
    assert_eq!(idx_jpeg_badge.label, "JPG + CR2 + DNG");
    let Some(idx_raw_badge) = idx_raw.badge_for_path(&jpg, &en) else {
        panic!("missing raw index badge");
    };
    assert_eq!(idx_raw_badge.label, "CR2 + JPG + DNG");
    assert_eq!(
        idx_jpeg.badge_for_path_with_preference(&jpg, GroupingPreference::RawFirst, &en),
        idx_raw.badge_for_path(&jpg, &en)
    );

    // Companions list when deleting CR2 under RawFirst vs JpegFirst in a 3-file group
    assert_eq!(
        linked_companions_for_path_with_preference(
            &candidates,
            &cr2,
            GroupingPreference::JpegFirst
        ),
        vec![jpg.clone(), dng.clone()]
    );
    assert_eq!(
        linked_companions_for_path_with_preference(&candidates, &cr2, GroupingPreference::RawFirst),
        vec![dng.clone(), jpg.clone()]
    );
    assert_eq!(
        companions_with_fallback_with_preference(
            &idx_raw,
            &cr2,
            true,
            GroupingPreference::RawFirst
        ),
        vec![dng, jpg]
    );
    assert_eq!(
        companions_with_fallback_with_preference(
            &PairedIndex::default(),
            &cr2,
            true,
            GroupingPreference::RawFirst
        )
        .len(),
        2
    );
}

#[test]
fn bl047_settings_ui_and_wiring_sources_are_connected() {
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        for key in [
            "settings-grouping-pref-label",
            "settings-grouping-pref-jpeg-first",
            "settings-grouping-pref-raw-first",
        ] {
            let text = tr.t(key);
            assert_ne!(text, key, "missing key {key} in {code}");
            assert!(!text.trim().is_empty());
        }
    }

    let view_input_src = include_str!("../src/dialogs/settings/view_input.rs");
    assert!(view_input_src.contains("rv-settings-grouping-jpeg-first"));
    assert!(view_input_src.contains("rv-settings-grouping-raw-first"));
    assert!(view_input_src.contains("Command::SetGroupingPreference"));

    let shell_src = include_str!("../src/shell.rs");
    assert!(shell_src.contains("SetGroupingPreference"));
    assert!(shell_src.contains("SetGroupPairedFiles"));
    assert!(shell_src.contains("invalidate_paired_index"));
    assert!(shell_src.contains("file_nav_selected"));

    let file_nav_src = include_str!("../src/dialogs/file_navigator.rs");
    assert!(file_nav_src.contains("snap.config.grouping_preference"));

    let shell_delete_src = include_str!("../src/shell_delete.rs");
    assert!(shell_delete_src.contains("snap.config.grouping_preference"));
}

#[test]
fn bl006_diagnostics_export_ui_toast_and_async_wiring_contracts() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");

    for tr in [&en, &zh] {
        let btn = tr.t("settings-export-diagnostics");
        assert_ne!(btn, "settings-export-diagnostics");
        assert!(!btn.trim().is_empty());

        let ok = format_diagnostics_export_toast(tr, "diag-2026.zip", false);
        assert!(ok.contains("diag-2026.zip"), "{ok}");

        let ok_dbg = format_diagnostics_export_toast(tr, "diag-2026.zip", true);
        assert!(ok_dbg.contains("diag-2026.zip"), "{ok_dbg}");
        assert_ne!(
            ok, ok_dbg,
            "debug_log=true must warn user to review paths before sharing"
        );

        let err = format_diagnostics_export_error_toast(tr, "disk full");
        assert!(err.contains("disk full"), "{err}");
    }

    let mut session = ViewerSession::empty();
    assert_eq!(
        session.dispatch(Command::ExportDiagnostics),
        vec![Effect::ExportDiagnostics]
    );

    let diag_src = include_str!("../src/dialogs/settings/diagnostics.rs");
    assert!(diag_src.contains("rv-settings-export-diagnostics"));
    assert!(diag_src.contains("Command::ExportDiagnostics"));

    let shell_src = include_str!("../src/shell.rs");
    assert!(shell_src.contains("Effect::ExportDiagnostics => self.spawn_export_diagnostics(cx)"));

    let effects_src = include_str!("../src/shell_effects.rs");
    assert!(effects_src.contains("export_diagnostics_bundle"));
    assert!(effects_src.contains("reveal_in_file_manager"));
    assert!(effects_src.contains("background_executor()"));
}

#[test]
fn bl064_collapsed_raw_first_snapshot_retains_badge_and_linked_delete_companions() {
    let en = Translator::new("en");
    let dir = TempDir::new("bl064_collapsed_ui");
    let pair_jpg = dir.path().join("pair.jpg");
    let pair_cr2 = dir.path().join("pair.cr2");
    for path in [&pair_jpg, &pair_cr2] {
        if let Err(err) = fs::write(path, b"fixture") {
            panic!("write test fixture {}: {err}", path.display());
        }
    }

    let cfg = AppConfig {
        group_paired_files: true,
        grouping_preference: GroupingPreference::RawFirst,
        ..AppConfig::default()
    };
    let (session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(vec![pair_cr2.clone(), pair_jpg.clone()], Some(1)),
        cfg,
    );
    let snap = session.snapshot();
    assert_eq!(snap.document.files, std::slice::from_ref(&pair_cr2));

    let dirs = BTreeSet::from([dir.path().to_path_buf()]);
    let candidates = scan_paired_dirs(&dirs);
    let index =
        PairedIndex::build_with_preference(&candidates, dirs, snap.config.grouping_preference);

    let Some(badge) = index.badge_for_path_with_preference(
        &snap.document.files[0],
        snap.config.grouping_preference,
        &en,
    ) else {
        panic!("expected CR2 + JPG badge on collapsed primary");
    };
    assert_eq!(badge.label, "CR2 + JPG");

    assert_eq!(
        companions_with_fallback_with_preference(
            &index,
            &snap.document.files[0],
            snap.config.group_paired_files,
            snap.config.grouping_preference,
        ),
        vec![pair_jpg]
    );
    assert_eq!(
        linked_operation_file_names_with_preference(
            &candidates,
            &snap.document.files[0],
            snap.config.grouping_preference,
        ),
        vec!["pair.cr2".to_owned(), "pair.jpg".to_owned()]
    );
}
