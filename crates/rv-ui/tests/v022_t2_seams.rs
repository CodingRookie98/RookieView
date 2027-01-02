// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.2 T-2 contracts: ShellConfig 3 seam traits/bundles, ViewerShell grouping,
//! and rv-ui clean-room gates (#![forbid(unsafe_code)], zero serde dependency).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rv_core::ports::{AnimationOpener, MetadataExtractor};
use rv_core::{
    AppConfig, BookmarkEntry, DecodedImage, DeleteFileError, DeleteMode, FormatKind, ImageDecoder,
    ImageError, UpdateDownloadProgress, UpdateNotes, UpdateState,
};
use rv_ui::dialogs::localized_note_groups;
use rv_ui::i18n::Translator;
use rv_ui::shell::{
    HostPlatform, MediaPipelinePorts, NoopHostPlatform, NoopTelemetry, ShellConfig, ShellTelemetry,
    UpdateService,
};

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

fn struct_block<'a>(source: &'a str, header: &str) -> &'a str {
    let start = source
        .find(header)
        .unwrap_or_else(|| panic!("missing contract item: {header}"));
    let rest = &source[start + header.len()..];
    let end = rest
        .find("\n}")
        .unwrap_or_else(|| panic!("unterminated contract item: {header}"));
    &rest[..end]
}

fn struct_fields(block: &str) -> Vec<String> {
    block
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let rest = trimmed.strip_prefix("pub ").unwrap_or(trimmed);
            let (name, _) = rest.split_once(':')?;
            let name = name.trim();
            if name.is_empty() || name.contains(' ') || name.contains('/') {
                return None;
            }
            Some(name.to_owned())
        })
        .collect()
}

fn trait_methods(block: &str) -> Vec<String> {
    block
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            let rest = trimmed.strip_prefix("fn ")?;
            let (name, _) = rest.split_once('(')?;
            Some(name.trim().to_owned())
        })
        .collect()
}

fn assert_has_all(actual: &[String], expected: &[&str], label: &str) {
    for name in expected {
        assert!(
            actual.iter().any(|candidate| candidate == name),
            "{label} missing required item `{name}`; found {actual:?}"
        );
    }
}

#[test]
fn shell_config_has_at_most_twelve_fields_and_exposes_three_deep_seams() {
    let types_src = include_str!("../src/shell_effects_types.rs");
    let shell_src = include_str!("../src/shell.rs");
    let effects_src = include_str!("../src/shell_effects.rs");
    let all_sources = format!("{types_src}\n{shell_src}\n{effects_src}");

    let config_fields = struct_fields(struct_block(types_src, "pub struct ShellConfig {"));
    assert!(
        !config_fields.is_empty(),
        "ShellConfig must declare named fields"
    );
    assert!(
        config_fields.len() <= 12,
        "ShellConfig must expose at most 12 fields, found {}: {config_fields:?}",
        config_fields.len()
    );
    assert_has_all(
        &config_fields,
        &["media", "host", "update_service"],
        "ShellConfig",
    );

    let media_fields = struct_fields(struct_block(types_src, "pub struct MediaPipelinePorts {"));
    assert_has_all(
        &media_fields,
        &[
            "decoder",
            "transformer",
            "prefetch_pool",
            "thumbnail_pool",
            "metadata_extractor",
            "animation_opener",
        ],
        "MediaPipelinePorts",
    );

    let host_methods = trait_methods(struct_block(types_src, "pub trait HostPlatform"));
    assert_has_all(
        &host_methods,
        &[
            "persist_config",
            "persist_bookmarks",
            "delete_file",
            "copy_file",
            "move_file",
            "find_sibling_folder",
            "open_logs_dir",
            "reveal_in_file_manager",
            "open_external_target",
            "open_directory",
            "set_always_on_top",
            "toggle_maximize",
            "spawn_window",
        ],
        "HostPlatform",
    );
    assert!(
        types_src.contains("pub struct NoopHostPlatform"),
        "rv-ui must provide NoopHostPlatform for headless test assembly"
    );

    let update_methods = trait_methods(struct_block(types_src, "pub trait UpdateService"));
    assert_has_all(
        &update_methods,
        &[
            "check_updates",
            "start_download",
            "apply_update",
            "restart_app",
            "can_auto_apply_on_exit",
            "try_auto_apply_on_exit",
        ],
        "UpdateService",
    );

    for removed in [
        "UpdateCheckerFn",
        "StartUpdateDownloadFn",
        "ApplyUpdateFn",
        "RestartAppFn",
        "PersistConfigFn",
        "OpenLogsDirFn",
        "PersistBookmarksFn",
        "DeleteFileFn",
        "SpawnWindowFn",
        "SetAlwaysOnTopFn",
        "ToggleMaximizeFn",
        "PlatformOps",
        "ExitAutoApplyGate",
        "attempt_exit_auto_apply",
        "ready_update",
    ] {
        assert!(
            !all_sources.contains(removed),
            "rv-ui seam must no longer expose or reference `{removed}`"
        );
    }
}

