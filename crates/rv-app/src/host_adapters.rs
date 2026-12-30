// SPDX-License-Identifier: GPL-3.0-only
//! rv-app adapters implementing the deep seams declared by `rv-ui`:
//! `HostPlatform`, `UpdateService`, and `MediaPipelinePorts` assembly.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::{App, Window};
use rv_codec_host::CodecHostClient;
use rv_core::ArchiveSessionBackend;
use rv_core::ports::{AnimationOpener, ImageDecoder, MetadataExtractor};
use rv_core::{
    AppConfig, ArchiveEntryId, ArchiveFormat, ArchiveListing, ArchivePassword, BookmarkEntry,
    ColorInfo, ColorManagementMode, DecodedImage, DeleteFileError, DeleteMode, DocumentList,
    DocumentRef, ImageError, LocalizedReleaseNotes, UpdateCheckOutcome, UpdateInfo, UpdateNotes,
};
use rv_ui::shell::{
    ArchiveServicePort, ExternalToolStatus, HostPlatform, MediaPipelinePorts, MoveFileFailure,
    NeighborPrefetcher, ThumbnailProvider, UpdateDownloadHandle, UpdateService,
};
use serde::Deserialize;

/// Update-check callback consumed by [`AppUpdateService`].
pub type UpdateCheck = Arc<dyn Fn(&AppConfig, bool) -> UpdateCheckOutcome + Send + Sync>;
/// Verified-download starter consumed by [`AppUpdateService`].
pub type UpdateDownloadStarter =
    Arc<dyn Fn(&AppConfig, &UpdateInfo) -> Result<UpdateDownloadHandle, String> + Send + Sync>;
/// Update-applier callback consumed by [`AppUpdateService`].
pub type UpdateApplier = Arc<dyn Fn(&AppConfig, &UpdateInfo) -> Result<bool, String> + Send + Sync>;
/// App-restart callback consumed by [`AppUpdateService`].
pub type AppRestarter = Arc<dyn Fn(&AppConfig) -> Result<bool, String> + Send + Sync>;
/// Configuration persistence callback consumed by [`AppHostPlatform`].
pub type ConfigPersister = Arc<dyn Fn(&AppConfig) + Send + Sync>;
/// Bookmark persistence callback consumed by [`AppHostPlatform`].
pub type BookmarksPersister = Arc<dyn Fn(&[BookmarkEntry]) + Send + Sync>;
/// Logs-directory opener consumed by [`AppHostPlatform`].
pub type LogsDirOpener = Arc<dyn Fn() + Send + Sync>;
/// Window spawner consumed by [`AppHostPlatform`].
pub type WindowSpawner = Box<dyn Fn(Option<PathBuf>, &mut App) + Send + Sync>;

/// Compile-time embedded release notes so What's New works fully offline.
pub const EMBEDDED_RELEASE_NOTES_JSON: &str = include_str!("../../../release-notes/v0.5.0.json");

#[derive(Debug, Clone, Default, Deserialize)]
struct LocalizedNotesDto {
    #[serde(default)]
    added: Vec<String>,
    #[serde(default)]
    changed: Vec<String>,
    #[serde(default)]
    fixed: Vec<String>,
}

