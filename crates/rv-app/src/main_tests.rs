// SPDX-License-Identifier: GPL-3.0-only
//! Unit tests for `main.rs`, moved out to keep the production file small.

use super::cli::{
    ProfileOverride, SlideshowRequest, apply_profile_override, format_image_error_for_log,
    parse_cli_args, resolve_debug_log_active,
};
use super::surface_provider::{
    BorrowedRgbaTileSource, DualSpreadParams, compute_dual_spread_layout,
};
use super::*;
use rv_core::{EscAction, ImageError, InputProfile, NavBoundaryPolicy, ReadingMode};
use rv_render::TilePixelSource;
use rv_render::tile_cache::split_dual_page_rects;

fn write_test_cbz(path: &Path) -> std::io::Result<()> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    let mut png = Vec::new();
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let crc32 = |bytes: &[u8]| -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    };
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        png.extend_from_slice(kind);
        png.extend_from_slice(data);
        let start = png.len() - 4 - data.len();
        let crc = crc32(&png[start..]);
        png.extend_from_slice(&crc.to_be_bytes());
    };
    chunk(b"IHDR", &ihdr);
    chunk(
        b"IDAT",
        &[
            0x78, 0x01, 0x01, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x23,
            0x45, 0x67,
        ],
    );
    chunk(b"IEND", &[]);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .last_modified_time(zip::DateTime::default());
        writer.start_file("001.png", options)?;
        writer.write_all(&png)?;
        writer.finish()?;
    }
    std::fs::write(path, cursor.into_inner())
}

