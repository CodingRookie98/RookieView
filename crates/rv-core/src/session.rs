// SPDX-License-Identifier: GPL-3.0-only
//! Core viewer session state machine coordinating document navigation, async `LoadId` fencing,
//! geometric transform, and viewport state.

#[path = "session_aux.rs"]
mod session_aux;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cli_overrides::CliConfigOverrides;
use crate::command::{Command, Effect};
use crate::effects::ImageAdjustments;
use crate::metadata::ImageMetadata;
use crate::navigation::NavOutcome;
use crate::ports::DateTakenProvider;
use crate::reading::{BookmarkEntry, OsdHint, ReadingMode, SortOrder};
use crate::settings::{AppConfig, NavBoundaryPolicy, normalize_photo_folders};
use crate::slideshow::SlideshowAdvance;
pub use crate::snapshot::{
    AnimationState, ChromeSnapshot, DocumentSnapshot, EffectsSnapshot, LoadState, OverlayState,
    PageSlot, PlaybackSnapshot, SlideshowState, UpdateSnapshot, ViewSnapshot,
};
use crate::update::UpdateState;
use crate::{DecodedImage, DocumentList, ImageError, ImageTransform, LoadId, ViewportState};

#[derive(Debug, Clone, Copy)]
struct ChromeFlags {
    always_on_top: bool,
    mini_title: bool,
    hide_chrome: bool,
    lock_hover_bar: bool,
    exif_visible: bool,
}

impl Default for ChromeFlags {
    fn default() -> Self {
        Self {
            always_on_top: false,
            mini_title: false,
            hide_chrome: false,
            lock_hover_bar: false,
            exif_visible: true,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct SessionAux {
    metadata_requested_for: Option<LoadId>,
    secondary_metadata_requested_for: Option<LoadId>,
    overlay: OverlayState,
    metadata: Option<ImageMetadata>,
    secondary_metadata: Option<ImageMetadata>,
    osd_hint: Option<OsdHint>,
    animation: AnimationState,
    slideshow: SlideshowState,
    bookmarks: Vec<BookmarkEntry>,
    update_state: UpdateState,
    update_notice_dismissed: bool,
    whats_new_dismissed: bool,
    pending_effects: Vec<Effect>,
}

/// Deep state-machine coordinator for an active RookieView viewer window.
#[derive(Debug, Clone)]
pub struct ViewerSession {
    source_files: Option<Vec<PathBuf>>,
    memory_label: Option<String>,
    list: Option<DocumentList>,
    state: LoadState,
    secondary_state: LoadState,
    startup_error: Option<String>,
    transform: ImageTransform,
    viewport: ViewportState,
    image_adjustments: ImageAdjustments,
    next_load_id: LoadId,
    config: AppConfig,
    cli_overrides: Option<CliConfigOverrides>,
    emit_metadata_on_load: bool,
    reading_mode: ReadingMode,
    sort_order: SortOrder,
    date_taken_provider: Option<Arc<dyn DateTakenProvider>>,
    slideshow_seed: u64,
    chrome: ChromeFlags,
    aux: SessionAux,
}

fn initial_slideshow_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |duration| duration.as_nanos() as u64)
}

impl Default for ViewerSession {
    fn default() -> Self {
        Self::empty()
    }
}

impl ViewerSession {
    /// Create a legacy-compatible empty session with [`NavBoundaryPolicy::Wrap`] and [`LoadState::Empty`].
    pub fn empty() -> Self {
        Self {
            source_files: None,
            memory_label: None,
            list: None,
            state: LoadState::Empty,
            secondary_state: LoadState::Empty,
            startup_error: None,
            transform: ImageTransform::default(),
            viewport: ViewportState::default(),
            image_adjustments: ImageAdjustments::default(),
            next_load_id: LoadId::new(1),
            config: AppConfig {
                nav_boundary: NavBoundaryPolicy::Wrap,
                ..AppConfig::default()
            },
            cli_overrides: None,
            emit_metadata_on_load: false,
            reading_mode: ReadingMode::default(),
            sort_order: SortOrder::default(),
            date_taken_provider: None,
            slideshow_seed: initial_slideshow_seed(),
            chrome: ChromeFlags::default(),
            aux: SessionAux::default(),
        }
    }

    /// Create an empty session configured with `config` (honoring D-08 defaults).
    pub fn with_config(config: AppConfig) -> Self {
        Self {
            config,
            emit_metadata_on_load: true,
            ..Self::empty()
        }
    }

