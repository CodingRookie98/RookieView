// SPDX-License-Identifier: GPL-3.0-only
//! RookieView binary composition root.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod timing;
#[cfg(target_os = "windows")]
mod win32_window;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Once, OnceLock, mpsc};
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowOptions,
    prelude::*, px, size,
};
use gpui_platform::application;
use rv_app::logging::{init_logging, install_panic_hook, redact_path_for_log};
use rv_app::persistence::{ConfigStore, record_last_seen_version};
use rv_app::platform::paths::resolve_app_paths;
use rv_app::updater::{
    UpdateChecker, UreqTransport, cleanup_after_update, cleanup_partial_downloads,
    detect_install_kind,
};
use rv_app::updater_runtime::{
    SingleInstanceHandle, acquire_single_instance, apply_update as apply_update_runtime,
    restart_app as restart_app_runtime, start_update_download as start_download_runtime,
};
use rv_core::ports::{AnimationOpener, MetadataExtractor};
use rv_core::{
    AppConfig, BookmarkEntry, DecodedImage, DocumentList, Effect, EscAction, ImageDecoder,
    ImageError, InputProfile, LoadId, NavBoundaryPolicy, ReadingMode, UpdateInfo, ViewerSession,
    WhatsNewPresentation, decide_whats_new_presentation,
};
use rv_image::{
    DefaultAnimationOpener, DefaultDecoder, ExifDateTakenProvider, ExifMetadataExtractor,
    PrefetchPool,
};
use rv_render::RenderBudget;
use rv_render::tile_cache::{TileRect, ViewportRect, split_dual_page_rects_for_pages};
use rv_render::wgpu_engine::{
    PageLayer, RenderScene, TilePixelSource, ViewportRenderSession, WgpuGpuContext,
};
use rv_ui::open_directory_in_os;
use rv_ui::presenter::{SurfaceFrame, SurfaceRenderRequest, ViewportSurfaceProvider};
use rv_ui::shell::{
    ApplyUpdateFn, ExitAutoApplyGate, NeighborPrefetcher, OpenLogsDirFn, PersistBookmarksFn,
    PersistConfigFn, PrefetchedDecode, RestartAppFn, ShellConfig, ShellTelemetry, SpawnWindowFn,
    StartUpdateDownloadFn, SurfaceProviderInit, SurfaceProviderPoller, UpdateCheckerFn,
    ViewerShell, attempt_exit_auto_apply,
};
use timing::TimingTrace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProfileOverride {
    Classic,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    show_version: bool,
    debug_log: bool,
    post_update: bool,
    profile_override: Option<ProfileOverride>,
    target_path: Option<PathBuf>,
    unknown_flag: Option<String>,
}

fn parse_cli_args<I>(args: I) -> CliOptions
where
    I: IntoIterator<Item = String>,
{
    let mut show_version = false;
    let mut debug_log = false;
    let mut post_update = false;
    let mut profile_override = None;
    let mut target_path = None;
    let mut unknown_flag = None;
    let mut positional_only = false;

    for arg in args {
        if !positional_only {
            if arg == "--" {
                positional_only = true;
                continue;
            }
            if arg == "--version" || arg == "-V" {
                show_version = true;
                continue;
            }
            if arg == "--debug-log" {
                debug_log = true;
                continue;
            }
            if arg == "--post-update" {
                post_update = true;
                continue;
            }
            if arg == "--profile=classic" {
                profile_override = Some(ProfileOverride::Classic);
                continue;
            }
            if arg == "--profile=default" {
                profile_override = Some(ProfileOverride::Default);
                continue;
            }
            if arg.starts_with("--") {
                if unknown_flag.is_none() {
                    unknown_flag = Some(arg);
                }
                continue;
            }
        }
        if target_path.is_none() {
            target_path = Some(PathBuf::from(arg));
        }
    }

    CliOptions {
        show_version,
        debug_log,
        post_update,
        profile_override,
        target_path,
        unknown_flag,
    }
}

fn resolve_debug_log_active(cfg_debug: bool, cli_debug: bool, rv_log_env: Option<&str>) -> bool {
    cfg_debug
        || cli_debug
        || rv_log_env.is_some_and(|val| {
            let trimmed = val.trim();
            trimmed.eq_ignore_ascii_case("debug") || trimmed.eq_ignore_ascii_case("trace")
        })
}