#[test]
fn viewer_shell_groups_state_into_four_private_coordinators() {
    let shell_src = include_str!("../src/shell.rs");
    let viewer_block = struct_block(shell_src, "pub struct ViewerShell {");
    let viewer_fields = struct_fields(viewer_block);
    assert_has_all(
        &viewer_fields,
        &["render", "media_jobs", "update", "pointer"],
        "ViewerShell",
    );

    let render_block = struct_block(shell_src, "struct RenderCoordinator {");
    assert_has_all(
        &struct_fields(render_block),
        &[
            "presenter",
            "surface_poller",
            "backend_name",
            "last_render_key",
            "rendered_via_surface",
            "last_primary_id",
            "last_secondary_id",
            "is_interacting",
            "settle_generation",
            "settle_task",
            "gpu_poll_task",
        ],
        "RenderCoordinator",
    );
    let media_block = struct_block(shell_src, "struct MediaJobTracker {");
    assert_has_all(
        &struct_fields(media_block),
        &[
            "active_primary_decode_task",
            "active_secondary_decode_task",
            "active_primary_metadata_task",
            "active_secondary_metadata_task",
            "active_anim_probe_task",
            "anim_tick_task",
            "slideshow_tick_task",
            "paired_scan_generation",
            "paired_scan_dirs_key",
            "thumbnail_generation",
            "thumbnail_poll_generation",
            "active_animation",
            "prefetched",
            "prefetch_generation",
        ],
        "MediaJobTracker",
    );
    let update_block = struct_block(shell_src, "struct UpdateCoordinator {");
    assert_has_all(
        &struct_fields(update_block),
        &[
            "update_task",
            "initial_update_task",
            "update_download_task",
            "update_cancel",
            "skip_next_exit_auto_apply",
        ],
        "UpdateCoordinator",
    );
    let pointer_block = struct_block(shell_src, "struct PointerInteraction {");
    assert_has_all(
        &struct_fields(pointer_block),
        &["dragging", "last_pointer", "pointer_down_pos"],
        "PointerInteraction",
    );
    for private in [
        "RenderCoordinator",
        "MediaJobTracker",
        "UpdateCoordinator",
        "PointerInteraction",
    ] {
        assert!(
            !shell_src.contains(&format!("pub struct {private}")),
            "{private} must stay private to shell.rs"
        );
    }
}

#[test]
fn rv_ui_is_serde_free_and_forbids_unsafe_code() {
    let cargo_toml = include_str!("../Cargo.toml");
    assert!(
        !cargo_toml.contains("serde"),
        "rv-ui Cargo.toml must not depend on serde or serde_json"
    );
    let lib_rs = include_str!("../src/lib.rs");
    assert!(
        lib_rs.contains("#![forbid(unsafe_code)]"),
        "rv-ui crate root must enable #![forbid(unsafe_code)]"
    );

    let update_src = include_str!("../src/dialogs/update.rs");
    assert!(
        !update_src.contains("serde") && !update_src.contains("Deserialize"),
        "dialogs/update.rs must not define serde DTOs"
    );
    assert!(
        !update_src.contains("embedded_release_notes")
            && !update_src.contains("parse_update_notes_json"),
        "release-notes parsing must be injected from rv-app"
    );
    let dialogs_mod = include_str!("../src/dialogs/mod.rs");
    assert!(
        !dialogs_mod.contains("embedded_release_notes")
            && !dialogs_mod.contains("parse_update_notes_json")
            && !dialogs_mod.contains("EMBEDDED_RELEASE_NOTES_JSON"),
        "dialogs/mod.rs must not re-export migrated release-notes parsing"
    );
}