    /// Create a session from `list` and emit an initial [`Effect::Decode`] if non-empty.
    pub fn from_document_list(list: DocumentList) -> (Self, Vec<Effect>) {
        let mut session = Self::empty();
        let effects = session.with_open_list(list);
        (session, effects)
    }

    /// Create a session from `list` using `config` defaults and emit initial load effects.
    pub fn from_document_list_with_config(
        list: DocumentList,
        config: AppConfig,
    ) -> (Self, Vec<Effect>) {
        let mut session = Self::with_config(config);
        let effects = session.with_open_list(list);
        (session, effects)
    }

    /// Create an empty session recording a startup error message.
    pub fn from_startup_error(error: ImageError) -> Self {
        Self {
            startup_error: Some(error.to_string()),
            ..Self::empty()
        }
    }

    /// Update the active [`NavBoundaryPolicy`].
    ///
    /// Equivalent to an explicit user choice: it also releases the `nav_boundary` CLI
    /// `--profile` override mask so the value persists.
    pub fn set_nav_boundary_policy(&mut self, policy: NavBoundaryPolicy) {
        self.config.nav_boundary = policy;
        if let Some(overrides) = &mut self.cli_overrides {
            overrides.clear_nav_boundary();
        }
    }

    /// Replace the active [`AppConfig`] and enable v0.1.0 metadata extraction on load.
    ///
    /// While a temporary CLI `--profile` override is active, profile fields that are still
    /// masked keep their current effective (CLI-overridden) values. UI flows that re-apply a
    /// copy of the live config for unrelated updates (update-check metadata,
    /// `last_seen_version`, ...) therefore never erase the live override or release its mask;
    /// only explicit `SetInputProfile` / `SetEscAction` / `SetNavBoundary` choices do.
    pub fn apply_config(&mut self, config: AppConfig) {
        let mut next = config;
        if let Some(overrides) = &self.cli_overrides {
            overrides.keep_active_live_values(&mut next, &self.config);
        }
        let grouping_changed = self.config.group_paired_files != next.group_paired_files
            || self.config.grouping_preference != next.grouping_preference;
        self.config = next;
        self.emit_metadata_on_load = true;
        if grouping_changed && self.source_files.is_some() {
            let anchor = self.current_path();
            self.project_list_from_source(anchor.as_deref());
        }
    }

    /// Borrow the active [`AppConfig`].
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Return the session-only image adjustments (never persisted to [`AppConfig`]).
    pub fn image_adjustments(&self) -> ImageAdjustments {
        self.image_adjustments
    }

    /// Replace the in-memory bookmark list (for example after loading from disk).
    pub fn set_bookmarks(&mut self, bookmarks: Vec<BookmarkEntry>) {
        self.aux.bookmarks = bookmarks;
    }

    /// Borrow the current bookmark entries.
    pub fn bookmarks(&self) -> &[BookmarkEntry] {
        &self.aux.bookmarks
    }

    /// Inject the base seed used to derive deterministic slideshow shuffle decks.
    pub fn set_slideshow_seed(&mut self, seed: u64) {
        self.slideshow_seed = seed;
    }

    /// Builder variant of [`Self::set_slideshow_seed`].
    #[must_use]
    pub fn with_slideshow_seed(mut self, seed: u64) -> Self {
        self.set_slideshow_seed(seed);
        self
    }

    /// Clear the current OSD hint.
    pub fn clear_osd_hint(&mut self) {
        self.aux.osd_hint = None;
    }

    /// Install the capture-time provider used by `Taken*` sort orders.
    pub fn set_date_taken_provider(&mut self, provider: Arc<dyn DateTakenProvider>) {
        self.date_taken_provider = Some(provider);
    }

