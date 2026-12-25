// SPDX-License-Identifier: GPL-3.0-only
//! Public integration tests for `rv_ui::shell`, `InputRouter`, and `GpuiFramePresenter`.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_core::{
    AppConfig, Command, DecodedImage, DocumentList, Effect, EscAction, FormatKind, ImageDecoder,
    ImageError, ImageTransform, InputProfile, LoadId, LoadState, ReadingMode, ResampleFilterKind,
    ThemePreference, ViewerSession,
};
use rv_ui::dialogs::format_about_author_localized;
use rv_ui::i18n::Translator;
use rv_ui::input::{InputAction, InputRouter};
use rv_ui::presenter::{
    GpuiFramePresenter, SurfaceFrame, SurfaceRenderRequest, ViewportSurfaceProvider,
};
use rv_ui::shell::{HostPlatform, NoopHostPlatform, NoopTelemetry, ShellConfig};
use rv_ui::theme::{
    APP_AUTHOR, APP_REPO_URL, ResolvedTheme, ThemePalette, is_dark_appearance, resolve_theme,
    rgb_u32_to_rgba_f32,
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
            "rookieview-rv-ui-int-{label}-{}-{id}-{nanos}",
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

struct RecordingProvider {
    evicted: Vec<LoadId>,
}

impl ViewportSurfaceProvider for RecordingProvider {
    fn render_surface(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
    ) -> Result<SurfaceFrame, ImageError> {
        let len = (req.phys_width as usize) * (req.phys_height as usize) * 4;
        Ok(SurfaceFrame {
            width: req.phys_width,
            height: req.phys_height,
            bgra8: vec![0; len],
        })
    }

    fn evict_image(&mut self, id: LoadId) {
        self.evicted.push(id);
    }
}

#[test]
fn input_router_from_shell_config_routes_bandiview_and_classic_profiles() {
    let default_cfg = AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitApp,
        ..AppConfig::default()
    };
    let default_router = InputRouter::from_config(&default_cfg);
    assert_eq!(
        default_router.map_key("escape", false, false, false, false),
        Some(InputAction::Single(Command::CloseApp))
    );
    assert_eq!(
        default_router.map_wheel(1.0, true, false, 10.0, 20.0),
        Some(Command::ViewZoomAt {
            notches: 1.0,
            cursor_x: 10.0,
            cursor_y: 20.0,
        })
    );
    assert_eq!(
        default_router.map_wheel(1.0, false, true, 10.0, 20.0),
        Some(Command::ViewZoomFine {
            delta_pct: 1,
            cursor_x: 10.0,
            cursor_y: 20.0,
        })
    );
    assert_eq!(
        default_router.map_wheel(-1.0, false, false, 10.0, 20.0),
        Some(Command::NavNext)
    );

    let classic_cfg = AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenOnly,
        ..AppConfig::default()
    };
    let classic_router = InputRouter::from_config(&classic_cfg);
    assert_eq!(
        classic_router.map_key("escape", false, false, false, false),
        None
    );
    assert_eq!(
        classic_router.map_key("escape", false, false, false, true),
        Some(InputAction::Single(Command::ExitFullscreen))
    );
    assert_eq!(
        classic_router.map_wheel(1.0, false, false, 10.0, 20.0),
        Some(Command::ViewZoomAt {
            notches: 1.0,
            cursor_x: 10.0,
            cursor_y: 20.0,
        })
    );
}