fn format_image_error_for_log(err: &ImageError, debug_log: bool) -> String {
    if debug_log {
        return err.to_string();
    }
    match err {
        ImageError::Io(io_err) => format!("io error ({:?})", io_err.kind()),
        ImageError::Unsupported(_) => "unsupported image format".to_owned(),
        ImageError::Decode(msg) => format!("decode error: {msg}"),
        ImageError::TooLarge(msg) => format!("image too large: {msg}"),
        ImageError::Cancelled => "decode cancelled".to_owned(),
    }
}

fn apply_profile_override(mut cfg: AppConfig, override_kind: Option<ProfileOverride>) -> AppConfig {
    match override_kind {
        Some(ProfileOverride::Classic) => {
            cfg.input_profile = InputProfile::ClassicZoom;
            cfg.esc_action = EscAction::ExitFullscreenOnly;
            cfg.nav_boundary = NavBoundaryPolicy::Wrap;
        }
        Some(ProfileOverride::Default) => {
            cfg.input_profile = InputProfile::BandiViewDefault;
            cfg.esc_action = EscAction::ExitApp;
            cfg.nav_boundary = NavBoundaryPolicy::StopWithHint;
        }
        None => {}
    }
    cfg
}

fn open_document_list(path: &Path) -> Result<DocumentList, ImageError> {
    if path.is_dir() {
        DocumentList::from_dir(path)
    } else {
        DocumentList::from_file(path)
    }
}

fn build_session_for_path(
    target_path: Option<&Path>,
    cfg: &AppConfig,
    debug_log: bool,
) -> (ViewerSession, Vec<Effect>) {
    let (mut session, effects) = match target_path {
        None => (ViewerSession::with_config(cfg.clone()), Vec::new()),
        Some(path) => match open_document_list(path) {
            Ok(list) => {
                log::info!(
                    "opening startup target path={}",
                    redact_path_for_log(path, debug_log)
                );
                ViewerSession::from_document_list_with_config(list, cfg.clone())
            }
            Err(error) => {
                log::warn!(
                    "cannot open startup path={}: {}",
                    redact_path_for_log(path, debug_log),
                    format_image_error_for_log(&error, debug_log)
                );
                let mut failed = ViewerSession::from_startup_error(error);
                failed.apply_config(cfg.clone());
                (failed, Vec::new())
            }
        },
    };
    session.set_date_taken_provider(Arc::new(ExifDateTakenProvider));
    (session, effects)
}

fn spawn_initial_prefetch(
    effects: &[Effect],
    decoder: &Arc<dyn ImageDecoder>,
) -> Option<PrefetchedDecode> {
    let Effect::Decode { id, path } = effects.first()? else {
        return None;
    };
    let id = *id;
    let path = path.clone();
    let decoder = Arc::clone(decoder);
    let (tx, rx) = mpsc::sync_channel(1);
    if std::thread::Builder::new()
        .name("rv-initial-decode".into())
        .spawn(move || {
            let started = Instant::now();
            let decoded = decoder.decode_path(&path).map(Arc::new);
            let decode_ms = started.elapsed().as_secs_f64() * 1000.0;
            let _ = tx.send((decoded, decode_ms));
        })
        .is_err()
    {
        return None;
    }
    Some(PrefetchedDecode { id, receiver: rx })
}

struct LazyAppPrefetcher {
    budget_bytes: usize,
    pool: OnceLock<Arc<PrefetchPool>>,
}

impl LazyAppPrefetcher {
    fn new(budget_bytes: usize) -> Self {
        Self {
            budget_bytes,
            pool: OnceLock::new(),
        }
    }

    fn get_or_init(&self) -> &Arc<PrefetchPool> {
        self.pool
            .get_or_init(|| Arc::new(PrefetchPool::new(self.budget_bytes)))
    }
}

impl NeighborPrefetcher for LazyAppPrefetcher {
    fn request_neighbors(&self, generation: u64, paths: Vec<PathBuf>) {
        self.get_or_init().request_neighbors(generation, paths);
    }

    fn take_if_ready(&self, path: &Path) -> Option<Arc<DecodedImage>> {
        self.pool.get().and_then(|p| p.take_if_ready(path))
    }

    fn cancel_older_than(&self, generation: u64) {
        if let Some(pool) = self.pool.get() {
            pool.cancel_older_than(generation);
        }
    }
}

