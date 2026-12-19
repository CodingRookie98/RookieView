// SPDX-License-Identifier: GPL-3.0-only
//! Public contract tests for `rv-core` v0.1.0 domain models, defaults, and object-safe ports.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rv_core::{
    AnimatedImageStream, AnimationFrame, AnimationOpener, AppConfig, AppPaths, BookmarkEntry,
    Command, DEFAULT_UPDATE_MANIFEST_URL, DecodedImage, DocumentList, Effect, EscAction, FitPolicy,
    FormatKind, ImageDecoder, ImageError, ImageMetadata, InputProfile, LanguagePreference,
    MetadataExtractor, NavBoundaryPolicy, OsdHint, ReadingMode, ResampleFilterKind, SortOrder,
    ThemePreference, UpdateAsset, UpdateChannel, UpdateInfo, UpdateManifest, UpdateMode,
    UpdateState, ViewerSession,
};

#[test]
fn format_kind_from_path_supports_all_sixteen_extensions_case_insensitively() {
    let cases = [
        ("photo.png", Some(FormatKind::Png)),
        ("PHOTO.PNG", Some(FormatKind::Png)),
        ("photo.jpg", Some(FormatKind::Jpeg)),
        ("photo.jpeg", Some(FormatKind::Jpeg)),
        ("photo.jfif", Some(FormatKind::Jpeg)),
        ("PHOTO.JFIF", Some(FormatKind::Jpeg)),
        ("bitmap.bmp", Some(FormatKind::Bmp)),
        ("Bitmap.BmP", Some(FormatKind::Bmp)),
        ("anim.webp", Some(FormatKind::Webp)),
        ("anim.WEBP", Some(FormatKind::Webp)),
        ("anim.gif", Some(FormatKind::Gif)),
        ("scan.tif", Some(FormatKind::Tiff)),
        ("scan.tiff", Some(FormatKind::Tiff)),
        ("SCAN.TIFF", Some(FormatKind::Tiff)),
        ("app.ico", Some(FormatKind::Ico)),
        ("APP.ICO", Some(FormatKind::Ico)),
        ("texture.tga", Some(FormatKind::Tga)),
        ("TEXTURE.TGA", Some(FormatKind::Tga)),
        ("lossless.qoi", Some(FormatKind::Qoi)),
        ("LOSSLESS.QOI", Some(FormatKind::Qoi)),
        ("mono.pbm", Some(FormatKind::Pnm)),
        ("gray.pgm", Some(FormatKind::Pnm)),
        ("color.ppm", Some(FormatKind::Pnm)),
        ("any.pnm", Some(FormatKind::Pnm)),
        ("ANY.PNM", Some(FormatKind::Pnm)),
        ("notes.txt", None),
        ("vector.svg", None),
        ("no_extension", None),
    ];

    for (raw_path, expected) in cases {
        let actual = FormatKind::from_path(Path::new(raw_path));
        assert_eq!(actual, expected, "unexpected FormatKind for {raw_path}");
    }
}

