// SPDX-License-Identifier: GPL-3.0-only
//! RookieView binary composition root.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(all(not(debug_assertions), feature = "test-update-override"))]
compile_error!("feature `test-update-override` must never be enabled in release builds");

mod timing;
#[cfg(all(debug_assertions, feature = "test-update-override"))]
mod updater_test_override;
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
#[cfg(not(all(debug_assertions, feature = "test-update-override")))]
use rv_app::updater::{UpdateChecker, UreqTransport};
use rv_app::updater::{cleanup_after_update, cleanup_partial_downloads, detect_install_kind};
use rv_app::updater_runtime::{
    SingleInstanceHandle, acquire_single_instance, apply_update as apply_update_runtime,
    restart_app as restart_app_runtime, start_update_download as start_download_runtime,
};
use rv_core::ports::{AnimationOpener, MetadataExtractor};
use rv_core::{
    AppConfig, BookmarkEntry, DecodedImage, DocumentList, Effect, ImageDecoder, ImageError,
    UpdateInfo, ViewerSession, WhatsNewPresentation, decide_whats_new_presentation,
};
use rv_image::{
    DefaultAnimationOpener, DefaultDecoder, ExifDateTakenProvider, ExifMetadataExtractor,
    PrefetchPool,
};
use rv_render::wgpu_engine::WgpuGpuContext;
use rv_ui::shell::{
    ApplyUpdateFn, ExitAutoApplyGate, MoveFileFailure, NeighborPrefetcher, OpenLogsDirFn,
    PersistBookmarksFn, PersistConfigFn, PlatformOps, PrefetchedDecode, RestartAppFn, ShellConfig,
    ShellTelemetry, SpawnWindowFn, StartUpdateDownloadFn, ThumbnailProvider, UpdateCheckerFn,
    ViewerShell, attempt_exit_auto_apply,
};
use timing::TimingTrace;

mod cli;
mod surface_provider;
mod thumbnail_provider;

use cli::{
    apply_profile_override, format_image_error_for_log, parse_cli_args, resolve_debug_log_active,
};
use surface_provider::{GpuInitCell, make_surface_poller};

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