struct BorrowedRgbaTileSource<'a> {
    width: u32,
    height: u32,
    rgba8: &'a [u8],
}

impl TilePixelSource for BorrowedRgbaTileSource<'_> {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        let step = 1u32 << rect.key.level.min(10);
        dst.clear();
        dst.reserve(rect.byte_len());
        if step == 1 {
            let src_stride = (self.width as usize) * 4;
            let row_bytes = (rect.width as usize) * 4;
            for ty in 0..rect.height {
                let sy = (rect.y + ty).min(self.height.saturating_sub(1)) as usize;
                let sx = (rect.x as usize).min(self.width as usize);
                let start = sy * src_stride + sx * 4;
                let avail = self.rgba8.len().saturating_sub(start).min(row_bytes);
                if avail > 0 {
                    dst.extend_from_slice(&self.rgba8[start..start + avail]);
                }
                if avail < row_bytes {
                    dst.resize(dst.len() + (row_bytes - avail), 0);
                }
            }
            return;
        }
        for ty in 0..rect.height {
            let sy = ((rect.y + ty) * step).min(self.height.saturating_sub(1));
            let row_base = (sy as usize) * (self.width as usize) * 4;
            for tx in 0..rect.width {
                let sx = ((rect.x + tx) * step).min(self.width.saturating_sub(1));
                let idx = row_base + (sx as usize) * 4;
                if let Some(pixel) = self.rgba8.get(idx..idx + 4) {
                    dst.extend_from_slice(pixel);
                } else {
                    dst.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
    }
}

struct WgpuSurfaceProvider {
    session: ViewportRenderSession,
}

impl WgpuSurfaceProvider {
    fn new(session: ViewportRenderSession) -> Self {
        Self { session }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DualSlotPlacement {
    zoom: f32,
    offset_x: f32,
    offset_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DualSpreadLayout {
    zoom_multiplier: f32,
    primary: DualSlotPlacement,
    secondary: Option<DualSlotPlacement>,
}

fn fit_page_into_slot(
    disp_w: u32,
    disp_h: u32,
    rect: ViewportRect,
    zoom_multiplier: f32,
    pan_delta_x: f32,
    pan_delta_y: f32,
) -> DualSlotPlacement {
    let iw = disp_w.max(1) as f32;
    let ih = disp_h.max(1) as f32;
    let slot_fit = (rect.width / iw).min(rect.height / ih).max(1e-4);
    let page_zoom = slot_fit * zoom_multiplier.max(0.05);
    let offset_x = (rect.width - iw * page_zoom) * 0.5 + pan_delta_x;
    let offset_y = (rect.height - ih * page_zoom) * 0.5 + pan_delta_y;
    DualSlotPlacement {
        zoom: page_zoom,
        offset_x,
        offset_y,
    }
}

struct DualSpreadParams {
    phys_width: u32,
    phys_height: u32,
    primary_dims: (u32, u32),
    secondary_dims: Option<(u32, u32)>,
    primary_rect: ViewportRect,
    secondary_rect: Option<ViewportRect>,
    req_zoom: f32,
    req_pan_x: f32,
    req_pan_y: f32,
}

fn compute_dual_spread_layout(params: DualSpreadParams) -> DualSpreadLayout {
    let (pw, ph) = params.primary_dims;
    let (sw, sh) = params.secondary_dims.unwrap_or((0, 0));
    let spread_w = pw.saturating_add(sw).max(1) as f32;
    let spread_h = ph.max(sh).max(1) as f32;
    let spread_fit = (params.phys_width as f32 / spread_w)
        .min(params.phys_height as f32 / spread_h)
        .max(1e-4);
    let zoom_multiplier = (params.req_zoom / spread_fit).max(0.05);

    let centered_x = (params.phys_width as f32 - spread_w * params.req_zoom) * 0.5;
    let centered_y = (params.phys_height as f32 - spread_h * params.req_zoom) * 0.5;
    let pan_delta_x = params.req_pan_x - centered_x;
    let pan_delta_y = params.req_pan_y - centered_y;

    let primary = fit_page_into_slot(
        pw,
        ph,
        params.primary_rect,
        zoom_multiplier,
        pan_delta_x,
        pan_delta_y,
    );
    let secondary = match (params.secondary_rect, params.secondary_dims) {
        (Some(rect), Some((sec_w, sec_h))) => Some(fit_page_into_slot(
            sec_w,
            sec_h,
            rect,
            zoom_multiplier,
            pan_delta_x,
            pan_delta_y,
        )),
        _ => None,
    };

    DualSpreadLayout {
        zoom_multiplier,
        primary,
        secondary,
    }
}

impl ViewportSurfaceProvider for WgpuSurfaceProvider {
    fn render_surface(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
    ) -> Result<SurfaceFrame, ImageError> {
        let rects = split_dual_page_rects_for_pages(
            req.phys_width,
            req.phys_height,
            8,
            req.reading_mode,
            req.secondary.is_some(),
        );
        let primary_src = BorrowedRgbaTileSource {
            width: req.primary.width,
            height: req.primary.height,
            rgba8: &req.primary.rgba8,
        };
        let secondary_src = req.secondary.map(|(sec_id, sec_img)| {
            (
                sec_id,
                sec_img,
                BorrowedRgbaTileSource {
                    width: sec_img.width,
                    height: sec_img.height,
                    rgba8: &sec_img.rgba8,
                },
            )
        });

        let mut pages = Vec::with_capacity(2);
        if req.reading_mode == ReadingMode::Single {
            pages.push(PageLayer {
                image_id: req.primary_id.get(),
                image_width: req.primary.width,
                image_height: req.primary.height,
                target_rect: rects.primary,
                zoom: req.zoom,
                offset_x: req.pan_x,
                offset_y: req.pan_y,
                transform: req.transform,
                source: &primary_src,
            });
        } else {
            let primary_dims = req
                .transform
                .size_after(req.primary.width, req.primary.height);
            let secondary_dims = secondary_src
                .as_ref()
                .map(|(_, simg, _)| req.transform.size_after(simg.width, simg.height));
            let layout = compute_dual_spread_layout(DualSpreadParams {
                phys_width: req.phys_width,
                phys_height: req.phys_height,
                primary_dims,
                secondary_dims,
                primary_rect: rects.primary,
                secondary_rect: rects.secondary,
                req_zoom: req.zoom,
                req_pan_x: req.pan_x,
                req_pan_y: req.pan_y,
            });
            pages.push(PageLayer {
                image_id: req.primary_id.get(),
                image_width: req.primary.width,
                image_height: req.primary.height,
                target_rect: rects.primary,
                zoom: layout.primary.zoom,
                offset_x: layout.primary.offset_x,
                offset_y: layout.primary.offset_y,
                transform: req.transform,
                source: &primary_src,
            });
            if let (Some(sec_rect), Some((sec_id, sec_img, sec_src)), Some(sec_place)) =
                (rects.secondary, secondary_src.as_ref(), layout.secondary)
            {
                pages.push(PageLayer {
                    image_id: sec_id.get(),
                    image_width: sec_img.width,
                    image_height: sec_img.height,
                    target_rect: sec_rect,
                    zoom: sec_place.zoom,
                    offset_x: sec_place.offset_x,
                    offset_y: sec_place.offset_y,
                    transform: req.transform,
                    source: sec_src,
                });
            }
        }

        let frame = self.session.render_frame(&RenderScene {
            viewport_width: req.phys_width,
            viewport_height: req.phys_height,
            filter: req.filter,
            is_interacting: req.is_interacting,
            checkerboard: req.checkerboard,
            checkerboard_size_px: 8.0,
            clear_color: rv_ui::theme::rgb_u32_to_rgba_f32(req.canvas_bg),
            pages: &pages,
        })?;

        Ok(SurfaceFrame {
            width: frame.width,
            height: frame.height,
            bgra8: frame.bgra8,
        })
    }

    fn evict_image(&mut self, id: LoadId) {
        let _ = self.session.evict_image(id.get());
    }
}

type GpuInitCell = Arc<OnceLock<Result<Arc<WgpuGpuContext>, String>>>;

struct AppRuntime {
    config: AppConfig,
    store: Arc<ConfigStore>,
    decoder: Arc<dyn ImageDecoder>,
    prefetch_pool: Arc<dyn NeighborPrefetcher>,
    metadata_extractor: Arc<dyn MetadataExtractor>,
    animation_opener: Arc<dyn AnimationOpener>,
    update_checker: UpdateCheckerFn,
    start_update_download: Option<StartUpdateDownloadFn>,
    apply_update: Option<ApplyUpdateFn>,
    restart_app: Option<RestartAppFn>,
    auto_apply_on_exit_allowed: bool,
    ready_update: Arc<std::sync::Mutex<Option<UpdateInfo>>>,
    exit_auto_apply_gate: Arc<ExitAutoApplyGate>,
    stable_startup_cleanup: Option<Arc<dyn Fn() + Send + Sync>>,
    mark_seen_callback: Option<Arc<dyn Fn() + Send + Sync>>,
    persist_bookmarks: PersistBookmarksFn,
    persist_config: PersistConfigFn,
    open_logs_dir: OpenLogsDirFn,
    debug_log: bool,
    gpu_cell: GpuInitCell,
    startup_gate_once: Arc<Once>,
    startup_gate_tx: mpsc::SyncSender<()>,
    timing: Rc<TimingTrace>,
}

fn make_surface_poller(gpu_cell: GpuInitCell, gpu_budget_bytes: usize) -> SurfaceProviderPoller {
    Box::new(move || {
        let result = gpu_cell.get()?;
        match result {
            Ok(gpu) => {
                let session = ViewportRenderSession::new(
                    Arc::clone(gpu),
                    RenderBudget {
                        tile_size_px: 512,
                        gpu_cache_bytes: gpu_budget_bytes,
                    },
                );
                let backend_name = gpu.adapter_info().backend.clone();
                Some(Ok(SurfaceProviderInit {
                    provider: Box::new(WgpuSurfaceProvider::new(session)),
                    backend_name,
                }))
            }
            Err(err) => Some(Err(err.clone())),
        }
    })
}

fn open_viewer_window(
    cx: &mut App,
    runtime: &Rc<AppRuntime>,
    target_path: Option<PathBuf>,
    initial_state: Option<(ViewerSession, Vec<Effect>, Option<PrefetchedDecode>)>,
    initial_update_rx: Option<mpsc::Receiver<rv_core::UpdateCheckOutcome>>,
    startup_whats_new: WhatsNewPresentation,
) {
    let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
    let bookmarks = runtime.store.load_bookmarks();
    let (mut session, effects, prefetched) = match initial_state {
        Some(triple) => triple,
        None => {
            let (sess, eff) =
                build_session_for_path(target_path.as_deref(), &runtime.config, runtime.debug_log);
            (sess, eff, None)
        }
    };
    session.set_bookmarks(bookmarks.clone());

    let gpu_budget_bytes = usize::try_from(runtime.config.gpu_tile_budget_mib)
        .unwrap_or(256)
        .saturating_mul(1024 * 1024);
    let surface_poller = make_surface_poller(Arc::clone(&runtime.gpu_cell), gpu_budget_bytes);

    let spawn_rt = Rc::clone(runtime);
    let spawn_window: SpawnWindowFn = Rc::new(move |opt_path, app| {
        open_viewer_window(
            app,
            &spawn_rt,
            opt_path,
            None,
            None,
            WhatsNewPresentation::None,
        );
    });
    let gate_once = Arc::clone(&runtime.startup_gate_once);
    let gate_tx = runtime.startup_gate_tx.clone();
    let stable_startup_cleanup = runtime.stable_startup_cleanup.clone();
    let mark_seen_callback = runtime.mark_seen_callback.clone();
    let on_first_frame: Rc<dyn Fn()> = Rc::new(move || {
        gate_once.call_once(|| {
            let _ = gate_tx.try_send(());
            if let Some(cleanup) = &stable_startup_cleanup {
                let cleanup = Arc::clone(cleanup);
                let _ = std::thread::Builder::new()
                    .name("rv-post-update-cleanup".into())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_millis(400));
                        cleanup();
                    });
            }
            if let Some(mark_seen) = &mark_seen_callback {
                let mark_seen = Arc::clone(mark_seen);
                let _ = std::thread::Builder::new()
                    .name("rv-seen-marker".into())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_millis(200));
                        mark_seen();
                    });
            }
        });
    });

    let set_always_on_top: rv_ui::SetAlwaysOnTopFn =
        Rc::new(|_window: &mut Window, on_top: bool| {
            #[cfg(target_os = "windows")]
            win32_window::set_always_on_top(on_top);
            #[cfg(not(target_os = "windows"))]
            let _ = on_top;
        });
    let toggle_maximize: rv_ui::ToggleMaximizeFn = Rc::new(|window: &mut Window| {
        #[cfg(target_os = "windows")]
        win32_window::toggle_maximize(window.is_maximized());
        #[cfg(not(target_os = "windows"))]
        window.zoom_window();
    });
    let delete_file: rv_ui::DeleteFileFn = Arc::new(rv_app::platform::delete::delete_file);

    let shell_config = ShellConfig {
        decoder: Arc::clone(&runtime.decoder),
        transformer: rv_image::transform_rgba8,
        telemetry: Rc::clone(&runtime.timing) as Rc<dyn ShellTelemetry>,
        version: env!("CARGO_PKG_VERSION"),
        prefetched,
        app_config: runtime.config.clone(),
        bookmarks,
        surface_poller: Some(surface_poller),
        prefetch_pool: Some(Arc::clone(&runtime.prefetch_pool)),
        metadata_extractor: Some(Arc::clone(&runtime.metadata_extractor)),
        animation_opener: Some(Arc::clone(&runtime.animation_opener)),
        update_checker: Some(Arc::clone(&runtime.update_checker)),
        initial_update_rx,
        start_update_download: runtime.start_update_download.clone(),
        apply_update: runtime.apply_update.clone(),
        restart_app: runtime.restart_app.clone(),
        startup_whats_new,
        auto_apply_on_exit_allowed: runtime.auto_apply_on_exit_allowed,
        ready_update: Some(Arc::clone(&runtime.ready_update)),
        exit_auto_apply_gate: Arc::clone(&runtime.exit_auto_apply_gate),
        persist_bookmarks: Some(Arc::clone(&runtime.persist_bookmarks)),
        persist_config: Some(Arc::clone(&runtime.persist_config)),
        delete_file: Some(delete_file),
        open_logs_dir: Some(Arc::clone(&runtime.open_logs_dir)),
        debug_log: runtime.debug_log,
        spawn_window: Some(spawn_window),
        set_always_on_top: Some(set_always_on_top),
        toggle_maximize: Some(toggle_maximize),
        on_first_frame: Some(on_first_frame),
    };

    let mut config_slot = Some((shell_config, session, effects));
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(240.0), px(180.0))),
            app_id: Some("io.rookieview.RookieView".to_owned()),
            ..Default::default()
        },
        move |window, cx| {
            let (cfg, sess, eff) = config_slot.take().unwrap_or_else(|| {
                let mut fallback = ViewerSession::empty();
                fallback.set_date_taken_provider(Arc::new(ExifDateTakenProvider));
                (
                    ShellConfig::minimal(
                        Arc::new(DefaultDecoder),
                        rv_image::transform_rgba8,
                        Rc::new(rv_ui::shell::NoopTelemetry),
                        env!("CARGO_PKG_VERSION"),
                    ),
                    fallback,
                    Vec::new(),
                )
            });
            let view = cx.new(|cx| ViewerShell::new(cfg, sess, eff, window, cx));
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            view
        },
    )
    .detach_and_log_err(cx);
}