#[test]
fn app_config_default_matches_d08_locked_defaults() {
    let cfg = AppConfig::default();

    assert_eq!(cfg.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(cfg.esc_action, EscAction::ExitApp);
    assert_eq!(cfg.nav_boundary, NavBoundaryPolicy::StopWithHint);
    assert_eq!(cfg.resample_filter, ResampleFilterKind::Lanczos3);
    assert_eq!(cfg.gpu_tile_budget_mib, 256);
    assert_eq!(cfg.prefetch_budget_mib, 192);
    assert_eq!(cfg.update_mode, UpdateMode::CheckOnly);
    assert_eq!(cfg.update_manifest_url, DEFAULT_UPDATE_MANIFEST_URL);
    assert!(
        cfg.update_manifest_url.starts_with("https://"),
        "default update manifest URL must use HTTPS"
    );
    assert!(cfg.photo_folders.is_empty());
    assert_eq!(cfg.language, LanguagePreference::Auto);
    assert_eq!(cfg.theme, ThemePreference::System);
    assert_eq!(cfg.update_channel, UpdateChannel::Stable);
    assert_eq!(cfg.skipped_version, None);
    assert_eq!(cfg.last_update_check_unix_secs, 0);
    assert!(!cfg.debug_log);
    assert_eq!(cfg.last_seen_version, None);
    assert_eq!(cfg.update_fail_count, 0);
    assert_eq!(cfg.update_backoff_until_unix_secs, 0);
    assert!(DEFAULT_UPDATE_MANIFEST_URL.ends_with("/update-manifest/channels.json"));
}

#[test]
fn reading_and_update_defaults_and_variants_are_locked() {
    assert_eq!(ReadingMode::default(), ReadingMode::Single);
    assert_eq!(FitPolicy::default(), FitPolicy::FitWindow);
    assert_eq!(SortOrder::default(), SortOrder::NameAsc);
    assert_eq!(UpdateState::default(), UpdateState::Idle);
    assert_eq!(UpdateChannel::default(), UpdateChannel::Stable);
    assert_eq!(LanguagePreference::default(), LanguagePreference::Auto);
    assert_eq!(ThemePreference::default(), ThemePreference::System);

    let dual_ltr = ReadingMode::DualLtr {
        cover_separate: true,
    };
    let dual_rtl = ReadingMode::DualRtl {
        cover_separate: false,
    };
    assert_ne!(dual_ltr, dual_rtl);

    let _fits = [
        FitPolicy::FitWindow,
        FitPolicy::FitWidth,
        FitPolicy::FitHeight,
        FitPolicy::ActualSize,
        FitPolicy::Free,
    ];
    let _sorts = [
        SortOrder::NameAsc,
        SortOrder::NameDesc,
        SortOrder::ModifiedAsc,
        SortOrder::ModifiedDesc,
        SortOrder::SizeAsc,
        SortOrder::SizeDesc,
        SortOrder::TypeAsc,
        SortOrder::TypeDesc,
        SortOrder::TakenAsc,
        SortOrder::TakenDesc,
        SortOrder::CreatedAsc,
        SortOrder::CreatedDesc,
    ];
    let _hints = [
        OsdHint::BoundaryFirst,
        OsdHint::BoundaryLast,
        OsdHint::ZoomPercent(125),
        OsdHint::ReadingModeChanged(dual_ltr),
        OsdHint::SlideshowStarted(3),
        OsdHint::SlideshowStopped,
        OsdHint::CopiedToFolder(PathBuf::from("favorites")),
    ];

    let bookmark = BookmarkEntry {
        path: PathBuf::from("a.png"),
        label: Some("cover".to_owned()),
        added_unix_secs: 1_700_000_000,
    };
    assert_eq!(bookmark.label.as_deref(), Some("cover"));
}

#[test]
fn metadata_and_update_dtos_preserve_contract_fields() {
    let meta = ImageMetadata {
        file_name: "sample.jpg".to_owned(),
        file_size_bytes: 1024,
        modified_unix_secs: Some(1_700_000_000),
        width: Some(6000),
        height: Some(4000),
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
    };
    assert_eq!(meta.width, Some(6000));
    assert_eq!(ImageMetadata::default(), ImageMetadata::default());

    let frame = AnimationFrame {
        index: 0,
        width: 1,
        height: 1,
        rgba8: Arc::from([255_u8, 0, 0, 255]),
        delay_ms: 16,
    };
    assert_eq!(frame.rgba8.len(), 4);

    let mut assets = BTreeMap::new();
    assets.insert(
        "windows-x64-installer".to_owned(),
        UpdateAsset {
            url: "https://example.com/setup.exe".to_owned(),
            sha256: "0".repeat(64),
            size: 1234,
        },
    );
    let manifest = UpdateManifest {
        schema_version: 1,
        version: "0.1.0".to_owned(),
        published_at: "2026-12-31T00:00:00Z".to_owned(),
        release_notes_url: "https://example.com/notes".to_owned(),
        min_supported_version: Some("0.0.1".to_owned()),
        assets: assets.clone(),
    };
    assert_eq!(manifest.schema_version, 1);
    assert_eq!(manifest.min_supported_version.as_deref(), Some("0.0.1"));
    let info = UpdateInfo {
        version: manifest.version,
        channel: UpdateChannel::Preview,
        release_notes_url: manifest.release_notes_url,
        assets,
        notes: None,
    };
    assert_eq!(info.channel, UpdateChannel::Preview);
    let state = UpdateState::Available(info);
    assert!(matches!(state, UpdateState::Available(_)));

    let paths = AppPaths {
        config_dir: PathBuf::from("cfg"),
        cache_dir: PathBuf::from("cache"),
        data_dir: PathBuf::from("data"),
        logs_dir: PathBuf::from("logs"),
        is_portable: true,
    };
    assert!(paths.is_portable);
    assert_eq!(paths.logs_dir, Path::new("logs"));
}

struct DummyPorts;

impl ImageDecoder for DummyPorts {
    fn decode_path(&self, _path: &Path) -> Result<DecodedImage, ImageError> {
        Err(ImageError::Unsupported("dummy".to_owned()))
    }

    fn decode_bytes(
        &self,
        _bytes: &[u8],
        _declared: Option<FormatKind>,
    ) -> Result<DecodedImage, ImageError> {
        Err(ImageError::Unsupported("dummy".to_owned()))
    }
}

impl MetadataExtractor for DummyPorts {
    fn extract(&self, path: &Path) -> Result<ImageMetadata, ImageError> {
        Ok(ImageMetadata {
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..ImageMetadata::default()
        })
    }
}

struct DummyStream {
    yielded: bool,
}

impl AnimatedImageStream for DummyStream {
    fn frame_count_hint(&self) -> Option<usize> {
        Some(1)
    }

    fn loop_count(&self) -> Option<u32> {
        None
    }

    fn next_frame(&mut self) -> Result<Option<AnimationFrame>, ImageError> {
        if self.yielded {
            Ok(None)
        } else {
            self.yielded = true;
            Ok(Some(AnimationFrame {
                index: 0,
                width: 1,
                height: 1,
                rgba8: Arc::from([0_u8, 0, 0, 255]),
                delay_ms: 16,
            }))
        }
    }

    fn reset(&mut self) -> Result<(), ImageError> {
        self.yielded = false;
        Ok(())
    }
}

impl AnimationOpener for DummyPorts {
    fn open_animation(
        &self,
        _path: &Path,
    ) -> Result<Option<Box<dyn AnimatedImageStream>>, ImageError> {
        Ok(Some(Box::new(DummyStream { yielded: false })))
    }
}

#[test]
fn port_traits_are_object_safe_and_usable_as_trait_objects() {
    let decoder: Box<dyn ImageDecoder> = Box::new(DummyPorts);
    assert!(decoder.decode_bytes(&[], None).is_err());

    let extractor: Box<dyn MetadataExtractor> = Box::new(DummyPorts);
    let meta = extractor.extract(Path::new("frame.webp")).unwrap();
    assert_eq!(meta.file_name, "frame.webp");

    let opener: Box<dyn AnimationOpener> = Box::new(DummyPorts);
    let mut stream: Box<dyn AnimatedImageStream> = opener
        .open_animation(Path::new("anim.gif"))
        .unwrap()
        .unwrap();
    assert_eq!(stream.frame_count_hint(), Some(1));
    assert_eq!(stream.loop_count(), None);
    assert_eq!(stream.next_frame().unwrap().unwrap().index, 0);
    assert!(stream.next_frame().unwrap().is_none());
    stream.reset().unwrap();
    assert_eq!(stream.next_frame().unwrap().unwrap().index, 0);
}

#[test]
fn session_dispatches_v010_infra_commands_to_effects_and_snapshot() {
    let mut session = ViewerSession::with_config(AppConfig::default());
    let snap0 = session.snapshot();
    assert_eq!(snap0.language, &LanguagePreference::Auto);
    assert_eq!(snap0.theme, ThemePreference::System);
    assert_eq!(snap0.update_channel, UpdateChannel::Stable);
    assert_eq!(snap0.skipped_version, None);
    assert!(!snap0.debug_log);

    assert_eq!(
        session.dispatch(Command::SetLanguage(LanguagePreference::Explicit(
            "zh-CN".to_owned()
        ))),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.snapshot().language,
        &LanguagePreference::Explicit("zh-CN".to_owned())
    );

    assert_eq!(
        session.dispatch(Command::SetTheme(ThemePreference::Light)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.snapshot().theme, ThemePreference::Light);

    assert_eq!(
        session.dispatch(Command::SetUpdateChannel(UpdateChannel::Preview)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.snapshot().update_channel, UpdateChannel::Preview);

    let list = DocumentList::from_paths(vec![PathBuf::from("a.png")], Some(0));
    session.with_open_list(list);
    session.on_update_state(UpdateState::Available(UpdateInfo {
        version: "0.2.0-preview.1".to_owned(),
        channel: UpdateChannel::Preview,
        release_notes_url: "https://example.invalid".to_owned(),
        assets: BTreeMap::new(),
        notes: None,
    }));
    assert!(!session.snapshot().update_notice_dismissed);

    assert_eq!(
        session.dispatch(Command::SkipUpdateVersion("0.2.0-preview.1".to_owned())),
        vec![Effect::PersistConfig]
    );
    let snap_after_skip = session.snapshot();
    assert_eq!(snap_after_skip.skipped_version, Some("0.2.0-preview.1"));
    assert!(snap_after_skip.update_notice_dismissed);

    assert_eq!(
        session.dispatch(Command::OpenLogsDir),
        vec![Effect::OpenLogsDir]
    );
}