fn timing_env_enabled() -> bool {
    match std::env::var_os("RV_TIMING") {
        Some(value) => !value.is_empty() && value != "0",
        None => false,
    }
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
            let timing_enabled = timing_env_enabled();
            if timing_enabled {
                eprintln!("[rv-timing] initial_decode_start");
            }
            let started = Instant::now();
            let decoded = decoder.decode_path(&path).map(Arc::new);
            let decode_ms = started.elapsed().as_secs_f64() * 1000.0;
            if timing_enabled {
                eprintln!("[rv-timing] initial_decode_done decode_ms={decode_ms:.1}");
            }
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

struct AppRuntime {
    config: AppConfig,
    store: Arc<ConfigStore>,
    decoder: Arc<dyn ImageDecoder>,
    prefetch_pool: Arc<dyn NeighborPrefetcher>,
    thumbnail_pool: Arc<dyn ThumbnailProvider>,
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
    runtime.timing.mark("after_bookmarks_load");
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
    let platform_ops = PlatformOps {
        copy_file: Some(Arc::new(rv_app::platform::shell_ops::copy_file_to_dir)),
        move_file: Some(Arc::new(|src: &Path, dest_dir: &Path| {
            rv_app::platform::shell_ops::move_file_without_overwrite(src, dest_dir).map_err(|err| {
                match err {
                    rv_app::platform::shell_ops::MoveFileError::TargetExists(path) => {
                        MoveFileFailure::TargetExists(path)
                    }
                    other => MoveFileFailure::Failed(other.to_string()),
                }
            })
        })),
        find_sibling_folder: Some(Arc::new(
            rv_app::platform::shell_ops::find_sibling_image_folder,
        )),
        reveal_in_file_manager: Some(Arc::new(
            rv_app::platform::shell_ops::reveal_in_file_manager,
        )),
        open_external_target: Some(Arc::new(rv_app::platform::shell_ops::open_external_target)),
        open_directory: Some(Arc::new(rv_app::platform::shell_ops::open_directory_in_os)),
    };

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
        thumbnail_pool: Some(Arc::clone(&runtime.thumbnail_pool)),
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
        platform_ops,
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

#[cfg(all(debug_assertions, feature = "test-update-override"))]
fn build_update_checker() -> UpdateCheckerFn {
    Arc::new(|app_cfg: &AppConfig, manual: bool| {
        updater_test_override::check_update(env!("CARGO_PKG_VERSION"), app_cfg, manual)
    })
}

#[cfg(not(all(debug_assertions, feature = "test-update-override")))]
fn build_update_checker() -> UpdateCheckerFn {
    Arc::new(|app_cfg: &AppConfig, manual: bool| {
        UpdateChecker::new(UreqTransport).check(env!("CARGO_PKG_VERSION"), app_cfg, manual)
    })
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
    timing.mark("after_single_instance");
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
    timing.mark("after_config_load");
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
    timing.mark("after_logging_init");
    let heif_availability = rv_app::platform::wic_heif::probe_heif_availability();
    timing.mark("after_wic_probe");
    log::info!("HEIF/HEIC runtime availability: {heif_availability:?}");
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

    let decoder: Arc<dyn ImageDecoder> = Arc::new(
        rv_app::platform::wic_heif::WicHeifDecoder::with_availability(
            Arc::new(DefaultDecoder),
            heif_availability,
        ),
    );
    let (session, initial_effects) =
        build_session_for_path(cli.target_path.as_deref(), &cfg, effective_debug);
    timing.mark("after_session_build");
    let prefetched = spawn_initial_prefetch(&initial_effects, &decoder);

    let prefetch_bytes = usize::try_from(cfg.prefetch_budget_mib)
        .unwrap_or(128)
        .saturating_mul(1024 * 1024);
    let prefetch_pool: Arc<dyn NeighborPrefetcher> =
        Arc::new(LazyAppPrefetcher::new(prefetch_bytes));
    let thumbnail_pool: Arc<dyn ThumbnailProvider> =
        Arc::new(thumbnail_provider::LazyAppThumbnailPool::new());
    let metadata_extractor: Arc<dyn MetadataExtractor> = Arc::new(ExifMetadataExtractor);
    let animation_opener: Arc<dyn AnimationOpener> = Arc::new(DefaultAnimationOpener);

    let update_checker: UpdateCheckerFn = build_update_checker();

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
        if let Err(err) = store_for_config.save_config_and_sync_live(next_cfg, &live_for_persist) {
            log::warn!("failed to save config: {err}");
        }
    });

    let logs_dir = app_paths.logs_dir;
    let open_logs_dir: OpenLogsDirFn = Arc::new(move || {
        if let Err(err) = std::fs::create_dir_all(&logs_dir) {
            log::warn!("failed to create logs directory: {err}");
            return;
        }
        rv_app::platform::shell_ops::open_directory_in_os(&logs_dir);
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
            let timing_enabled = timing_env_enabled();
            let _ = startup_gate_rx.recv_timeout(Duration::from_millis(2000));
            if timing_enabled {
                eprintln!("[rv-timing] deferred_gate_released");
            }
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

            let wgpu_started = Instant::now();
            if timing_enabled {
                eprintln!("[rv-timing] wgpu_init_start");
            }
            let result = WgpuGpuContext::new()
                .map(Arc::new)
                .map_err(|err| err.to_string());
            if timing_enabled {
                let elapsed_ms = wgpu_started.elapsed().as_secs_f64() * 1000.0;
                eprintln!("[rv-timing] wgpu_init_done elapsed_ms={elapsed_ms:.1}");
            }
            let _ = gpu_cell_bg.set(result);
        });

    let runtime = Rc::new(AppRuntime {
        config: cfg,
        store,
        decoder,
        prefetch_pool,
        thumbnail_pool,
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

    timing.mark("before_app_run");
    application().run(move |cx: &mut App| {
        runtime.timing.mark("app_run_entered");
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