#[test]
fn shell_config_minimal_initializes_defaults_cleanly() {
    let cfg = ShellConfig::minimal(
        Arc::new(StubDecoder),
        |_t, w, h, b| Ok((w, h, b.to_vec())),
        Rc::new(NoopTelemetry),
        "0.1.0",
    );
    assert_eq!(cfg.version, "0.1.0");
    assert_eq!(cfg.app_config, AppConfig::default());
    assert!(cfg.bookmarks.is_empty());
    assert!(cfg.surface_poller.is_none());
    assert!(cfg.update_service.is_none());
    assert!(cfg.whats_new.release_notes.is_none());
    assert!(!cfg.debug_log);
    assert!(cfg.on_first_frame.is_none());
    let host: Arc<dyn HostPlatform> = Arc::new(NoopHostPlatform);
    assert!(host.find_sibling_folder(Path::new("a.png"), true).is_none());
    assert!(
        host.delete_file(Path::new("a.png"), rv_core::DeleteMode::Permanent)
            .is_err()
    );
}

#[test]
fn language_channel_skip_and_open_logs_commands_emit_expected_effects() {
    use rv_core::{LanguagePreference, UpdateChannel};
    use rv_ui::i18n::Translator;

    let mut session = ViewerSession::empty();

    let lang_effects = session.dispatch(Command::SetLanguage(LanguagePreference::Explicit(
        "zh-CN".to_owned(),
    )));
    assert_eq!(lang_effects, vec![Effect::PersistConfig]);
    let tr = Translator::from_preference(&session.snapshot().config.language);
    assert_eq!(tr.locale(), "zh-CN");

    let ch_effects = session.dispatch(Command::SetUpdateChannel(UpdateChannel::Preview));
    assert_eq!(ch_effects, vec![Effect::PersistConfig]);
    assert_eq!(
        session.snapshot().config.update_channel,
        UpdateChannel::Preview
    );

    let skip_effects = session.dispatch(Command::SkipUpdateVersion("0.3.0-preview.1".to_owned()));
    assert_eq!(skip_effects, vec![Effect::PersistConfig]);
    assert_eq!(
        session.snapshot().config.skipped_version.as_deref(),
        Some("0.3.0-preview.1")
    );

    let logs_effects = session.dispatch(Command::OpenLogsDir);
    assert_eq!(logs_effects, vec![Effect::OpenLogsDir]);
}