fn main() {
    rv_app::platform::console::attach_parent_console();
    let cli = parse_cli_args(std::env::args().skip(1));
    if cli.show_version {
        println!("RookieView {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(flag) = cli.unknown_flag {
        eprintln!("rookieview: unknown option '{flag}'");
        std::process::exit(2);
    }

    let timing = Rc::new(TimingTrace::start());

    let single_instance: SingleInstanceHandle = acquire_single_instance();
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rookieview.exe"));
    let app_paths = resolve_app_paths(&exe_path);
    let install_kind = detect_install_kind(&exe_path, &app_paths);
    let exe_dir = exe_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    cleanup_partial_downloads(install_kind, &exe_dir);
    install_panic_hook(
        app_paths.logs_dir.clone(),
        env!("CARGO_PKG_VERSION"),
        app_paths.is_portable,
    );

    let store = Arc::new(ConfigStore::new(app_paths.clone()));
    let load_info = store.load_config_info();
    let config_existed = load_info.config_existed;
    let loaded_config = load_info.config;
    let prior_last_seen = loaded_config.last_seen_version.clone();
    let mut cfg = apply_profile_override(loaded_config, cli.profile_override);
    let current_version = env!("CARGO_PKG_VERSION");
    let startup_whats_new = decide_whats_new_presentation(
        current_version,
        prior_last_seen.as_deref(),
        config_existed,
        cli.post_update,
        cli.target_path.is_some(),
    );
    let rv_log_env = std::env::var("RV_LOG").ok();
    let effective_debug =
        resolve_debug_log_active(cfg.debug_log, cli.debug_log, rv_log_env.as_deref());
    let _log_guard = match init_logging(&app_paths.logs_dir, cli.debug_log || cfg.debug_log) {
        Ok(guard) => Some(guard),
        Err(err) => {
            eprintln!("rookieview: failed to initialize logging: {err}");
            None
        }
    };
    let seen_marker_needed = prior_last_seen.as_deref() != Some(current_version);
    if seen_marker_needed {
        cfg.last_seen_version = Some(current_version.to_owned());
    }
    let live_config: Arc<std::sync::Mutex<AppConfig>> =
        Arc::new(std::sync::Mutex::new(cfg.clone()));
    let mark_seen_callback: Option<Arc<dyn Fn() + Send + Sync>> = if seen_marker_needed {
        let store_seen = Arc::clone(&store);
        let live_seen = Arc::clone(&live_config);
        Some(Arc::new(move || {
            if let Err(err) = record_last_seen_version(&store_seen, &live_seen, current_version) {
                log::warn!("failed to record last_seen_version: {err}");
            }
        }))
    } else {
        None
    };
    let stable_startup_cleanup: Option<Arc<dyn Fn() + Send + Sync>> = if cli.post_update {
        let cleanup_exe = exe_path.clone();
        Some(Arc::new(move || {
            cleanup_after_update(install_kind, &cleanup_exe, true);
        }))
    } else {
        None
    };
    let ready_update: Arc<std::sync::Mutex<Option<UpdateInfo>>> =
        Arc::new(std::sync::Mutex::new(None));
    let exit_auto_apply_gate = Arc::new(ExitAutoApplyGate::new());

    let decoder: Arc<dyn ImageDecoder> = Arc::new(DefaultDecoder);
    let (session, initial_effects) =
        build_session_for_path(cli.target_path.as_deref(), &cfg, effective_debug);
    let prefetched = spawn_initial_prefetch(&initial_effects, &decoder);

    let prefetch_bytes = usize::try_from(cfg.prefetch_budget_mib)
        .unwrap_or(128)
        .saturating_mul(1024 * 1024);
    let prefetch_pool: Arc<dyn NeighborPrefetcher> =
        Arc::new(LazyAppPrefetcher::new(prefetch_bytes));
    let metadata_extractor: Arc<dyn MetadataExtractor> = Arc::new(ExifMetadataExtractor);
    let animation_opener: Arc<dyn AnimationOpener> = Arc::new(DefaultAnimationOpener);

    let update_checker: UpdateCheckerFn = Arc::new(|app_cfg, manual| {
        UpdateChecker::new(UreqTransport).check(env!("CARGO_PKG_VERSION"), app_cfg, manual)
    });

    let in_app_updates_supported = install_kind.supports_in_app_update();
    let start_update_download: Option<StartUpdateDownloadFn> = if in_app_updates_supported {
        let exe_dir_for_download = exe_dir;
        Some(Arc::new(move |app_cfg: &AppConfig, info: &UpdateInfo| {
            start_download_runtime(install_kind, &exe_dir_for_download, app_cfg, info)
        }))
    } else {
        None
    };
    let apply_update: Option<ApplyUpdateFn> = if in_app_updates_supported {
        let exe_path_for_apply = exe_path.clone();
        let single_for_apply = Arc::clone(&single_instance);
        Some(Arc::new(move |_app_cfg: &AppConfig, info: &UpdateInfo| {
            apply_update_runtime(install_kind, &exe_path_for_apply, &single_for_apply, info)
        }))
    } else {
        None
    };
    let restart_app: RestartAppFn = {
        let exe_path_for_restart = exe_path.clone();
        let single_for_restart = Arc::clone(&single_instance);
        let args_for_restart: Vec<String> = std::env::args().skip(1).collect();
        Arc::new(move |_app_cfg: &AppConfig| {
            restart_app_runtime(
                &exe_path_for_restart,
                &args_for_restart,
                &single_for_restart,
            )
        })
    };

    let store_for_bookmarks = Arc::clone(&store);
    let persist_bookmarks: PersistBookmarksFn = Arc::new(move |entries: &[BookmarkEntry]| {
        if let Err(err) = store_for_bookmarks.save_bookmarks(entries) {
            log::warn!("failed to save bookmarks: {err}");
        }
    });

    let store_for_config = Arc::clone(&store);
    let live_for_persist = Arc::clone(&live_config);
    let persist_config: PersistConfigFn = Arc::new(move |next_cfg: &AppConfig| {
        let mut guard = match live_for_persist.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Err(err) = store_for_config.save_config(next_cfg) {
            log::warn!("failed to save config: {err}");
        }
        *guard = next_cfg.clone();
    });

    let logs_dir = app_paths.logs_dir;
    let open_logs_dir: OpenLogsDirFn = Arc::new(move || {
        if let Err(err) = std::fs::create_dir_all(&logs_dir) {
            log::warn!("failed to create logs directory: {err}");
            return;
        }
        open_directory_in_os(&logs_dir);
    });

    let gpu_cell: GpuInitCell = Arc::new(OnceLock::new());
    let gpu_cell_bg = Arc::clone(&gpu_cell);
    let (startup_gate_tx, startup_gate_rx) = mpsc::sync_channel::<()>(1);
    let (update_tx, initial_update_rx) = if cfg.update_mode.auto_check() {
        let (tx, rx) = mpsc::sync_channel(1);
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };
    let cfg_for_bg = cfg.clone();
    let update_checker_bg = Arc::clone(&update_checker);

    // Defer GPU context initialization and optional update check threads until after the first
    // frame (or empty-window fallback timeout) so startup never contends with GPUI / initial decode.
    let _ = std::thread::Builder::new()
        .name("rv-deferred-init".into())
        .spawn(move || {
            let _ = startup_gate_rx.recv_timeout(Duration::from_millis(2000));
            std::thread::sleep(Duration::from_millis(30));

            if let Some(tx) = update_tx {
                let _ = std::thread::Builder::new()
                    .name("rv-auto-update".into())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_secs(3));
                        let state = update_checker_bg(&cfg_for_bg, false);
                        let _ = tx.send(state);
                    });
            }

            let result = WgpuGpuContext::new()
                .map(Arc::new)
                .map_err(|err| err.to_string());
            let _ = gpu_cell_bg.set(result);
        });

    let runtime = Rc::new(AppRuntime {
        config: cfg,
        store,
        decoder,
        prefetch_pool,
        metadata_extractor,
        animation_opener,
        update_checker,
        start_update_download,
        apply_update,
        restart_app: Some(restart_app),
        auto_apply_on_exit_allowed: install_kind.can_auto_apply_on_exit(),
        ready_update: Arc::clone(&ready_update),
        exit_auto_apply_gate: Arc::clone(&exit_auto_apply_gate),
        stable_startup_cleanup,
        mark_seen_callback,
        persist_bookmarks,
        persist_config,
        open_logs_dir,
        debug_log: effective_debug,
        gpu_cell,
        startup_gate_once: Arc::new(Once::new()),
        startup_gate_tx,
        timing: Rc::clone(&timing),
    });

    let mut initial_state = Some((session, initial_effects, prefetched));
    let mut initial_update = initial_update_rx;
    let ready_for_quit = Arc::clone(&ready_update);
    let exit_gate_for_quit = Arc::clone(&exit_auto_apply_gate);
    let config_for_quit = Arc::clone(&live_config);
    let single_for_quit = Arc::clone(&single_instance);
    let exe_for_quit = exe_path;

    application().run(move |cx: &mut App| {
        cx.on_app_quit(move |_cx| {
            let auto_apply_mode = config_for_quit
                .lock()
                .map(|config| config.update_mode.auto_apply_on_exit())
                .unwrap_or(false);
            if auto_apply_mode
                && install_kind.can_auto_apply_on_exit()
                && let Some((_info, result)) =
                    attempt_exit_auto_apply(&exit_gate_for_quit, &ready_for_quit, |info| {
                        apply_update_runtime(install_kind, &exe_for_quit, &single_for_quit, info)
                    })
                && let Err(err) = result
            {
                log::warn!("failed to apply update on quit: {err}");
            }
            async {}
        })
        .detach();
        open_viewer_window(
            cx,
            &runtime,
            cli.target_path.clone(),
            initial_state.take(),
            initial_update.take(),
            startup_whats_new,
        );
        timing.mark("window_created");
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_render::tile_cache::split_dual_page_rects;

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
}