#[test]
fn shell_config_minimal_uses_noop_host_platform_and_clean_defaults() {
    let cfg = ShellConfig::minimal(
        Arc::new(StubDecoder),
        |_t, w, h, b| Ok((w, h, b.to_vec())),
        std::rc::Rc::new(NoopTelemetry),
        "0.2.2",
    );
    assert_eq!(cfg.version, "0.2.2");
    assert_eq!(cfg.app_config, AppConfig::default());
    assert!(cfg.bookmarks.is_empty());
    assert!(cfg.surface_poller.is_none());
    assert!(cfg.update_service.is_none());
    assert!(cfg.whats_new.release_notes.is_none());
    assert!(!cfg.debug_log);
    assert!(cfg.on_first_frame.is_none());
    assert!(cfg.media.thumbnail_pool.is_none());
    assert!(cfg.media.prefetch_pool.is_none());
    assert!(cfg.media.metadata_extractor.is_none());
    assert!(cfg.media.animation_opener.is_none());

    let ports = MediaPipelinePorts {
        decoder: Arc::new(StubDecoder),
        transformer: |_t, w, h, b| Ok((w, h, b.to_vec())),
        prefetch_pool: None,
        thumbnail_pool: None,
        metadata_extractor: None::<Arc<dyn MetadataExtractor>>,
        animation_opener: None::<Arc<dyn AnimationOpener>>,
        archive: None,
    };
    let host: Arc<dyn HostPlatform> = Arc::new(NoopHostPlatform);
    assert!(ports.prefetch_pool.is_none());
    assert!(host.find_sibling_folder(Path::new("a.png"), true).is_none());
    assert!(
        host.delete_file(Path::new("missing.png"), DeleteMode::Permanent)
            .is_err()
    );
    assert!(
        host.copy_file(Path::new("a.png"), Path::new("dest"))
            .is_err()
    );
    assert!(
        host.move_file(Path::new("a.png"), Path::new("dest"))
            .is_err()
    );
    host.persist_config(&cfg.app_config);
    host.persist_bookmarks(&[]);
    host.open_logs_dir();
    host.reveal_in_file_manager(Path::new("a.png"));
    host.open_external_target("https://example.invalid");
    host.open_directory(Path::new("."));
    let _telemetry: &dyn ShellTelemetry = &NoopTelemetry;
}

#[derive(Default)]
struct RecordingHostPlatform {
    persisted_configs: AtomicUsize,
    persisted_bookmarks: AtomicUsize,
    deleted: AtomicUsize,
    copied: AtomicUsize,
    moved: AtomicUsize,
    sibling_scans: AtomicUsize,
    opened_logs: AtomicUsize,
    revealed: AtomicUsize,
    external_targets: AtomicUsize,
    opened_dirs: AtomicUsize,
}

impl HostPlatform for RecordingHostPlatform {
    fn persist_config(&self, _config: &AppConfig) {
        self.persisted_configs.fetch_add(1, Ordering::SeqCst);
    }

    fn persist_bookmarks(&self, _bookmarks: &[BookmarkEntry]) {
        self.persisted_bookmarks.fetch_add(1, Ordering::SeqCst);
    }

    fn delete_file(&self, path: &Path, _mode: DeleteMode) -> Result<(), DeleteFileError> {
        self.deleted.fetch_add(1, Ordering::SeqCst);
        let _ = path;
        Ok(())
    }

    fn copy_file(&self, src: &Path, dest_dir: &Path) -> std::io::Result<PathBuf> {
        self.copied.fetch_add(1, Ordering::SeqCst);
        Ok(dest_dir.join(src.file_name().unwrap_or_default()))
    }

    fn move_file(&self, src: &Path, dest_dir: &Path) -> Result<PathBuf, rv_ui::MoveFileFailure> {
        self.moved.fetch_add(1, Ordering::SeqCst);
        Ok(dest_dir.join(src.file_name().unwrap_or_default()))
    }

    fn find_sibling_folder(&self, path: &Path, _next: bool) -> Option<PathBuf> {
        self.sibling_scans.fetch_add(1, Ordering::SeqCst);
        path.parent().map(Path::to_path_buf)
    }

    fn open_logs_dir(&self) {
        self.opened_logs.fetch_add(1, Ordering::SeqCst);
    }

    fn reveal_in_file_manager(&self, _path: &Path) {
        self.revealed.fetch_add(1, Ordering::SeqCst);
    }

    fn open_external_target(&self, _target: &str) {
        self.external_targets.fetch_add(1, Ordering::SeqCst);
    }

    fn open_directory(&self, _path: &Path) {
        self.opened_dirs.fetch_add(1, Ordering::SeqCst);
    }

    fn set_always_on_top(&self, _window: &mut gpui::Window, _on_top: bool) {}

    fn toggle_maximize(&self, _window: &mut gpui::Window) {}

    fn spawn_window(&self, _path: Option<PathBuf>, _cx: &mut gpui::App) {}
}