#[test]
fn dual_page_session_and_presenter_keep_primary_and_secondary_distinct() {
    let dir = TempDir::new("dual-session");
    let p1 = dir.path().join("page1.png");
    let p2 = dir.path().join("page2.png");
    if let Err(err) = fs::write(&p1, b"1") {
        panic!("write p1: {err}");
    }
    if let Err(err) = fs::write(&p2, b"2") {
        panic!("write p2: {err}");
    }

    let list = DocumentList::from_paths(vec![p1, p2], Some(0));
    let (mut session, _) = ViewerSession::from_document_list(list);
    let effects = session.dispatch(Command::SetReadingMode(ReadingMode::DualLtr {
        cover_separate: false,
    }));
    let ids: Vec<LoadId> = effects
        .into_iter()
        .filter_map(|e| match e {
            Effect::Decode { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 2);

    let img = Arc::new(DecodedImage {
        width: 4,
        height: 4,
        rgba8: vec![255; 64],
        format: FormatKind::Png,
    });
    assert!(session.on_decoded(ids[0], Ok(Arc::clone(&img))));
    assert!(session.on_secondary_decoded(ids[1], Ok(Arc::clone(&img))));

    let snap = session.snapshot();
    assert!(matches!(snap.state, LoadState::Ready { id, .. } if *id == ids[0]));
    assert!(matches!(snap.secondary_state, LoadState::Ready { id, .. } if *id == ids[1]));

    let mut presenter = GpuiFramePresenter::new(Some(Box::new(RecordingProvider {
        evicted: Vec::new(),
    })));
    let req = SurfaceRenderRequest {
        primary_id: ids[0],
        primary: &img,
        secondary: Some((ids[1], &img)),
        transform: ImageTransform::new(),
        reading_mode: ReadingMode::DualLtr {
            cover_separate: false,
        },
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        phys_width: 16,
        phys_height: 8,
        filter: ResampleFilterKind::Lanczos3,
        is_interacting: false,
        checkerboard: false,
        canvas_bg: 0x202020,
    };
    let mut dropped = Vec::new();
    let Ok(frame) = presenter.present_surface_with(&req, |old| dropped.push(old)) else {
        panic!("render dual surface should succeed");
    };
    assert_eq!(
        frame.size(0),
        gpui::size(gpui::DevicePixels(16), gpui::DevicePixels(8))
    );
    assert!(dropped.is_empty());
}

#[test]
fn wave5d_theme_preference_palette_and_about_metadata_contract() {
    let mut session = ViewerSession::empty();
    assert_eq!(session.snapshot().config.theme, ThemePreference::System);

    let dark_effects = session.dispatch(Command::SetTheme(ThemePreference::Dark));
    assert_eq!(dark_effects, vec![Effect::PersistConfig]);
    assert_eq!(session.snapshot().config.theme, ThemePreference::Dark);

    let light_effects = session.dispatch(Command::SetTheme(ThemePreference::Light));
    assert_eq!(light_effects, vec![Effect::PersistConfig]);
    assert_eq!(session.snapshot().config.theme, ThemePreference::Light);

    let sys_effects = session.dispatch(Command::SetTheme(ThemePreference::System));
    assert_eq!(sys_effects, vec![Effect::PersistConfig]);
    assert_eq!(session.snapshot().config.theme, ThemePreference::System);

    assert_eq!(
        resolve_theme(ThemePreference::System, true),
        ResolvedTheme::Dark
    );
    assert_eq!(
        resolve_theme(ThemePreference::System, false),
        ResolvedTheme::Light
    );
    assert_eq!(
        resolve_theme(ThemePreference::Dark, false),
        ResolvedTheme::Dark
    );
    assert_eq!(
        resolve_theme(ThemePreference::Light, true),
        ResolvedTheme::Light
    );

    assert!(is_dark_appearance(gpui::WindowAppearance::Dark));
    assert!(is_dark_appearance(gpui::WindowAppearance::VibrantDark));
    assert!(!is_dark_appearance(gpui::WindowAppearance::Light));
    assert!(!is_dark_appearance(gpui::WindowAppearance::VibrantLight));

    let dark_palette = ThemePalette::from_preference(ThemePreference::System, true);
    let light_palette = ThemePalette::from_preference(ThemePreference::System, false);
    assert_eq!(dark_palette.resolved, ResolvedTheme::Dark);
    assert_eq!(light_palette.resolved, ResolvedTheme::Light);
    assert_eq!(dark_palette.canvas_bg, 0x202020);
    assert_eq!(light_palette.canvas_bg, 0xf3f4f6);
    assert_ne!(dark_palette.canvas_bg, light_palette.canvas_bg);
    assert_ne!(dark_palette.surface_bg, light_palette.surface_bg);
    let dark_clear = rgb_u32_to_rgba_f32(dark_palette.canvas_bg);
    let light_clear = rgb_u32_to_rgba_f32(light_palette.canvas_bg);
    assert_eq!(dark_clear[3], 1.0);
    assert_eq!(light_clear[3], 1.0);
    assert!((light_clear[0] - (243.0 / 255.0)).abs() < 1e-6);
    assert!((light_clear[1] - (244.0 / 255.0)).abs() < 1e-6);
    assert!((light_clear[2] - (246.0 / 255.0)).abs() < 1e-6);
    assert_ne!(dark_clear, light_clear);

    assert_eq!(APP_AUTHOR, "CodingRookie98");
    assert_eq!(APP_REPO_URL, "https://github.com/CodingRookie98/RookieView");
    let tr_en = Translator::new("en");
    let tr_zh = Translator::new("zh-CN");
    let author_en = format_about_author_localized(&tr_en);
    let author_zh = format_about_author_localized(&tr_zh);
    assert!(author_en.contains("CodingRookie98"));
    assert!(author_zh.contains("CodingRookie98"));
    assert!(!author_en.contains('\u{2068}') && !author_zh.contains('\u{2068}'));
}