#[test]
fn open_document_list_opens_real_cbz_as_archive_session_and_rejects_plain_gz() {
    let dir = std::env::temp_dir().join(format!("rv-wave3a-main-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let cbz = dir.join("sample.cbz");
    write_test_cbz(&cbz).expect("write sample cbz");

    let archive_before = std::fs::read(&cbz).expect("read archive bytes");
    let list = open_document_list(&cbz).expect("open cbz document list");
    let archive_after = std::fs::read(&cbz).expect("read archive bytes after");
    assert_eq!(
        archive_before, archive_after,
        "opening .cbz must be read-only"
    );

    assert!(list.is_archive_session());
    assert_eq!(list.current_path(), None);
    assert_eq!(list.len(), 1);
    assert!(
        list.current_doc()
            .is_some_and(|doc| doc.is_archive_member())
    );

    let plain_gz = dir.join("plain.gz");
    std::fs::write(&plain_gz, b"not an archive").expect("write plain gz");
    let err = open_document_list(&plain_gz).expect_err("plain .gz stays unsupported");
    assert!(matches!(err, ImageError::Unsupported(_)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parse_cli_args_handles_version_profiles_unknown_flags_and_positional_path() {
    let parse = |args: &[&str]| parse_cli_args(args.iter().map(|s| (*s).to_owned()));
    assert!(parse(&["--version"]).show_version);
    assert!(parse(&["-V"]).show_version);

    let classic_first = parse(&["--profile=classic", "a.png"]);
    assert_eq!(
        classic_first.profile_override,
        Some(ProfileOverride::Classic)
    );
    assert_eq!(classic_first.target_path, Some(PathBuf::from("a.png")));
    assert_eq!(classic_first.unknown_flag, None);

    let classic_last = parse(&["dir/", "--profile=classic"]);
    assert_eq!(
        classic_last.profile_override,
        Some(ProfileOverride::Classic)
    );
    assert_eq!(classic_last.target_path, Some(PathBuf::from("dir/")));

    let default_opt = parse(&["--profile=default", "b.jpg"]);
    assert_eq!(default_opt.profile_override, Some(ProfileOverride::Default));
    assert_eq!(default_opt.target_path, Some(PathBuf::from("b.jpg")));

    assert_eq!(
        parse(&["--bogus-flag", "b.jpg"]).unknown_flag.as_deref(),
        Some("--bogus-flag")
    );

    let after_double_dash = parse(&["--", "--literal.png"]);
    assert_eq!(after_double_dash.unknown_flag, None);
    assert_eq!(
        after_double_dash.target_path,
        Some(PathBuf::from("--literal.png"))
    );

    let empty = parse(&[]);
    assert!(!empty.show_version && !empty.debug_log);
    assert!(
        empty.profile_override.is_none()
            && empty.target_path.is_none()
            && empty.unknown_flag.is_none()
    );

    let dbg = parse(&["--debug-log", "photo.jpg"]);
    assert!(dbg.debug_log && dbg.unknown_flag.is_none());
    assert_eq!(dbg.target_path, Some(PathBuf::from("photo.jpg")));

    let post = parse(&["--post-update"]);
    assert!(post.post_update);
    assert!(post.target_path.is_none());
    assert!(post.unknown_flag.is_none());
    let post_with_path = parse(&["--post-update", "after.png"]);
    assert!(post_with_path.post_update);
    assert_eq!(post_with_path.target_path, Some(PathBuf::from("after.png")));
    assert!(!parse(&["photo.jpg"]).post_update);
}

#[test]
fn parse_cli_args_handles_slideshow_flag_intervals_and_invalid_values() {
    let parse = |args: &[&str]| parse_cli_args(args.iter().map(|s| (*s).to_owned()));

    let bare = parse(&["--slideshow", "album"]);
    assert_eq!(bare.slideshow, Some(SlideshowRequest::Persisted));
    assert_eq!(bare.target_path, Some(PathBuf::from("album")));
    assert_eq!(bare.unknown_flag, None);

    let explicit = parse(&["--profile=classic", "--debug-log", "--slideshow=7", "a.png"]);
    assert_eq!(explicit.slideshow, Some(SlideshowRequest::Interval(7)));
    assert_eq!(explicit.profile_override, Some(ProfileOverride::Classic));
    assert!(explicit.debug_log);
    assert_eq!(explicit.target_path, Some(PathBuf::from("a.png")));

    assert_eq!(
        parse(&["--slideshow=0"]).slideshow,
        Some(SlideshowRequest::Interval(1))
    );
    assert_eq!(
        parse(&["--slideshow=10"]).slideshow,
        Some(SlideshowRequest::Interval(9))
    );
    let invalid = parse(&["--slideshow=fast", "a.png"]);
    assert_eq!(invalid.slideshow, None);
    assert_eq!(invalid.unknown_flag.as_deref(), Some("--slideshow=fast"));

    let positional = parse(&["--", "--slideshow"]);
    assert_eq!(positional.slideshow, None);
    assert_eq!(positional.target_path, Some(PathBuf::from("--slideshow")));
}

#[test]
fn debug_log_and_error_redaction_respect_effective_debug_flag() {
    assert!(!resolve_debug_log_active(false, false, None));
    assert!(resolve_debug_log_active(true, false, None));
    assert!(resolve_debug_log_active(false, true, None));
    assert!(resolve_debug_log_active(false, false, Some("debug")));
    assert!(resolve_debug_log_active(false, false, Some("TRACE")));

    let err = ImageError::Unsupported(
        "unsupported file extension: C:/SECRET_PRIVATE_ALBUM/secret_broken.png".to_owned(),
    );
    let redacted = format_image_error_for_log(&err, false);
    assert!(!redacted.contains("SECRET_PRIVATE_ALBUM"));
    assert!(!redacted.contains("secret_broken"));

    let unredacted = format_image_error_for_log(&err, true);
    assert!(unredacted.contains("SECRET_PRIVATE_ALBUM"));
}

#[test]
fn apply_profile_override_enforces_classic_default_or_preserves_config() {
    let base = AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::Wrap,
        ..AppConfig::default()
    };

    let preserved = apply_profile_override(base.clone(), None);
    assert_eq!(preserved, base);

    let classic = apply_profile_override(AppConfig::default(), Some(ProfileOverride::Classic));
    assert_eq!(classic.input_profile, InputProfile::ClassicZoom);
    assert_eq!(classic.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(classic.nav_boundary, NavBoundaryPolicy::Wrap);

    let default_cfg = apply_profile_override(classic, Some(ProfileOverride::Default));
    assert_eq!(default_cfg.input_profile, InputProfile::BandiViewDefault);
    assert_eq!(default_cfg.esc_action, EscAction::ExitApp);
    assert_eq!(default_cfg.nav_boundary, NavBoundaryPolicy::StopWithHint);
}

#[test]
fn borrowed_rgba_tile_source_reads_tiles_without_owning_buffer() {
    use rv_render::tile_cache::{TileKey, TileRect};
    let rgba8 = [
        10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
    ];
    let src = BorrowedRgbaTileSource {
        width: 2,
        height: 2,
        rgba8: &rgba8,
        color: rv_core::ColorInfo::srgb(),
    };
    let key = TileKey {
        image_id: 1,
        level: 0,
        col: 0,
        row: 0,
    };
    let rect = TileRect {
        key,
        x: 1,
        y: 1,
        width: 1,
        height: 1,
    };
    let mut dst = Vec::new();
    src.read_tile_rgba8(rect, &mut dst);
    assert_eq!(dst, vec![100, 110, 120, 255]);
}

#[test]
fn dual_spread_layout_fits_at_full_scale_and_propagates_zoom_and_pan() {
    let mode = ReadingMode::DualLtr {
        cover_separate: false,
    };
    let rects = split_dual_page_rects(1208, 800, 8, mode);
    let run = |req_zoom, req_pan_x, req_pan_y| {
        compute_dual_spread_layout(DualSpreadParams {
            phys_width: 1208,
            phys_height: 800,
            primary_dims: (1000, 1000),
            secondary_dims: Some((1000, 1000)),
            primary_rect: rects.primary,
            secondary_rect: rects.secondary,
            req_zoom,
            req_pan_x,
            req_pan_y,
        })
    };
    let spread_fit = 1208.0_f32 / 2000.0_f32;
    let at_fit = run(spread_fit, 0.0, (800.0_f32 - 1000.0_f32 * spread_fit) * 0.5);
    assert!((at_fit.zoom_multiplier - 1.0).abs() < 1e-4);
    assert!((at_fit.primary.zoom - 0.6).abs() < 1e-3);
    assert!((at_fit.secondary.expect("sec fit").zoom - 0.6).abs() < 1e-3);
    assert!(at_fit.primary.offset_x.abs() < 1e-3);
    assert!((at_fit.primary.offset_y - 100.0).abs() < 1e-3);

    let zoomed_zoom = spread_fit * 2.0;
    let zoomed_cx = (1208.0_f32 - 2000.0_f32 * zoomed_zoom) * 0.5;
    let zoomed_cy = (800.0_f32 - 1000.0_f32 * zoomed_zoom) * 0.5;
    let panned = run(zoomed_zoom, zoomed_cx + 40.0, zoomed_cy - 25.0);
    assert!((panned.zoom_multiplier - 2.0).abs() < 1e-4);
    assert!((panned.primary.zoom - 1.2).abs() < 1e-3);
    assert!((panned.secondary.expect("sec panned").zoom - 1.2).abs() < 1e-3);
    assert!((panned.primary.offset_x - (-300.0 + 40.0)).abs() < 1e-2);
    assert!((panned.primary.offset_y - (-200.0 - 25.0)).abs() < 1e-2);
}

#[test]
fn prefetch_pool_preserves_rgba16f_hdr_decoded_image() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rv-image/tests/fixtures/good/hdr/rgb6_3x2.hdr");
    assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
    let lazy = LazyAppPrefetcher::new(8 * 1024 * 1024);
    lazy.request_neighbors(77, vec![fixture.clone()]);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if lazy.pool.get().is_some_and(|pool| pool.cached_count() == 1) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "HDR prefetch did not finish before timeout"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let image = lazy
        .take_if_ready(&fixture)
        .expect("prefetched HDR DecodedImage must be ready");
    assert!(
        image.as_rgba16f().is_some(),
        "PrefetchPool must preserve PixelBuffer::Rgba16F without RGBA8 downsampling"
    );
    assert_eq!(image.byte_len(), 3 * 2 * 8);
    assert!(image.color.is_hdr);
}

#[test]
fn build_session_for_archive_path_leaves_empty_session_for_shell_guided_open() {
    let dir = std::env::temp_dir().join(format!("rv-wave4c-main-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let cbz = dir.join("encrypted.cbz");
    std::fs::write(&cbz, b"PK\x03\x04-not-a-real-zip").expect("write placeholder cbz");

    let cfg = AppConfig::default();
    let (session, effects) = build_session_for_path(Some(&cbz), &cfg, false, None);
    assert!(
        effects.is_empty(),
        "archive startup must not emit eager shell effects"
    );
    let snap = session.snapshot();
    assert!(
        snap.startup_error.is_none(),
        "archive startup must not show the generic startup error"
    );
    assert!(matches!(snap.state, rv_core::LoadState::Empty));
    assert!(!snap.document.has_list || snap.document.documents.is_empty());
    assert_eq!(session.config(), &cfg);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn main_wires_startup_archive_through_shell_guided_runtime() {
    let source = include_str!("main.rs");
    for needle in [
        "fn startup_archive_target(",
        "shell.open_startup_archive(archive_path, archive_format, window, cx);",
        "window.defer(cx, move |window, cx| {",
        "let view = cx.new(|cx| ViewerShell::new(cfg, sess, eff, window, cx));",
    ] {
        assert!(
            source.contains(needle),
            "main.rs must wire startup archives through the shell: missing {needle:?}"
        );
    }
    let open_pos = source
        .find("open_startup_archive(")
        .expect("open_startup_archive call missing");
    let view_pos = source[..open_pos]
        .rfind("ViewerShell::new")
        .expect("ViewerShell::new must precede archive open");
    assert!(view_pos < open_pos);
    let slideshow_pos = source
        .find("handle_ui_action(UiAction::Dispatch(command), window, cx)")
        .expect("slideshow dispatch must stay wired");
    assert!(
        open_pos < slideshow_pos,
        "archive open defer must precede slideshow defer wiring"
    );
    assert!(source.contains("startup_slideshow_command(slideshow, &session)"));
    assert!(source.contains("cli.slideshow,"));

    // Helper semantics: archive extensions resolve to a typed target with the exact path.
    let target = startup_archive_target(Some(Path::new("relative/sample.cbr")));
    assert_eq!(
        target,
        Some((PathBuf::from("relative/sample.cbr"), ArchiveFormat::Rar))
    );
    assert_eq!(
        startup_archive_target(Some(Path::new("album/enc_7z_header.cb7"))),
        Some((
            PathBuf::from("album/enc_7z_header.cb7"),
            ArchiveFormat::SevenZ
        ))
    );
    assert_eq!(
        startup_archive_target(Some(Path::new("album/corrupt.cbz"))),
        Some((PathBuf::from("album/corrupt.cbz"), ArchiveFormat::Zip))
    );
    assert_eq!(startup_archive_target(Some(Path::new("photo.png"))), None);
    assert_eq!(startup_archive_target(None), None);
    let dir = std::env::temp_dir();
    assert_eq!(startup_archive_target(Some(dir.as_path())), None);
}