    /// Drain any asynchronous effects queued by callbacks such as [`Self::on_decoded`].
    pub fn drain_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.aux.pending_effects)
    }

    /// Replace the current document list, resetting transform and viewport, and start loading
    /// the selected entry if present.
    pub fn with_open_list(&mut self, mut list: DocumentList) -> Vec<Effect> {
        self.stop_slideshow_silently();
        self.stop_animation();
        if self.sort_order != SortOrder::NameAsc {
            list.sort_by_with_provider(self.sort_order, self.date_taken_provider.as_deref());
        }
        let selected = list.current().map(Path::to_path_buf);
        self.source_files = Some(list.files().to_vec());
        self.project_list_from_source(selected.as_deref());
        let has_current = self.list.as_ref().and_then(DocumentList::current).is_some();
        if has_current {
            self.begin_spread_load()
        } else {
            self.reset_image_context();
            self.state = LoadState::Empty;
            self.secondary_state = LoadState::Empty;
            self.aux.metadata_requested_for = None;
            Vec::new()
        }
    }

    /// Dispatch a [`Command`] into the session and return any side [`Effect`]s to execute.
    pub fn dispatch(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::OpenPath(path) => {
                self.with_open_list(DocumentList::from_paths(vec![path], Some(0)))
            }
            Command::OpenPaths(paths) => {
                self.with_open_list(DocumentList::from_paths(paths, Some(0)))
            }
            Command::RequestOpenFileDialog => vec![Effect::OpenFileDialog],
            Command::NavNext
            | Command::NavPrev
            | Command::NavFirst
            | Command::NavLast
            | Command::NavStep(_)
            | Command::NavJump(_) => self.dispatch_navigation(cmd),
            Command::NavNextFolder | Command::NavPrevFolder => {
                self.stop_slideshow_silently();
                self.stop_animation();
                vec![Effect::OpenSiblingFolder {
                    next: matches!(cmd, Command::NavNextFolder),
                }]
            }
            Command::SetSortOrder(order) => self.set_sort_order(order),
            Command::ViewFit
            | Command::ViewActualSize
            | Command::ViewZoomAt { .. }
            | Command::ViewZoomFine { .. }
            | Command::ViewZoomTo(_)
            | Command::ViewPanBy { .. }
            | Command::ViewResize { .. }
            | Command::SetFitPolicy(_)
            | Command::ToggleStretchSmall => {
                self.dispatch_viewport(cmd);
                Vec::new()
            }
            Command::SetReadingMode(mode) => self.set_reading_mode(mode),
            Command::ToggleCoverSeparate => {
                let next_mode = match self.reading_mode {
                    ReadingMode::Single => return Vec::new(),
                    ReadingMode::DualLtr { cover_separate } => ReadingMode::DualLtr {
                        cover_separate: !cover_separate,
                    },
                    ReadingMode::DualRtl { cover_separate } => ReadingMode::DualRtl {
                        cover_separate: !cover_separate,
                    },
                };
                self.set_reading_mode(next_mode)
            }
            Command::SetResampleFilter(filter) => {
                self.config.resample_filter = filter;
                Vec::new()
            }
            Command::SetImageFilter(filter) => {
                self.config.image_filter = filter;
                vec![Effect::PersistConfig]
            }
            Command::SetColorManagementMode(mode) => {
                self.config.color_management_mode = mode;
                vec![Effect::PersistConfig]
            }
            Command::CycleColorManagementMode => {
                let mode = self.config.color_management_mode.next();
                self.config.color_management_mode = mode;
                let mut effects = self.emit_osd(OsdHint::ColorManagementModeChanged(mode));
                effects.push(Effect::PersistConfig);
                effects
            }
            Command::SetToneMapOperator(operator) => {
                self.config.tone_map_operator = operator;
                vec![Effect::PersistConfig]
            }
            Command::SetImageAdjustments(adjustments) => {
                self.image_adjustments = adjustments.clamped();
                Vec::new()
            }
            Command::ResetImageAdjustments => {
                self.image_adjustments = ImageAdjustments::default();
                Vec::new()
            }
            Command::ToggleFixZoomLevel => {
                self.viewport.toggle_fix_zoom_level();
                let enabled = self.viewport.zoom_lock().fix_zoom_level;
                self.emit_osd(OsdHint::FixZoomLevelChanged(enabled))
            }
            Command::ToggleFixScrollPosition => {
                self.viewport.toggle_fix_scroll_position();
                Vec::new()
            }
            Command::RotateCw
            | Command::RotateCcw
            | Command::FlipHorizontal
            | Command::FlipVertical
            | Command::ResetTransform => {
                self.dispatch_transform(cmd);
                Vec::new()
            }
            Command::ToggleFullscreen => vec![Effect::ToggleFullscreen],
            Command::ExitFullscreen => vec![Effect::ExitFullscreen],
            Command::CloseApp => vec![Effect::ExitApp],
            Command::OpenNewWindow(path) => vec![Effect::SpawnWindow(path)],
            Command::ToggleAlwaysOnTop => {
                self.chrome.always_on_top = !self.chrome.always_on_top;
                vec![Effect::SetAlwaysOnTop(self.chrome.always_on_top)]
            }
            Command::ToggleMiniTitle => {
                self.chrome.mini_title = !self.chrome.mini_title;
                Vec::new()
            }
            Command::ToggleHideChrome => {
                self.chrome.hide_chrome = !self.chrome.hide_chrome;
                Vec::new()
            }
            Command::ToggleLockHoverBar => {
                self.chrome.lock_hover_bar = !self.chrome.lock_hover_bar;
                Vec::new()
            }
            Command::AnimTogglePlay
            | Command::AnimNextFrame
            | Command::AnimPrevFrame
            | Command::AnimFirstFrame
            | Command::AnimLastFrame => self.dispatch_animation(cmd),
            Command::SlideshowStart { .. } | Command::SlideshowStop | Command::SlideshowTick => {
                self.dispatch_slideshow(cmd)
            }
            Command::SetSlideshowRepeat(_)
            | Command::SetSlideshowShuffle(_)
            | Command::SetSlideshowTransition(_) => self.dispatch_slideshow_settings(cmd),
            Command::SetExternalEditorPath(path) => self.set_external_editor_path(path),
            Command::OpenMemoryImage { image, label } => self.open_memory_image(image, label),
            Command::ToggleExifOverlay => self.toggle_exif_overlay(),
            Command::DeleteCurrent { permanent_override } => crate::delete::plan_delete_effect(
                self.current_path().as_deref(),
                &self.config,
                permanent_override,
            )
            .into_iter()
            .collect(),
            Command::OpenContextMenu { x, y } => {
                self.aux.overlay = OverlayState::ContextMenu { x, y };
                Vec::new()
            }
            Command::CloseOverlays => {
                self.aux.overlay = OverlayState::None;
                Vec::new()
            }
            Command::AddBookmark
            | Command::JumpBookmark(_)
            | Command::RemoveBookmark(_)
            | Command::CopyToPhotoFolder(_)
            | Command::MoveToPhotoFolder(_) => self.dispatch_bookmarks_and_folders(cmd),
            Command::CheckForUpdates { manual } => {
                if matches!(
                    self.aux.update_state,
                    UpdateState::Downloading(_) | UpdateState::ReadyToInstall(_)
                ) {
                    return Vec::new();
                }
                self.aux.update_state = UpdateState::Checking;
                self.aux.update_notice_dismissed = false;
                vec![Effect::FetchUpdateManifest { manual }]
            }
            Command::StartUpdateDownload => {
                if matches!(
                    self.aux.update_state,
                    UpdateState::Downloading(_) | UpdateState::ReadyToInstall(_)
                ) {
                    Vec::new()
                } else {
                    vec![Effect::StartUpdateDownload]
                }
            }
            Command::CancelUpdateDownload => vec![Effect::CancelUpdateDownload],
            Command::ApplyUpdateAndRestart => vec![Effect::ApplyUpdateAndRestart],
            Command::DismissUpdateNotice => {
                self.aux.update_notice_dismissed = true;
                Vec::new()
            }
            Command::DismissWhatsNew => {
                self.aux.whats_new_dismissed = true;
                Vec::new()
            }
            Command::SetLanguage(pref) => {
                self.config.language = pref;
                vec![Effect::PersistConfig]
            }
            Command::SetTheme(pref) => {
                self.config.theme = pref;
                vec![Effect::PersistConfig]
            }
            Command::SetUpdateChannel(channel) => {
                self.config.update_channel = channel;
                vec![Effect::PersistConfig]
            }
            Command::SkipUpdateVersion(version) => {
                self.config.skipped_version = Some(version);
                self.aux.update_notice_dismissed = true;
                vec![Effect::PersistConfig]
            }
            Command::SetUpdateMode(mode) => {
                self.config.update_mode = mode;
                vec![Effect::PersistConfig]
            }
            Command::SetInputProfile(profile) => {
                self.config.input_profile = profile;
                if let Some(overrides) = &mut self.cli_overrides {
                    overrides.clear_input_profile();
                }
                vec![Effect::PersistConfig]
            }
            Command::SetEscAction(action) => {
                self.config.esc_action = action;
                if let Some(overrides) = &mut self.cli_overrides {
                    overrides.clear_esc_action();
                }
                vec![Effect::PersistConfig]
            }
            Command::SetNavBoundary(policy) => {
                self.config.nav_boundary = policy;
                if let Some(overrides) = &mut self.cli_overrides {
                    overrides.clear_nav_boundary();
                }
                vec![Effect::PersistConfig]
            }
            Command::SetDebugLog(enabled) => {
                self.config.debug_log = enabled;
                vec![Effect::PersistConfig]
            }
            Command::SetCacheBudgets {
                gpu_tile_budget_mib,
                prefetch_budget_mib,
            } => {
                self.config.gpu_tile_budget_mib = gpu_tile_budget_mib;
                self.config.prefetch_budget_mib = prefetch_budget_mib;
                vec![Effect::PersistConfig]
            }
            Command::SetPhotoFolders(folders) => {
                self.config.photo_folders = normalize_photo_folders(folders);
                vec![Effect::PersistConfig]
            }
            Command::SetDeleteMode(mode) => {
                self.config.delete_mode = mode;
                vec![Effect::PersistConfig]
            }
            Command::SetConfirmDeleteToTrash(confirm) => {
                self.config.confirm_delete_to_trash = confirm;
                vec![Effect::PersistConfig]
            }
            Command::SetGroupPairedFiles(enabled) => {
                self.config.group_paired_files = enabled;
                self.apply_grouping_config_change()
            }
            Command::SetGroupingPreference(preference) => {
                self.config.grouping_preference = preference;
                self.apply_grouping_config_change()
            }
            Command::ExportDiagnostics => vec![Effect::ExportDiagnostics],
            Command::AddPhotoFolder(folder) => {
                if folder.as_os_str().is_empty()
                    || self.config.photo_folders.len() >= crate::settings::MAX_PHOTO_FOLDERS
                    || self.config.photo_folders.contains(&folder)
                {
                    Vec::new()
                } else {
                    self.config.photo_folders.push(folder);
                    vec![Effect::PersistConfig]
                }
            }
            Command::RemovePhotoFolder(index) => {
                if index < self.config.photo_folders.len() {
                    self.config.photo_folders.remove(index);
                    vec![Effect::PersistConfig]
                } else {
                    Vec::new()
                }
            }
            Command::SetUpdateManifestUrl(url) => {
                self.config.update_manifest_url = url.trim().to_owned();
                vec![Effect::PersistConfig]
            }
            Command::RestartApp => vec![Effect::RestartApp],
            Command::OpenLogsDir => vec![Effect::OpenLogsDir],
        }
    }

    /// Apply the result of an asynchronous decode for `id`, queuing any follow-up effects
    /// (such as [`Effect::PrefetchNeighbors`]) for retrieval via [`Self::drain_effects`].
    ///
    /// Returns `true` if the session state transitioned (`Ready` or `Failed`), or `false` if the
    /// result was stale (superseded by a newer [`LoadId`]) or cancelled.
    pub fn on_decoded(
        &mut self,
        id: LoadId,
        result: Result<Arc<DecodedImage>, ImageError>,
    ) -> bool {
        let (changed, effects) = self.on_decoded_with_effects(id, result);
        self.aux.pending_effects.extend(effects);
        changed
    }

    /// Apply the result of an asynchronous decode for `id` and return `(changed, effects)` directly.
    pub fn on_decoded_with_effects(
        &mut self,
        id: LoadId,
        result: Result<Arc<DecodedImage>, ImageError>,
    ) -> (bool, Vec<Effect>) {
        if matches!(self.state, LoadState::Loading(current) if current == id) {
            self.apply_slot_decode(PageSlot::Primary, id, result)
        } else if matches!(self.secondary_state, LoadState::Loading(current) if current == id) {
            self.apply_slot_decode(PageSlot::Secondary, id, result)
        } else {
            (false, Vec::new())
        }
    }

    /// Apply the result of an asynchronous decode strictly for the secondary dual-page slot.
    pub fn on_secondary_decoded(
        &mut self,
        id: LoadId,
        result: Result<Arc<DecodedImage>, ImageError>,
    ) -> bool {
        self.on_decoded_slot(PageSlot::Secondary, id, result)
    }

    /// Apply an asynchronous decode result strictly for the specified [`PageSlot`], queuing any
    /// follow-up effects (such as [`Effect::PrefetchNeighbors`]) for [`Self::drain_effects`].
    pub fn on_decoded_slot(
        &mut self,
        slot: PageSlot,
        id: LoadId,
        result: Result<Arc<DecodedImage>, ImageError>,
    ) -> bool {
        let (changed, effects) = self.apply_slot_decode(slot, id, result);
        self.aux.pending_effects.extend(effects);
        changed
    }

    /// Register animation frame metadata for the active primary `LoadId`.
    pub fn set_animation_info(
        &mut self,
        id: LoadId,
        frame_count: usize,
        delay_ms: u32,
    ) -> Vec<Effect> {
        if self.current_primary_id() != Some(id) {
            return Vec::new();
        }
        if frame_count <= 1 {
            self.stop_animation();
            return Vec::new();
        }
        self.aux.animation = AnimationState {
            is_animated: true,
            playing: true,
            current_frame: 0,
            frame_count,
            delay_ms: delay_ms.max(16),
            generation: self.aux.animation.generation.wrapping_add(1),
        };
        self.schedule_anim_tick(id)
    }

    /// Advance animation playback when a scheduled tick for `id` fires.
    pub fn on_anim_tick(&mut self, id: LoadId) -> Vec<Effect> {
        if self.current_primary_id() != Some(id) {
            return Vec::new();
        }
        let anim = &mut self.aux.animation;
        if !anim.is_animated || !anim.playing || anim.frame_count == 0 {
            return Vec::new();
        }
        anim.current_frame = (anim.current_frame + 1) % anim.frame_count;
        self.schedule_anim_tick(id)
    }

    /// Record extracted EXIF/file metadata if `id` still matches the active primary or secondary load.
    pub fn on_metadata(&mut self, id: LoadId, metadata: ImageMetadata) -> bool {
        if self.current_primary_id() == Some(id) {
            self.aux.metadata = Some(metadata);
            return true;
        }
        if self.current_secondary_id() == Some(id) {
            self.aux.secondary_metadata = Some(metadata);
            return true;
        }
        false
    }

    /// Update the release update checker state.
    pub fn on_update_state(&mut self, state: UpdateState) {
        if matches!(state, UpdateState::Available(_)) {
            self.aux.update_notice_dismissed = false;
        }
        self.aux.update_state = state;
    }

    /// Return a borrowed read-only [`ViewSnapshot`] of the current session state.
    pub fn snapshot(&self) -> ViewSnapshot<'_> {
        let list = self.list.as_ref();
        ViewSnapshot {
            config: &self.config,
            state: &self.state,
            secondary_state: &self.secondary_state,
            startup_error: self.startup_error.as_deref(),
            display_dimensions: self.combined_display_dimensions(),
            transform: self.transform,
            viewport: self.viewport,
            fit_policy: self.viewport.fit_policy(),
            stretch_small: self.viewport.stretch_small(),
            position: list.and_then(DocumentList::position),
            document: DocumentSnapshot {
                file_name: list
                    .and_then(|l| l.primary_file_name(self.reading_mode))
                    .or_else(|| self.memory_label.as_deref().map(Cow::Borrowed)),
                folder_name: list.and_then(DocumentList::folder_name),
                current_path: list.and_then(|l| l.primary_path(self.reading_mode)),
                files: list.map_or(&[], DocumentList::files),
                current_index: list.and_then(|l| l.primary_index(self.reading_mode)),
                has_list: list.is_some(),
                reading_mode: self.reading_mode,
                spread_indices: list.and_then(|l| l.spread_indices(self.reading_mode)),
                spread_group_index: list.and_then(|l| l.spread_group_index(self.reading_mode)),
                spread_group_count: list.map_or(0, |l| l.spread_group_count(self.reading_mode)),
                spread_position: list.and_then(|l| l.spread_position(self.reading_mode)),
                secondary_file_name: list.and_then(|l| l.secondary_file_name(self.reading_mode)),
                sort_order: self.sort_order,
                metadata: self.aux.metadata.as_ref(),
                secondary_metadata: self.aux.secondary_metadata.as_ref(),
            },
            chrome: ChromeSnapshot {
                always_on_top: self.chrome.always_on_top,
                mini_title: self.chrome.mini_title,
                hide_chrome: self.chrome.hide_chrome,
                lock_hover_bar: self.chrome.lock_hover_bar,
                exif_visible: self.chrome.exif_visible,
                overlay: self.aux.overlay,
            },
            update: UpdateSnapshot {
                state: &self.aux.update_state,
                notice_dismissed: self.aux.update_notice_dismissed,
                whats_new_dismissed: self.aux.whats_new_dismissed,
            },
            playback: PlaybackSnapshot {
                animation: &self.aux.animation,
                slideshow: &self.aux.slideshow,
            },
            effects: EffectsSnapshot {
                adjustments: self.image_adjustments,
                zoom_lock: self.viewport.zoom_lock(),
            },
            osd_hint: self.aux.osd_hint.as_ref(),
            bookmarks: &self.aux.bookmarks,
        }
    }
}