impl LocalizedNotesDto {
    fn into_domain(self) -> LocalizedReleaseNotes {
        fn clean(entries: Vec<String>) -> Vec<String> {
            entries
                .into_iter()
                .map(|entry| entry.trim().to_owned())
                .filter(|entry| !entry.is_empty())
                .collect()
        }
        LocalizedReleaseNotes {
            added: clean(self.added),
            changed: clean(self.changed),
            fixed: clean(self.fixed),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct UpdateNotesDto {
    version: String,
    #[serde(default)]
    published_at: String,
    en: LocalizedNotesDto,
    #[serde(rename = "zh-CN")]
    zh_cn: LocalizedNotesDto,
}

/// Parses a `release-notes/vX.Y.Z.json` payload into domain notes.
pub fn parse_update_notes_json(raw: &str) -> Result<UpdateNotes, String> {
    let dto: UpdateNotesDto =
        serde_json::from_str(raw).map_err(|err| format!("invalid release notes JSON: {err}"))?;
    let version = dto.version.trim().to_owned();
    if version.is_empty() {
        return Err("release notes version must not be empty".to_owned());
    }
    let en = dto.en.into_domain();
    let zh_cn = dto.zh_cn.into_domain();
    if en.is_empty() || zh_cn.is_empty() {
        return Err("release notes must include non-empty en and zh-CN entries".to_owned());
    }
    Ok(UpdateNotes {
        version,
        published_at: dto.published_at.trim().to_owned(),
        en,
        zh_cn,
    })
}

/// Returns the offline-embedded bilingual release notes for the current product version.
pub fn embedded_release_notes() -> Option<UpdateNotes> {
    static NOTES: OnceLock<Option<UpdateNotes>> = OnceLock::new();
    NOTES
        .get_or_init(|| parse_update_notes_json(EMBEDDED_RELEASE_NOTES_JSON).ok())
        .clone()
}

/// One-shot latch shared by the shell and app-quit hook for `AutoApplyOnExit`.
#[derive(Debug, Default)]
struct ExitAutoApplyGate {
    attempted: AtomicBool,
}

impl ExitAutoApplyGate {
    fn new() -> Self {
        Self::default()
    }

    fn try_claim(&self) -> bool {
        self.attempted
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
}

/// Claims the exit auto-apply gate only when a ready update exists, consumes it, and runs `apply`
/// at most once. A missing or poisoned ready slot leaves the gate unclaimed.
fn attempt_exit_auto_apply(
    gate: &ExitAutoApplyGate,
    ready_update: &Mutex<Option<UpdateInfo>>,
    apply: impl FnOnce(&UpdateInfo) -> Result<bool, String>,
) -> Option<(UpdateInfo, Result<bool, String>)> {
    let info = {
        let mut guard = ready_update.lock().ok()?;
        guard.as_ref()?;
        if !gate.try_claim() {
            return None;
        }
        guard.take()?
    };
    let result = apply(&info);
    Some((info, result))
}

/// Construction dependencies for [`AppUpdateService`].
pub struct UpdateServiceDeps {
    pub check_updates: UpdateCheck,
    pub start_download: Option<UpdateDownloadStarter>,
    pub apply_update: Option<UpdateApplier>,
    pub restart_app: Option<AppRestarter>,
    pub can_auto_apply_on_exit: bool,
    pub initial_update_rx: Option<Receiver<UpdateCheckOutcome>>,
}

/// rv-app adapter owning the verified-update slot and exit auto-apply gate.
pub struct AppUpdateService {
    check_updates: UpdateCheck,
    start_download: Option<UpdateDownloadStarter>,
    apply_update: Option<UpdateApplier>,
    restart_app: Option<AppRestarter>,
    auto_apply_on_exit_allowed: bool,
    ready_update: Mutex<Option<UpdateInfo>>,
    exit_auto_apply_gate: ExitAutoApplyGate,
    initial_update_rx: Mutex<Option<Receiver<UpdateCheckOutcome>>>,
}

impl AppUpdateService {
    /// Build the updater adapter from composition-root callbacks.
    pub fn new(deps: UpdateServiceDeps) -> Self {
        Self {
            check_updates: deps.check_updates,
            start_download: deps.start_download,
            apply_update: deps.apply_update,
            restart_app: deps.restart_app,
            auto_apply_on_exit_allowed: deps.can_auto_apply_on_exit,
            ready_update: Mutex::new(None),
            exit_auto_apply_gate: ExitAutoApplyGate::new(),
            initial_update_rx: Mutex::new(deps.initial_update_rx),
        }
    }
}

impl UpdateService for AppUpdateService {
    fn check_updates(&self, config: &AppConfig, manual: bool) -> UpdateCheckOutcome {
        (self.check_updates)(config, manual)
    }

    fn start_download(
        &self,
        config: &AppConfig,
        info: &UpdateInfo,
    ) -> Result<UpdateDownloadHandle, String> {
        match &self.start_download {
            Some(start) => start(config, info),
            None => Err("Update downloader is not available.".to_owned()),
        }
    }

    fn can_start_download(&self) -> bool {
        self.start_download.is_some()
    }

    fn apply_update(&self, config: &AppConfig, info: &UpdateInfo) -> Result<bool, String> {
        match &self.apply_update {
            Some(apply) => apply(config, info),
            None => Err("Update installer is not available.".to_owned()),
        }
    }

    fn restart_app(&self, config: &AppConfig) -> Result<bool, String> {
        match &self.restart_app {
            Some(restart) => restart(config),
            None => Ok(false),
        }
    }

    fn can_auto_apply_on_exit(&self) -> bool {
        self.auto_apply_on_exit_allowed
    }

    fn try_auto_apply_on_exit(&self, config: &AppConfig) -> Option<Result<bool, String>> {
        if !self.auto_apply_on_exit_allowed || !config.update_mode.auto_apply_on_exit() {
            return None;
        }
        let apply = |info: &UpdateInfo| match &self.apply_update {
            Some(apply) => apply(config, info),
            None => Err("Update installer is not available.".to_owned()),
        };
        let (info, result) =
            attempt_exit_auto_apply(&self.exit_auto_apply_gate, &self.ready_update, apply)?;
        match result {
            Ok(true) => Some(Ok(true)),
            other => {
                self.set_verified_update(Some(info));
                Some(other)
            }
        }
    }

    fn set_verified_update(&self, info: Option<UpdateInfo>) {
        if let Ok(mut slot) = self.ready_update.lock() {
            *slot = info;
        }
    }

    fn take_initial_check_rx(&self) -> Option<Receiver<UpdateCheckOutcome>> {
        self.initial_update_rx.lock().ok()?.take()
    }
}

/// OS/persistence adapter for the rv-ui `HostPlatform` seam.
pub struct AppHostPlatform {
    persist_config: ConfigPersister,
    persist_bookmarks: BookmarksPersister,
    open_logs_dir: LogsDirOpener,
    logs_dir: PathBuf,
    is_portable: bool,
    raw_client: CodecHostClient,
    spawn_window: OnceLock<WindowSpawner>,
    monitor_icc_probe: MonitorIccProbeFn,
}

/// Callback returning the active monitor ICC snapshot for diagnostics.
pub type MonitorIccProbeFn =
    Arc<dyn Fn() -> rv_app::platform::display_icc::MonitorIccProfile + Send + Sync>;

impl AppHostPlatform {
    /// Build the host platform from app-level persistence/log-directory callbacks.
    pub fn new(
        persist_config: ConfigPersister,
        persist_bookmarks: BookmarksPersister,
        open_logs_dir: LogsDirOpener,
        logs_dir: PathBuf,
        is_portable: bool,
    ) -> Self {
        let default_monitor_cache = Arc::new(rv_app::platform::display_icc::MonitorIccCache::new());
        Self {
            persist_config,
            persist_bookmarks,
            open_logs_dir,
            logs_dir,
            is_portable,
            raw_client: CodecHostClient::default(),
            spawn_window: OnceLock::new(),
            monitor_icc_probe: Arc::new(move || default_monitor_cache.current()),
        }
    }

    /// Override the active monitor ICC probe (used by deterministic diagnostics tests).
    /// Also usable in production to share one cached probe across host and thumbnail paths.
    #[must_use]
    pub fn with_monitor_icc_probe(mut self, probe: MonitorIccProbeFn) -> Self {
        self.monitor_icc_probe = probe;
        self
    }

    /// Share one cached active-monitor ICC source between host presentation and thumbnails.
    #[must_use]
    pub fn with_monitor_icc_cache(
        self,
        cache: Arc<rv_app::platform::display_icc::MonitorIccCache>,
    ) -> Self {
        self.with_monitor_icc_probe(Arc::new(move || cache.current()))
    }

    /// Override the [`CodecHostClient`] used when probing LibRaw status for diagnostics.
    #[cfg(test)]
    #[must_use]
    pub fn with_raw_client(mut self, raw_client: CodecHostClient) -> Self {
        self.raw_client = raw_client;
        self
    }

    /// Register the window-spawning callback once the runtime exists.
    pub fn set_spawn_window(&self, spawn: WindowSpawner) {
        let _ = self.spawn_window.set(spawn);
    }
}

impl HostPlatform for AppHostPlatform {
    fn persist_config(&self, config: &AppConfig) {
        (self.persist_config)(config);
    }

    fn persist_bookmarks(&self, bookmarks: &[BookmarkEntry]) {
        (self.persist_bookmarks)(bookmarks);
    }

    fn monitor_icc_profile(&self) -> Option<Arc<[u8]>> {
        let profile = (self.monitor_icc_probe)();
        if profile.available() {
            profile.profile_bytes()
        } else {
            None
        }
    }

    fn apply_color_management_rgba8(
        &self,
        pixels: &mut [u8],
        color: &ColorInfo,
        mode: ColorManagementMode,
        monitor_icc: Option<&[u8]>,
    ) {
        let _ = rv_image::color::apply_color_management_rgba8(pixels, color, mode, monitor_icc);
    }

    fn delete_file(&self, path: &Path, mode: DeleteMode) -> Result<(), DeleteFileError> {
        rv_app::platform::delete::delete_file(path, mode)
    }

    fn copy_file(&self, src: &Path, dest_dir: &Path) -> std::io::Result<PathBuf> {
        rv_app::platform::shell_ops::copy_file_to_dir(src, dest_dir)
    }

    fn move_file(&self, src: &Path, dest_dir: &Path) -> Result<PathBuf, MoveFileFailure> {
        rv_app::platform::shell_ops::move_file_without_overwrite(src, dest_dir).map_err(|err| {
            match err {
                rv_app::platform::shell_ops::MoveFileError::TargetExists(path) => {
                    MoveFileFailure::TargetExists(path)
                }
                other => MoveFileFailure::Failed(other.to_string()),
            }
        })
    }

    fn find_sibling_folder(&self, path: &Path, next: bool) -> Option<PathBuf> {
        rv_app::platform::shell_ops::find_sibling_image_folder(path, next)
    }

    fn open_logs_dir(&self) {
        (self.open_logs_dir)();
    }

    fn reveal_in_file_manager(&self, path: &Path) {
        rv_app::platform::shell_ops::reveal_in_file_manager(path);
    }

    fn open_external_target(&self, target: &str) {
        rv_app::platform::shell_ops::open_external_target(target);
    }

    fn open_directory(&self, path: &Path) {
        rv_app::platform::shell_ops::open_directory_in_os(path);
    }

    fn copy_image_to_clipboard(&self, width: u32, height: u32, rgba8: &[u8]) -> Result<(), String> {
        rv_app::platform::clipboard::copy_image_to_clipboard(width, height, rgba8)
            .map_err(|err| err.to_string())
    }

    fn rename_file(&self, src: &Path, new_name: &str) -> Result<PathBuf, String> {
        rv_app::platform::shell_ops::rename_file(src, new_name).map_err(|err| err.to_string())
    }

    fn launch_external_editor(&self, editor: &Path, image_path: &Path) -> Result<(), String> {
        rv_app::platform::shell_ops::launch_external_editor(editor, image_path)
            .map_err(|err| err.to_string())
    }

    fn save_image_rgba8(
        &self,
        path: &Path,
        width: u32,
        height: u32,
        rgba8: &[u8],
    ) -> Result<(), String> {
        rv_image::encode::save_rgba8_atomic(path, width, height, rgba8)
            .map_err(|err| err.to_string())
    }

    fn set_always_on_top(&self, _window: &mut Window, on_top: bool) {
        #[cfg(target_os = "windows")]
        crate::win32_window::set_always_on_top(on_top);
        #[cfg(not(target_os = "windows"))]
        let _ = on_top;
    }

    fn toggle_maximize(&self, window: &mut Window) {
        #[cfg(target_os = "windows")]
        crate::win32_window::toggle_maximize(window.is_maximized());
        #[cfg(not(target_os = "windows"))]
        window.zoom_window();
    }

    fn spawn_window(&self, path: Option<PathBuf>, cx: &mut App) {
        if let Some(spawn) = self.spawn_window.get() {
            spawn(path, cx);
        }
    }

    fn export_diagnostics_bundle(
        &self,
        config: &AppConfig,
        gpu_backend: &str,
    ) -> Result<PathBuf, String> {
        let libraw_status = rv_app::platform::raw_host::probe_libraw_status(&self.raw_client);
        let backend = if gpu_backend.trim().is_empty() {
            "unknown".to_owned()
        } else {
            gpu_backend.to_owned()
        };
        let req = rv_app::logging::diagnostics::DiagnosticsExportRequest {
            logs_dir: self.logs_dir.clone(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            os_arch: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
            is_portable: self.is_portable,
            gpu_backend: backend,
            libraw_status,
            config: config.clone(),
            monitor_icc: (self.monitor_icc_probe)(),
        };
        rv_app::logging::diagnostics::export_sanitized_diagnostics_zip(&req)
    }
}

/// Build the real archive runtime service configured from `config`.
pub fn build_archive_service(config: &AppConfig) -> Arc<rv_app::archive_service::ArchiveService> {
    Arc::new(rv_app::archive_service::ArchiveService::new(
        rv_app::archive_service::ArchiveServiceConfig {
            external_tool_path: config.external_archive_tool_path.clone(),
            ..Default::default()
        },
    ))
}

/// Assemble the media pipeline ports used by `rv-ui` from rv-app backends.
pub fn media_pipeline_ports(
    decoder: Arc<dyn ImageDecoder>,
    prefetch_pool: Option<Arc<dyn NeighborPrefetcher>>,
    thumbnail_pool: Option<Arc<dyn ThumbnailProvider>>,
    metadata_extractor: Option<Arc<dyn MetadataExtractor>>,
    animation_opener: Option<Arc<dyn AnimationOpener>>,
    archive: Option<Arc<dyn ArchiveServicePort>>,
) -> MediaPipelinePorts {
    MediaPipelinePorts {
        decoder,
        transformer: rv_image::transform_rgba8,
        prefetch_pool,
        thumbnail_pool,
        metadata_extractor,
        animation_opener,
        archive,
    }
}

/// `rv-app` adapter for the `rv-ui` [`ArchiveServicePort`].
pub struct AppArchiveServicePort {
    service: Arc<rv_app::archive_service::ArchiveService>,
}

impl AppArchiveServicePort {
    pub fn new(service: Arc<rv_app::archive_service::ArchiveService>) -> Self {
        Self { service }
    }
}

impl ArchiveServicePort for AppArchiveServicePort {
    fn list_archive(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<ArchiveListing, ImageError> {
        self.service.list_archive(
            archive_path,
            format,
            nested_chain,
            passwords,
            &rv_core::ArchiveLimits::default(),
            cancel,
        )
    }

    fn decode_member(
        &self,
        doc: &DocumentRef,
        passwords: &[ArchivePassword],
        cancel: &AtomicBool,
    ) -> Result<DecodedImage, ImageError> {
        self.service.decode_archive_member(doc, passwords, cancel)
    }

    fn update_external_tool_path(&self, path: Option<PathBuf>) {
        self.service.set_external_tool_path(path);
    }

    fn probe_external_tool(&self) -> Result<ExternalToolStatus, ImageError> {
        let info = self.service.probe_external_rar_tool()?;
        Ok(ExternalToolStatus {
            flavor: format!("{:?}", info.flavor),
            version: format!("{}.{:02}", info.version.0, info.version.1),
            path: info.path,
        })
    }

    fn open_archive_list(
        &self,
        archive_path: &Path,
        format: ArchiveFormat,
        nested_chain: &[ArchiveEntryId],
        passwords: &[ArchivePassword],
        config: &AppConfig,
        cancel: &AtomicBool,
    ) -> Result<DocumentList, ImageError> {
        let outcome = self.service.list_archive_docs_with_config(
            archive_path,
            format,
            nested_chain,
            passwords,
            cancel,
            config,
        )?;
        Ok(DocumentList::from_documents(outcome.documents, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    use rv_core::{UpdateChannel, UpdateCheckOutcome, UpdateMode, UpdateState};
    use rv_ui::shell::UpdateService;

    fn test_update_info() -> UpdateInfo {
        UpdateInfo {
            version: "0.1.4".to_owned(),
            channel: UpdateChannel::Stable,
            release_notes_url: "https://example.invalid/releases/v0.1.4".to_owned(),
            assets: std::collections::BTreeMap::new(),
            notes: None,
        }
    }

    fn idle_checker() -> UpdateCheck {
        Arc::new(|_cfg: &AppConfig, _manual: bool| UpdateCheckOutcome {
            state: UpdateState::Idle,
            attempted: false,
            checked_at_unix_secs: 0,
            next_check_at_unix_secs: 0,
            failed: false,
            next_fail_count: 0,
            next_backoff_until_unix_secs: 0,
        })
    }

    #[test]
    fn embedded_release_notes_parse_both_locales_and_reject_malformed_payloads() {
        let notes = embedded_release_notes().expect("embedded release notes must parse");
        assert_eq!(notes.version, "0.5.0");
        assert!(!notes.en.is_empty());
        assert!(!notes.zh_cn.is_empty());
        assert!(!notes.localized("zh-CN").added.is_empty());
        assert!(!notes.localized("en").added.is_empty());
        assert!(!notes.localized("zh-CN").changed.is_empty());
        assert!(!notes.localized("en").changed.is_empty());
        assert!(!notes.localized("zh-CN").fixed.is_empty());
        assert!(!notes.localized("en").fixed.is_empty());

        assert!(parse_update_notes_json("not json").is_err());
        assert!(
            parse_update_notes_json(
                r#"{"version":"","en":{"added":["a"]},"zh-CN":{"added":["b"]}}"#
            )
            .is_err()
        );
        assert!(
            parse_update_notes_json(
                r#"{"version":"0.1.2","en":{"added":["a"]},"zh-CN":{"added":[]}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn exit_auto_apply_does_not_claim_gate_when_ready_update_is_none() {
        let gate = ExitAutoApplyGate::new();
        let ready = Mutex::new(None);
        let mut calls = 0;

        let first = attempt_exit_auto_apply(&gate, &ready, |_| {
            calls += 1;
            Ok(true)
        });
        assert!(first.is_none());

        *ready.lock().expect("ready update lock") = Some(test_update_info());
        let (info, result) = attempt_exit_auto_apply(&gate, &ready, |_| {
            calls += 1;
            Ok(true)
        })
        .expect("gate must remain unclaimed while the ready slot is None");
        assert_eq!(info.version, "0.1.4");
        assert_eq!(result, Ok(true));
        assert_eq!(calls, 1);

        let third = attempt_exit_auto_apply(&gate, &ready, |_| {
            calls += 1;
            Ok(true)
        });
        assert!(
            third.is_none(),
            "gate is consumed after one successful claim"
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn exit_auto_apply_does_not_claim_gate_when_ready_update_is_poisoned() {
        let gate = ExitAutoApplyGate::new();
        let ready = Mutex::new(Some(test_update_info()));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = ready.lock().expect("ready update lock");
            panic!("simulate poisoned ready update slot");
        }));

        let result = attempt_exit_auto_apply(&gate, &ready, |_| Ok(true));
        assert!(result.is_none());
        assert!(
            gate.try_claim(),
            "poisoned ready update slot must not consume exit gate"
        );
    }

    #[test]
    fn exit_auto_apply_gate_blocks_quit_hook_retry_after_false_or_error() {
        for outcome in [Ok(false), Err("installer failed".to_owned())] {
            let gate = ExitAutoApplyGate::new();
            let ready = Mutex::new(Some(test_update_info()));
            let calls = AtomicUsize::new(0);

            let (info, result) = attempt_exit_auto_apply(&gate, &ready, |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                outcome.clone()
            })
            .expect("first ExitApp attempt must be allowed");
            assert_eq!(result, outcome);
            if result != Ok(true) {
                *ready.lock().expect("ready update slot") = Some(info);
            }

            let second = attempt_exit_auto_apply(&gate, &ready, |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(true)
            });
            assert!(
                second.is_none(),
                "quit hook must not retry the same exit cycle"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 1);
        }
    }

    #[test]
    fn update_service_adapter_encapsulates_ready_slot_and_exit_gate() {
        let apply_calls = Arc::new(AtomicUsize::new(0));
        let calls = Arc::clone(&apply_calls);
        let service = AppUpdateService::new(UpdateServiceDeps {
            check_updates: idle_checker(),
            start_download: None,
            apply_update: Some(Arc::new(move |_cfg: &AppConfig, _info: &UpdateInfo| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(true)
            })),
            restart_app: None,
            can_auto_apply_on_exit: true,
            initial_update_rx: None,
        });
        let config = AppConfig {
            update_mode: UpdateMode::AutoApplyOnExit,
            ..AppConfig::default()
        };
        assert!(service.can_auto_apply_on_exit());
        service.set_verified_update(Some(test_update_info()));

        let first = service
            .try_auto_apply_on_exit(&config)
            .expect("ready update should be attempted on exit");
        assert_eq!(first, Ok(true));
        assert_eq!(apply_calls.load(Ordering::SeqCst), 1);

        let second = service.try_auto_apply_on_exit(&config);
        assert!(
            second.is_none(),
            "exit auto-apply gate must stay one-shot inside the adapter"
        );
        assert_eq!(apply_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn update_service_adapter_restores_ready_update_on_apply_failure() {
        let service = AppUpdateService::new(UpdateServiceDeps {
            check_updates: idle_checker(),
            start_download: None,
            apply_update: Some(Arc::new(|_cfg: &AppConfig, _info: &UpdateInfo| {
                Err("installer failed".to_owned())
            })),
            restart_app: None,
            can_auto_apply_on_exit: true,
            initial_update_rx: None,
        });
        let config = AppConfig {
            update_mode: UpdateMode::AutoApplyOnExit,
            ..AppConfig::default()
        };
        service.set_verified_update(Some(test_update_info()));
        let first = service
            .try_auto_apply_on_exit(&config)
            .expect("first exit attempt claims the gate");
        assert_eq!(first, Err("installer failed".to_owned()));
        assert!(
            service
                .ready_update
                .lock()
                .expect("ready slot")
                .as_ref()
                .is_some_and(|info| info.version == "0.1.4"),
            "failed apply must keep the verified update staged for the next exit cycle"
        );
        assert!(service.try_auto_apply_on_exit(&config).is_none());
    }

    #[test]
    fn update_service_adapter_reports_unavailable_installer_and_auto_mode_gate() {
        let service = AppUpdateService::new(UpdateServiceDeps {
            check_updates: idle_checker(),
            start_download: None,
            apply_update: None,
            restart_app: None,
            can_auto_apply_on_exit: false,
            initial_update_rx: None,
        });
        let cfg = AppConfig::default();
        let info = test_update_info();
        assert!(!service.can_start_download());
        assert_eq!(
            service.start_download(&cfg, &info).err().as_deref(),
            Some("Update downloader is not available.")
        );
        assert_eq!(
            service.apply_update(&cfg, &info),
            Err("Update installer is not available.".to_owned())
        );
        assert_eq!(service.restart_app(&cfg), Ok(false));
        assert!(!service.can_auto_apply_on_exit());
        let auto_cfg = AppConfig {
            update_mode: UpdateMode::AutoApplyOnExit,
            ..AppConfig::default()
        };
        service.set_verified_update(Some(info));
        assert!(service.try_auto_apply_on_exit(&auto_cfg).is_none());
    }

    #[test]
    fn update_service_adapter_hands_initial_check_receiver_over_once_and_delegates_checks() {
        let (tx, rx) = mpsc::channel();
        let seen_calls = Arc::new(AtomicUsize::new(0));
        let calls = Arc::clone(&seen_calls);
        let service = AppUpdateService::new(UpdateServiceDeps {
            check_updates: Arc::new(move |_cfg: &AppConfig, manual: bool| {
                calls.fetch_add(1, Ordering::SeqCst);
                UpdateCheckOutcome {
                    state: UpdateState::Idle,
                    attempted: manual,
                    checked_at_unix_secs: 7,
                    next_check_at_unix_secs: 0,
                    failed: false,
                    next_fail_count: 0,
                    next_backoff_until_unix_secs: 0,
                }
            }),
            start_download: None,
            apply_update: None,
            restart_app: None,
            can_auto_apply_on_exit: false,
            initial_update_rx: Some(rx),
        });
        let taken = service.take_initial_check_rx();
        assert!(taken.is_some());
        assert!(service.take_initial_check_rx().is_none());
        tx.send(UpdateCheckOutcome {
            state: UpdateState::Idle,
            attempted: false,
            checked_at_unix_secs: 7,
            next_check_at_unix_secs: 0,
            failed: false,
            next_fail_count: 0,
            next_backoff_until_unix_secs: 0,
        })
        .expect("send initial outcome");
        let outcome = service.check_updates(&AppConfig::default(), true);
        assert!(outcome.attempted);
        assert_eq!(outcome.checked_at_unix_secs, 7);
        assert_eq!(seen_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn host_platform_export_diagnostics_bundle_writes_sanitized_zip() {
        use std::io::Read;
        use std::time::{SystemTime, UNIX_EPOCH};
        use zip::ZipArchive;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let logs_dir =
            std::env::temp_dir().join(format!("rv_host_diag_test_{}_{nanos}", std::process::id()));
        let icc_dir = logs_dir.join("SecretMonitorCalibration");
        std::fs::create_dir_all(&icc_dir).unwrap_or_else(|error| panic!("create icc dir: {error}"));
        let icc_path = icc_dir.join("private_monitor.icc");
        let icc_bytes = moxcms::ColorProfile::new_display_p3()
            .encode()
            .unwrap_or_else(|error| panic!("encode P3 ICC: {error}"));
        std::fs::write(&icc_path, icc_bytes).unwrap_or_else(|error| panic!("write ICC: {error}"));
        let probe_path = icc_path;
        let host = AppHostPlatform::new(
            Arc::new(|_| {}),
            Arc::new(|_| {}),
            Arc::new(|| {}),
            logs_dir.clone(),
            true,
        )
        .with_monitor_icc_probe(Arc::new(move || {
            rv_app::platform::display_icc::MonitorIccProfile::load_file(&probe_path)
        }))
        .with_raw_client(CodecHostClient::new(rv_codec_host::CodecHostConfig {
            host_binary: Some(logs_dir.join("missing-host.exe")),
            ..rv_codec_host::CodecHostConfig::default()
        }));

        let cfg = AppConfig {
            color_management_mode: rv_core::ColorManagementMode::Monitor,
            image_filter: rv_core::ImageFilterKind::Soften,
            tone_map_operator: rv_core::ToneMapOperator::Reinhard,
            photo_folders: vec![PathBuf::from("C:\\SecretAlbum\\Private")],
            ..AppConfig::default()
        };
        let zip_path = match host.export_diagnostics_bundle(&cfg, "Vulkan") {
            Ok(path) => path,
            Err(err) => panic!("export_diagnostics_bundle failed: {err}"),
        };
        assert!(zip_path.is_file());

        let Ok(file) = std::fs::File::open(&zip_path) else {
            panic!("failed to open generated diagnostics zip");
        };
        let Ok(mut archive) = ZipArchive::new(file) else {
            panic!("generated diagnostics zip is invalid");
        };
        let mut summary = String::new();
        if let Ok(mut entry) = archive.by_name("summary.txt") {
            let _ = entry.read_to_string(&mut summary);
        }
        assert!(summary.contains("Vulkan"), "{summary}");
        assert!(summary.contains("LibRaw Status: unavailable"), "{summary}");
        assert!(summary.contains("Mode: portable"), "{summary}");
        assert!(
            summary.contains("Color Management Mode: monitor"),
            "{summary}"
        );
        assert!(summary.contains("Image Filter: soften"), "{summary}");
        assert!(summary.contains("Tone Map Operator: reinhard"), "{summary}");
        assert!(summary.contains("Monitor ICC: available"), "{summary}");
        assert!(summary.contains("<redacted>.icc"), "{summary}");
        assert!(!summary.contains("SecretMonitorCalibration"), "{summary}");
        assert!(!summary.contains("private_monitor"), "{summary}");
        assert!(!summary.contains("SecretAlbum"), "{summary}");

        let _ = std::fs::remove_dir_all(&logs_dir);
    }

    #[test]
    fn host_platform_save_image_rgba8_writes_atomically_through_rv_image() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("rv_host_save_test_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap_or_else(|err| panic!("create dir: {err}"));
        let host = AppHostPlatform::new(
            Arc::new(|_| {}),
            Arc::new(|_| {}),
            Arc::new(|| {}),
            dir.join("logs"),
            false,
        );
        let path = dir.join("visible.png");
        let pixels = [255_u8, 0, 0, 255, 0, 255, 0, 255];
        HostPlatform::save_image_rgba8(&host, &path, 2, 1, &pixels)
            .unwrap_or_else(|err| panic!("save image: {err}"));
        assert!(path.is_file());
        let decoded =
            rv_image::decode_path(&path).unwrap_or_else(|err| panic!("decode saved: {err}"));
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(decoded.as_rgba8(), Some(pixels.as_slice()));

        let unsupported = dir.join("visible.unsupported");
        assert!(HostPlatform::save_image_rgba8(&host, &unsupported, 2, 1, &pixels).is_err());
        assert!(!unsupported.exists(), "failed save must not create a file");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
