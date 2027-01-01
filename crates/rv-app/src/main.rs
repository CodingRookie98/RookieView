// SPDX-License-Identifier: GPL-3.0-only
//! RookieView binary composition root.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(all(not(debug_assertions), feature = "test-update-override"))]
compile_error!("feature `test-update-override` must never be enabled in release builds");

mod host_adapters;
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
    App, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, prelude::*, px,
    size,
};
use gpui_platform::application;
use host_adapters::{
    AppArchiveServicePort, AppHostPlatform, AppRestarter, AppUpdateService, BookmarksPersister,
    ConfigPersister, LogsDirOpener, UpdateApplier, UpdateCheck, UpdateDownloadStarter,
    UpdateServiceDeps, build_archive_service, embedded_release_notes, media_pipeline_ports,
};
use rv_app::archive_service::ArchiveService;
use rv_app::logging::{init_logging, install_panic_hook, redact_path_for_log};
use rv_app::persistence::{ConfigStore, SharedWindowConfig, record_last_seen_version};
use rv_app::platform::paths::resolve_app_paths;
#[cfg(not(all(debug_assertions, feature = "test-update-override")))]
use rv_app::updater::{UpdateChecker, UreqTransport};
use rv_app::updater::{cleanup_after_update, cleanup_partial_downloads, detect_install_kind};
use rv_app::updater_runtime::{
    SingleInstanceHandle, acquire_single_instance, apply_update as apply_update_runtime,
    restart_app as restart_app_runtime, start_update_download as start_download_runtime,
};
use rv_core::cli_overrides::SharedCliOverrides;
use rv_core::ports::{AnimationOpener, MetadataExtractor};
use rv_core::{
    AppConfig, ArchiveFormat, BookmarkEntry, ColorManagementMode, DecodedImage, DocumentList,
    Effect, ImageDecoder, ImageError, OpenTargetKind, UpdateInfo, ViewerSession,
    WhatsNewPresentation, classify_open_path, decide_whats_new_presentation,
};
use rv_image::{
    DefaultAnimationOpener, DefaultDecoder, ExifDateTakenProvider, ExifMetadataExtractor,
    PrefetchPool,
};
use rv_render::wgpu_engine::WgpuGpuContext;
use rv_ui::UiAction;
use rv_ui::shell::{
    HostPlatform, NeighborPrefetcher, PrefetchedDecode, ShellConfig, ShellTelemetry,
    ThumbnailProvider, UpdateService, ViewerShell, WhatsNewConfig,
};
use timing::TimingTrace;

mod cli;
mod surface_provider;
mod thumbnail_provider;