#[test]
fn custom_host_platform_implements_every_deep_seam_method() {
    let host = RecordingHostPlatform::default();
    let cfg = AppConfig::default();
    host.persist_config(&cfg);
    host.persist_bookmarks(&[]);
    host.delete_file(Path::new("a.png"), DeleteMode::Permanent)
        .expect("recording delete succeeds");
    let copied = host
        .copy_file(Path::new("a.png"), Path::new("dest"))
        .expect("recording copy succeeds");
    assert_eq!(copied, PathBuf::from("dest/a.png"));
    let moved = host
        .move_file(Path::new("a.png"), Path::new("dest"))
        .expect("recording move succeeds");
    assert_eq!(moved, PathBuf::from("dest/a.png"));
    assert_eq!(
        host.find_sibling_folder(Path::new("album/a.png"), true),
        Some(PathBuf::from("album"))
    );
    host.open_logs_dir();
    host.reveal_in_file_manager(Path::new("a.png"));
    host.open_external_target("https://example.invalid");
    host.open_directory(Path::new("."));
    assert_eq!(host.persisted_configs.load(Ordering::SeqCst), 1);
    assert_eq!(host.persisted_bookmarks.load(Ordering::SeqCst), 1);
    assert_eq!(host.deleted.load(Ordering::SeqCst), 1);
    assert_eq!(host.copied.load(Ordering::SeqCst), 1);
    assert_eq!(host.moved.load(Ordering::SeqCst), 1);
    assert_eq!(host.sibling_scans.load(Ordering::SeqCst), 1);
    assert_eq!(host.opened_logs.load(Ordering::SeqCst), 1);
    assert_eq!(host.revealed.load(Ordering::SeqCst), 1);
    assert_eq!(host.external_targets.load(Ordering::SeqCst), 1);
    assert_eq!(host.opened_dirs.load(Ordering::SeqCst), 1);
}

struct StubUpdateService;

impl UpdateService for StubUpdateService {
    fn check_updates(&self, _config: &AppConfig, _manual: bool) -> rv_core::UpdateCheckOutcome {
        rv_core::UpdateCheckOutcome {
            state: UpdateState::Idle,
            attempted: false,
            checked_at_unix_secs: 0,
            next_check_at_unix_secs: 0,
            failed: false,
            next_fail_count: 0,
            next_backoff_until_unix_secs: 0,
        }
    }

    fn start_download(
        &self,
        _config: &AppConfig,
        _info: &rv_core::UpdateInfo,
    ) -> Result<rv_ui::shell::UpdateDownloadHandle, String> {
        Err("unsupported".to_owned())
    }

    fn apply_update(
        &self,
        _config: &AppConfig,
        _info: &rv_core::UpdateInfo,
    ) -> Result<bool, String> {
        Ok(false)
    }

    fn restart_app(&self, _config: &AppConfig) -> Result<bool, String> {
        Ok(false)
    }

    fn can_auto_apply_on_exit(&self) -> bool {
        false
    }

    fn try_auto_apply_on_exit(&self, _config: &AppConfig) -> Option<Result<bool, String>> {
        None
    }
}

#[test]
fn update_service_deep_seam_is_object_safe_and_covers_lifecycle() {
    let service: Arc<dyn UpdateService> = Arc::new(StubUpdateService);
    let cfg = AppConfig::default();
    assert!(!service.can_auto_apply_on_exit());
    assert!(service.try_auto_apply_on_exit(&cfg).is_none());
    assert_eq!(service.check_updates(&cfg, false).state, UpdateState::Idle);
    let info = rv_core::UpdateInfo {
        version: "0.2.2".to_owned(),
        channel: rv_core::UpdateChannel::Stable,
        release_notes_url: String::new(),
        assets: Default::default(),
        notes: None,
    };
    assert_eq!(
        service.start_download(&cfg, &info).err().as_deref(),
        Some("unsupported")
    );
    assert_eq!(service.apply_update(&cfg, &info), Ok(false));
    assert_eq!(service.restart_app(&cfg), Ok(false));
}

#[test]
fn localized_note_groups_remain_available_without_embedded_parser() {
    let localized_en = rv_core::LocalizedReleaseNotes {
        added: vec!["feature".to_owned()],
        changed: Vec::new(),
        fixed: Vec::new(),
    };
    let localized_zh = rv_core::LocalizedReleaseNotes {
        added: vec!["新增".to_owned()],
        changed: Vec::new(),
        fixed: Vec::new(),
    };
    let en_groups = localized_note_groups(&localized_en, &Translator::new("en"));
    let zh_groups = localized_note_groups(&localized_zh, &Translator::new("zh-CN"));
    assert!(en_groups.iter().any(|(label, _)| label == "Added"));
    assert!(zh_groups.iter().any(|(label, _)| label == "新增"));
    let _ = UpdateNotes {
        version: "0.2.2".to_owned(),
        published_at: String::new(),
        en: localized_en,
        zh_cn: localized_zh,
    };
    let _ = UpdateDownloadProgress::default();
}