use cli::{
    SlideshowRequest, apply_profile_override, format_image_error_for_log, parse_cli_args,
    resolve_debug_log_active, startup_slideshow_command,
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

fn open_document_list_with_service(
    path: &Path,
    config: &AppConfig,
    archive_service: &ArchiveService,
) -> Result<DocumentList, ImageError> {
    match classify_open_path(path, path.is_dir()) {
        OpenTargetKind::Directory => DocumentList::from_dir(path),
        OpenTargetKind::ImageFile(_) => DocumentList::from_file(path),
        OpenTargetKind::ArchiveFile(format) => {
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let outcome = archive_service.list_archive_docs_with_config(
                path,
                format,
                &[],
                &[],
                &cancel,
                config,
            )?;
            Ok(DocumentList::from_documents(outcome.documents, None))
        }
        OpenTargetKind::Unsupported => Err(ImageError::Unsupported(format!(
            "unsupported open target: {}",
            path.display()
        ))),
    }
}

#[cfg(test)]
fn open_document_list(path: &Path) -> Result<DocumentList, ImageError> {
    let config = AppConfig::default();
    let service = build_archive_service(&config);
    open_document_list_with_service(path, &config, &service)
}

/// Resolve a CLI/startup archive target without normalizing the path; the shell lists it
/// asynchronously so encrypted/corrupt archives reach the guided error panel.
fn startup_archive_target(path: Option<&Path>) -> Option<(PathBuf, ArchiveFormat)> {
    let path = path.filter(|candidate| !candidate.is_dir())?;
    Some((path.to_path_buf(), ArchiveFormat::from_path(path)?))
}

fn build_session_for_path(
    target_path: Option<&Path>,
    cfg: &AppConfig,
    debug_log: bool,
    cli_profile_overrides: Option<&SharedCliOverrides>,
) -> (ViewerSession, Vec<Effect>) {
    let startup_is_archive = startup_archive_target(target_path).is_some();
    let archive_service = build_archive_service(cfg);
    let (mut session, effects) = match target_path {
        _ if startup_is_archive => (ViewerSession::with_config(cfg.clone()), Vec::new()),
        None => (ViewerSession::with_config(cfg.clone()), Vec::new()),
        Some(path) => match open_document_list_with_service(path, cfg, &archive_service) {
            Ok(list) => {
                log::info!(
                    "opening startup target path={}",
                    redact_path_for_log(path, debug_log)
                );
                let mut session = ViewerSession::with_config(cfg.clone());
                session.set_date_taken_provider(Arc::new(ExifDateTakenProvider));
                session.set_natural_comparator(Arc::new(
                    rv_app::platform::natural_sort::PlatformNaturalComparator,
                ));
                let effects = session.with_open_list_sorted(list);
                (session, effects)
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
    if let Some(shared) = cli_profile_overrides {
        session = session.with_shared_cli_profile_overrides(shared);
    }
    session.set_date_taken_provider(Arc::new(ExifDateTakenProvider));
    session.set_natural_comparator(Arc::new(
        rv_app::platform::natural_sort::PlatformNaturalComparator,
    ));
    (session, effects)
}

/// Pre-override on-disk config captured only when a CLI `--profile` override is active.
fn cli_profile_baseline_for(
    override_kind: Option<cli::ProfileOverride>,
    loaded_config: &AppConfig,
) -> Option<AppConfig> {
    override_kind.is_some().then(|| loaded_config.clone())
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

    fn clear(&self) {
        if let Some(pool) = self.pool.get() {
            pool.clear();
        }
    }
}

fn build_thumbnail_color_source(
    live_config: Arc<std::sync::Mutex<AppConfig>>,
    monitor_cache: Arc<rv_app::platform::display_icc::MonitorIccCache>,
) -> thumbnail_provider::ThumbnailColorSource {
    Arc::new(move || {
        let mode = live_config
            .lock()
            .map(|config| config.color_management_mode)
            .unwrap_or_default();
        let monitor_icc = if mode == ColorManagementMode::Monitor {
            monitor_cache.current()
        } else {
            rv_app::platform::display_icc::MonitorIccProfile::unavailable(
                rv_app::platform::display_icc::MonitorIccState::Unsupported,
            )
        };
        thumbnail_provider::ThumbnailColorContext { mode, monitor_icc }
    })
}

struct AppRuntime {
    shared_config: Arc<SharedWindowConfig>,
    store: Arc<ConfigStore>,
    decoder: Arc<dyn ImageDecoder>,
    archive_service: Arc<ArchiveService>,
    prefetch_pool: Arc<dyn NeighborPrefetcher>,
    thumbnail_pool: Arc<dyn ThumbnailProvider>,
    metadata_extractor: Arc<dyn MetadataExtractor>,
    animation_opener: Arc<dyn AnimationOpener>,
    update_service: Arc<AppUpdateService>,
    host: Arc<AppHostPlatform>,
    stable_startup_cleanup: Option<Arc<dyn Fn() + Send + Sync>>,
    mark_seen_callback: Option<Arc<dyn Fn() + Send + Sync>>,
    debug_log: bool,
    gpu_cell: GpuInitCell,
    startup_gate_once: Arc<Once>,
    startup_gate_tx: mpsc::SyncSender<()>,
}

fn open_viewer_window(
    cx: &mut App,
    runtime: &Arc<AppRuntime>,
    target_path: Option<PathBuf>,
    initial_state: Option<(ViewerSession, Vec<Effect>, Option<PrefetchedDecode>)>,
    startup_whats_new: WhatsNewPresentation,
    timing: Option<&Rc<TimingTrace>>,
    slideshow: Option<SlideshowRequest>,
) {
    let timing = timing
        .cloned()
        .unwrap_or_else(|| Rc::new(TimingTrace::start()));
    let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
    let bookmarks = runtime.store.load_bookmarks();
    timing.mark("after_bookmarks_load");
    let window_config = runtime.shared_config.snapshot();
    let (mut session, effects, prefetched) = match initial_state {
        Some(triple) => triple,
        None => {
            let (sess, eff) = build_session_for_path(
                target_path.as_deref(),
                &window_config.config,
                runtime.debug_log,
                window_config.cli_profile_overrides.as_ref(),
            );
            (sess, eff, None)
        }
    };
    // Startup archive targets are resolved asynchronously by the shell archive runtime so
    // password prompts and localized error panels use the same path as File -> Open.
    let archive_target = startup_archive_target(target_path.as_deref());
    session.set_bookmarks(bookmarks.clone());
    let startup_slideshow = startup_slideshow_command(slideshow, &session);

    let gpu_budget_bytes = usize::try_from(window_config.config.gpu_tile_budget_mib)
        .unwrap_or(256)
        .saturating_mul(1024 * 1024);
    let main_hwnd_cell = Arc::new(std::sync::atomic::AtomicIsize::new(0));
    let surface_poller = make_surface_poller(
        Arc::clone(&runtime.gpu_cell),
        gpu_budget_bytes,
        Arc::clone(&main_hwnd_cell),
    );

    let spawn_rt = Arc::downgrade(runtime);
    runtime
        .host
        .set_spawn_window(Box::new(move |opt_path, app| {
            if let Some(runtime) = spawn_rt.upgrade() {
                open_viewer_window(
                    app,
                    &runtime,
                    opt_path,
                    None,
                    WhatsNewPresentation::None,
                    None,
                    None,
                );
            }
        }));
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

    let host: Arc<dyn HostPlatform> = runtime.host.clone();
    let update_service: Arc<dyn UpdateService> = runtime.update_service.clone();
    let shell_config = ShellConfig {
        media: media_pipeline_ports(
            Arc::clone(&runtime.decoder),
            Some(Arc::clone(&runtime.prefetch_pool)),
            Some(Arc::clone(&runtime.thumbnail_pool)),
            Some(Arc::clone(&runtime.metadata_extractor)),
            Some(Arc::clone(&runtime.animation_opener)),
            Some(Arc::new(AppArchiveServicePort::new(Arc::clone(
                &runtime.archive_service,
            )))),
        ),
        host,
        update_service: Some(update_service),
        telemetry: Rc::clone(&timing) as Rc<dyn ShellTelemetry>,
        version: env!("CARGO_PKG_VERSION"),
        prefetched,
        app_config: window_config.config.clone(),
        bookmarks,
        surface_poller: Some(surface_poller),
        whats_new: WhatsNewConfig {
            presentation: startup_whats_new,
            release_notes: embedded_release_notes(),
        },
        debug_log: runtime.debug_log,
        on_first_frame: Some(on_first_frame),
    };

    let fallback_snapshot = window_config;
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
            #[cfg(windows)]
            {
                use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
                if let Ok(handle) = window.window_handle()
                    && let RawWindowHandle::Win32(win32) = handle.as_raw()
                {
                    main_hwnd_cell.store(win32.hwnd.get(), std::sync::atomic::Ordering::Release);
                }
            }
            #[cfg(not(windows))]
            let _ = &main_hwnd_cell;
            let (cfg, sess, eff) = config_slot.take().unwrap_or_else(|| {
                let mut fallback = ViewerSession::with_config(fallback_snapshot.config.clone());
                if let Some(shared) = fallback_snapshot.cli_profile_overrides.as_ref() {
                    fallback = fallback.with_shared_cli_profile_overrides(shared);
                }
                fallback.set_date_taken_provider(Arc::new(ExifDateTakenProvider));
                fallback.set_natural_comparator(Arc::new(
                    rv_app::platform::natural_sort::PlatformNaturalComparator,
                ));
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
            if let Some((archive_path, archive_format)) = archive_target {
                let view_for_archive = view.clone();
                window.defer(cx, move |window, cx| {
                    view_for_archive.update(cx, |shell, cx| {
                        shell.open_startup_archive(archive_path, archive_format, window, cx);
                    });
                });
            }
            if let Some(command) = startup_slideshow {
                let view_for_slideshow = view.clone();
                window.defer(cx, move |window, cx| {
                    view_for_slideshow.update(cx, |shell, cx| {
                        shell.handle_ui_action(UiAction::Dispatch(command), window, cx);
                    });
                });
            }
            let focus = view.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            view
        },
    )
    .detach_and_log_err(cx);
}

#[cfg(all(debug_assertions, feature = "test-update-override"))]
fn build_update_checker() -> UpdateCheck {
    Arc::new(|app_cfg: &AppConfig, manual: bool| {
        updater_test_override::check_update(env!("CARGO_PKG_VERSION"), app_cfg, manual)
    })
}

#[cfg(not(all(debug_assertions, feature = "test-update-override")))]
fn build_update_checker() -> UpdateCheck {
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
    // `--profile=classic|default` is a process-local override; keep the pre-override disk
    // values so unedited profile fields never leak into persisted `config.json`.
    let cli_profile_baseline = cli_profile_baseline_for(cli.profile_override, &loaded_config);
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
    let monitor_icc_cache = Arc::new(rv_app::platform::display_icc::MonitorIccCache::new());
    let startup_monitor_icc = monitor_icc_cache.current();
    log::info!(
        "color management mode={:?} {}",
        cfg.color_management_mode,
        startup_monitor_icc.diagnostics_line()
    );
    let seen_marker_needed = prior_last_seen.as_deref() != Some(current_version);
    if seen_marker_needed {
        cfg.last_seen_version = Some(current_version.to_owned());
    }
    // `--profile=classic|default` is shared by every window: the tracker keeps the
    // on-disk baseline and remaining masks so New Window inherits explicit Settings
    // choices instead of re-applying overrides that were already released.
    let shared_cli_overrides = cli_profile_baseline
        .as_ref()
        .map(|baseline| SharedCliOverrides::new(baseline, &cfg));
    let shared_config = Arc::new(SharedWindowConfig::new(
        cfg.clone(),
        shared_cli_overrides.clone(),
    ));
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
    let wic_decoder: Arc<dyn ImageDecoder> = Arc::new(
        rv_app::platform::wic_heif::WicHeifDecoder::with_availability(
            Arc::new(DefaultDecoder),
            heif_availability,
        ),
    );
    let decoder: Arc<dyn ImageDecoder> =
        Arc::new(rv_app::platform::raw_host::RawHostDecoder::new(wic_decoder));
    let archive_service = build_archive_service(&cfg);
    let (session, initial_effects) = build_session_for_path(
        cli.target_path.as_deref(),
        &cfg,
        effective_debug,
        shared_cli_overrides.as_ref(),
    );
    timing.mark("after_session_build");
    let prefetched = spawn_initial_prefetch(&initial_effects, &decoder);

    let prefetch_bytes = usize::try_from(cfg.prefetch_budget_mib)
        .unwrap_or(128)
        .saturating_mul(1024 * 1024);
    let prefetch_pool: Arc<dyn NeighborPrefetcher> =
        Arc::new(LazyAppPrefetcher::new(prefetch_bytes));
    let thumbnail_pool: Arc<dyn ThumbnailProvider> = Arc::new(
        thumbnail_provider::LazyAppThumbnailPool::new_with_color_source(
            build_thumbnail_color_source(Arc::clone(&live_config), Arc::clone(&monitor_icc_cache)),
        ),
    );
    let metadata_extractor: Arc<dyn MetadataExtractor> = Arc::new(
        rv_app::platform::raw_host::RawMetadataExtractor::new(Arc::new(ExifMetadataExtractor)),
    );
    let animation_opener: Arc<dyn AnimationOpener> = Arc::new(DefaultAnimationOpener);

    let update_checker: UpdateCheck = build_update_checker();

    let in_app_updates_supported = install_kind.supports_in_app_update();
    let start_update_download: Option<UpdateDownloadStarter> = if in_app_updates_supported {
        let exe_dir_for_download = exe_dir;
        Some(Arc::new(move |app_cfg: &AppConfig, info: &UpdateInfo| {
            start_download_runtime(install_kind, &exe_dir_for_download, app_cfg, info)
        }))
    } else {
        None
    };
    let apply_update: Option<UpdateApplier> = if in_app_updates_supported {
        let exe_path_for_apply = exe_path.clone();
        let single_for_apply = Arc::clone(&single_instance);
        Some(Arc::new(move |_app_cfg: &AppConfig, info: &UpdateInfo| {
            apply_update_runtime(install_kind, &exe_path_for_apply, &single_for_apply, info)
        }))
    } else {
        None
    };
    let restart_app: AppRestarter = {
        let exe_path_for_restart = exe_path;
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
    let persist_bookmarks: BookmarksPersister = Arc::new(move |entries: &[BookmarkEntry]| {
        if let Err(err) = store_for_bookmarks.save_bookmarks(entries) {
            log::warn!("failed to save bookmarks: {err}");
        }
    });

    let store_for_config = Arc::clone(&store);
    let live_for_persist = Arc::clone(&live_config);
    let shared_for_persist = Arc::clone(&shared_config);
    let persist_config: ConfigPersister = Arc::new(move |next_cfg: &AppConfig| {
        if let Err(err) =
            shared_for_persist.persist_config(&store_for_config, next_cfg, &live_for_persist)
        {
            log::warn!("failed to save config: {err}");
        }
    });

    let logs_dir = app_paths.logs_dir.clone();
    let open_logs_dir: LogsDirOpener = Arc::new(move || {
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
    let cfg_for_bg = cfg;
    let update_service = Arc::new(AppUpdateService::new(UpdateServiceDeps {
        check_updates: update_checker,
        start_download: start_update_download,
        apply_update,
        restart_app: Some(restart_app),
        can_auto_apply_on_exit: install_kind.can_auto_apply_on_exit(),
        initial_update_rx,
    }));
    let host_platform = Arc::new(
        AppHostPlatform::new(
            persist_config,
            persist_bookmarks,
            open_logs_dir,
            app_paths.logs_dir,
            app_paths.is_portable,
        )
        .with_monitor_icc_cache(Arc::clone(&monitor_icc_cache)),
    );
    let update_service_bg = Arc::clone(&update_service);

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
                        let state = update_service_bg.check_updates(&cfg_for_bg, false);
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

    let runtime = Arc::new(AppRuntime {
        shared_config,
        store,
        decoder,
        archive_service,
        prefetch_pool,
        thumbnail_pool,
        metadata_extractor,
        animation_opener,
        update_service,
        host: host_platform,
        stable_startup_cleanup,
        mark_seen_callback,
        debug_log: effective_debug,
        gpu_cell,
        startup_gate_once: Arc::new(Once::new()),
        startup_gate_tx,
    });

    let mut initial_state = Some((session, initial_effects, prefetched));
    let update_service_for_quit = Arc::clone(&runtime.update_service);
    let config_for_quit = Arc::clone(&live_config);
    let runtime_for_quit = Arc::clone(&runtime);

    timing.mark("before_app_run");
    application().run(move |cx: &mut App| {
        timing.mark("app_run_entered");
        cx.on_app_quit(move |_cx| {
            // Keep the shared runtime alive for GPUI's whole message loop. The launch
            // closure is dropped once `on_finish_launching` returns, while later
            // "New Window" requests upgrade the host's `Weak<AppRuntime>`.
            let _runtime_lifetime_anchor = &runtime_for_quit;
            let auto_apply_config = config_for_quit
                .lock()
                .ok()
                .filter(|config| config.update_mode.auto_apply_on_exit())
                .map(|config| config.clone());
            if let Some(config) = auto_apply_config
                && let Some(Err(err)) = update_service_for_quit.try_auto_apply_on_exit(&config)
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
            startup_whats_new,
            Some(&timing),
            cli.slideshow,
        );
        timing.mark("window_created");
        cx.activate(true);
    });
}

#[cfg(test)]
mod lazy_prefetch_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn lazy_prefetcher_clear_releases_cached_neighbors_and_stays_lazy() {
        let lazy = LazyAppPrefetcher::new(1024 * 1024);
        assert!(lazy.pool.get().is_none());
        lazy.clear();
        assert!(
            lazy.pool.get().is_none(),
            "clear must not initialize the lazy prefetch pool"
        );

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../rv-image/tests/fixtures/good/png/rgba_3x2.png");
        assert!(fixture.is_file(), "fixture missing: {}", fixture.display());
        lazy.request_neighbors(1, vec![fixture.clone()]);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(pool) = lazy.pool.get()
                && pool.cached_count() == 1
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "prefetch did not populate before timeout"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let pool = lazy.pool.get().expect("pool initialized");
        assert!(pool.cached_bytes() > 0);

        lazy.clear();
        assert_eq!(pool.cached_bytes(), 0);
        assert_eq!(pool.cached_count(), 0);
        assert!(lazy.take_if_ready(&fixture).is_none());
    }
}

#[cfg(test)]
mod cli_profile_persistence_tests {
    use super::*;
    use crate::cli::ProfileOverride;
    use rv_core::{Command, EscAction, InputProfile, NavBoundaryPolicy, ThemePreference};

    fn disk_baseline() -> AppConfig {
        AppConfig {
            input_profile: InputProfile::BandiViewDefault,
            esc_action: EscAction::ExitFullscreenThenApp,
            nav_boundary: NavBoundaryPolicy::StopWithHint,
            theme: ThemePreference::Light,
            ..AppConfig::default()
        }
    }

    fn shared_overrides(baseline: &AppConfig, effective: &AppConfig) -> SharedCliOverrides {
        SharedCliOverrides::new(baseline, effective)
    }

    #[test]
    fn cli_profile_baseline_is_captured_only_when_a_profile_override_is_active() {
        let baseline = disk_baseline();
        assert_eq!(cli_profile_baseline_for(None, &baseline), None);
        assert_eq!(
            cli_profile_baseline_for(Some(ProfileOverride::Classic), &baseline),
            Some(baseline.clone())
        );
        assert_eq!(
            cli_profile_baseline_for(Some(ProfileOverride::Default), &baseline),
            Some(baseline)
        );
    }

    #[test]
    fn cli_profile_override_attaches_pre_override_baseline_to_startup_sessions() {
        let baseline = disk_baseline();
        let effective = apply_profile_override(baseline.clone(), Some(ProfileOverride::Classic));
        let shared = shared_overrides(&baseline, &effective);
        let (session, _effects) = build_session_for_path(None, &effective, false, Some(&shared));
        assert!(session.has_cli_profile_overrides());
        assert_eq!(session.config(), &effective);
        assert_eq!(session.config_for_persistence(), baseline);
    }

    #[test]
    fn cli_profile_override_attaches_baseline_on_startup_error_path() {
        let baseline = disk_baseline();
        let effective = apply_profile_override(baseline.clone(), Some(ProfileOverride::Default));
        let shared = shared_overrides(&baseline, &effective);
        let missing = std::env::temp_dir()
            .join(format!("rv-bl066-missing-startup-{}", std::process::id()))
            .join("image.png");
        let (session, _effects) =
            build_session_for_path(Some(&missing), &effective, false, Some(&shared));
        assert_eq!(session.config(), &effective);
        assert_eq!(session.config_for_persistence(), baseline);
        assert_eq!(session.config().esc_action, EscAction::ExitApp);
    }

    #[test]
    fn sessions_without_cli_profile_override_are_not_masked() {
        let baseline = disk_baseline();
        let (mut session, _effects) = build_session_for_path(None, &baseline, false, None);
        assert!(!session.has_cli_profile_overrides());
        assert_eq!(session.config_for_persistence(), baseline);
        session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
        assert_eq!(
            session.config_for_persistence().input_profile,
            InputProfile::ClassicZoom
        );
    }

    #[test]
    fn explicit_settings_and_theme_saves_survive_the_attached_baseline() {
        let baseline = disk_baseline();
        let effective = apply_profile_override(baseline.clone(), Some(ProfileOverride::Classic));
        let shared = shared_overrides(&baseline, &effective);
        let (mut session, _effects) =
            build_session_for_path(None, &effective, false, Some(&shared));
        session.dispatch(Command::SetTheme(ThemePreference::Dark));
        // Choosing the value that equals the CLI override still counts as an explicit choice.
        session.dispatch(Command::SetInputProfile(InputProfile::ClassicZoom));
        let persisted = session.config_for_persistence();
        assert_eq!(persisted.theme, ThemePreference::Dark);
        assert_eq!(persisted.input_profile, InputProfile::ClassicZoom);
        assert_eq!(persisted.esc_action, baseline.esc_action);
        assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
        assert!(session.has_cli_profile_overrides());
    }

    #[test]
    fn new_window_inherits_explicit_profile_choice_and_remaining_cli_masks() {
        let baseline = disk_baseline();
        let effective = apply_profile_override(baseline.clone(), Some(ProfileOverride::Classic));
        let shared_config = Arc::new(SharedWindowConfig::new(
            effective.clone(),
            Some(shared_overrides(&baseline, &effective)),
        ));
        let first_snapshot = shared_config.snapshot();
        let (mut first, _effects) = build_session_for_path(
            None,
            &first_snapshot.config,
            false,
            first_snapshot.cli_profile_overrides.as_ref(),
        );
        first.dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault));
        shared_config.record_persisted(&first.config_for_persistence());

        let second_snapshot = shared_config.snapshot();
        let (mut second, _effects) = build_session_for_path(
            None,
            &second_snapshot.config,
            false,
            second_snapshot.cli_profile_overrides.as_ref(),
        );
        assert_eq!(
            second.config().input_profile,
            InputProfile::BandiViewDefault
        );
        assert_eq!(second.config().esc_action, EscAction::ExitFullscreenOnly);
        assert_eq!(second.config().nav_boundary, NavBoundaryPolicy::Wrap);
        assert!(second.has_cli_profile_overrides());

        second.dispatch(Command::SetTheme(ThemePreference::Dark));
        let persisted = second.config_for_persistence();
        assert_eq!(persisted.input_profile, InputProfile::BandiViewDefault);
        assert_eq!(persisted.esc_action, baseline.esc_action);
        assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
        assert_eq!(persisted.theme, ThemePreference::Dark);
        shared_config.record_persisted(&persisted);

        let third_snapshot = shared_config.snapshot();
        assert_eq!(
            third_snapshot.config.input_profile,
            InputProfile::BandiViewDefault
        );
        assert_eq!(
            third_snapshot.config.esc_action,
            EscAction::ExitFullscreenOnly
        );
        assert_eq!(third_snapshot.config.nav_boundary, NavBoundaryPolicy::Wrap);
        assert_eq!(third_snapshot.config.theme, ThemePreference::Dark);
    }
}
