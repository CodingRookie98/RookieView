// SPDX-License-Identifier: GPL-3.0-only
//! Core viewer session state machine coordinating document navigation, async `LoadId` fencing,
//! geometric transform, and viewport state.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::command::{Command, Effect};
use crate::metadata::ImageMetadata;
use crate::navigation::NavOutcome;
use crate::ports::DateTakenProvider;
use crate::reading::{BookmarkEntry, OsdHint, ReadingMode, SortOrder};
use crate::settings::{AppConfig, NavBoundaryPolicy, normalize_photo_folders};
pub use crate::snapshot::{
    AnimationState, LoadState, OverlayState, PageSlot, SlideshowState, ViewSnapshot,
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
    list: Option<DocumentList>,
    state: LoadState,
    secondary_state: LoadState,
    startup_error: Option<String>,
    transform: ImageTransform,
    viewport: ViewportState,
    next_load_id: LoadId,
    config: AppConfig,
    emit_metadata_on_load: bool,
    reading_mode: ReadingMode,
    sort_order: SortOrder,
    date_taken_provider: Option<Arc<dyn DateTakenProvider>>,
    chrome: ChromeFlags,
    aux: SessionAux,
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
            list: None,
            state: LoadState::Empty,
            secondary_state: LoadState::Empty,
            startup_error: None,
            transform: ImageTransform::default(),
            viewport: ViewportState::default(),
            next_load_id: LoadId::new(1),
            config: AppConfig {
                nav_boundary: NavBoundaryPolicy::Wrap,
                ..AppConfig::default()
            },
            emit_metadata_on_load: false,
            reading_mode: ReadingMode::default(),
            sort_order: SortOrder::default(),
            date_taken_provider: None,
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
    pub fn set_nav_boundary_policy(&mut self, policy: NavBoundaryPolicy) {
        self.config.nav_boundary = policy;
    }

    /// Replace the active [`AppConfig`] and enable v0.1.0 metadata extraction on load.
    pub fn apply_config(&mut self, config: AppConfig) {
        self.config = config;
        self.emit_metadata_on_load = true;
    }

    /// Borrow the active [`AppConfig`].
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Replace the in-memory bookmark list (for example after loading from disk).
    pub fn set_bookmarks(&mut self, bookmarks: Vec<BookmarkEntry>) {
        self.aux.bookmarks = bookmarks;
    }

    /// Borrow the current bookmark entries.
    pub fn bookmarks(&self) -> &[BookmarkEntry] {
        &self.aux.bookmarks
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
        let has_current = list.current().is_some();
        self.list = Some(list);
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
                vec![Effect::PersistConfig]
            }
            Command::SetEscAction(action) => {
                self.config.esc_action = action;
                vec![Effect::PersistConfig]
            }
            Command::SetNavBoundary(policy) => {
                self.config.nav_boundary = policy;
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
            state: &self.state,
            secondary_state: &self.secondary_state,
            startup_error: self.startup_error.as_deref(),
            file_name: list.and_then(|l| l.primary_file_name(self.reading_mode)),
            folder_name: list.and_then(DocumentList::folder_name),
            current_path: list.and_then(|l| l.primary_path(self.reading_mode)),
            files: list.map_or(&[], DocumentList::files),
            current_index: list.and_then(|l| l.primary_index(self.reading_mode)),
            position: list.and_then(DocumentList::position),
            display_dimensions: self.combined_display_dimensions(),
            transform: self.transform,
            viewport: self.viewport,
            has_list: list.is_some(),
            reading_mode: self.reading_mode,
            spread_indices: list.and_then(|l| l.spread_indices(self.reading_mode)),
            spread_group_index: list.and_then(|l| l.spread_group_index(self.reading_mode)),
            spread_group_count: list.map_or(0, |l| l.spread_group_count(self.reading_mode)),
            spread_position: list.and_then(|l| l.spread_position(self.reading_mode)),
            secondary_file_name: list.and_then(|l| l.secondary_file_name(self.reading_mode)),
            fit_policy: self.viewport.fit_policy(),
            stretch_small: self.viewport.stretch_small(),
            resample_filter: self.config.resample_filter,
            sort_order: self.sort_order,
            nav_boundary: self.config.nav_boundary,
            input_profile: self.config.input_profile,
            esc_action: self.config.esc_action,
            gpu_tile_budget_mib: self.config.gpu_tile_budget_mib,
            prefetch_budget_mib: self.config.prefetch_budget_mib,
            always_on_top: self.chrome.always_on_top,
            mini_title: self.chrome.mini_title,
            hide_chrome: self.chrome.hide_chrome,
            lock_hover_bar: self.chrome.lock_hover_bar,
            exif_visible: self.chrome.exif_visible,
            overlay: self.aux.overlay,
            metadata: self.aux.metadata.as_ref(),
            secondary_metadata: self.aux.secondary_metadata.as_ref(),
            osd_hint: self.aux.osd_hint.as_ref(),
            animation: &self.aux.animation,
            slideshow: &self.aux.slideshow,
            bookmarks: &self.aux.bookmarks,
            photo_folders: &self.config.photo_folders,
            update_state: &self.aux.update_state,
            update_notice_dismissed: self.aux.update_notice_dismissed,
            whats_new_dismissed: self.aux.whats_new_dismissed,
            language: &self.config.language,
            theme: self.config.theme,
            update_channel: self.config.update_channel,
            update_mode: self.config.update_mode,
            update_manifest_url: &self.config.update_manifest_url,
            last_seen_version: self.config.last_seen_version.as_deref(),
            skipped_version: self.config.skipped_version.as_deref(),
            debug_log: self.config.debug_log,
            delete_mode: self.config.delete_mode,
            confirm_delete_to_trash: self.config.confirm_delete_to_trash,
        }
    }

    fn alloc_load_id(&mut self) -> LoadId {
        let id = self.next_load_id;
        self.next_load_id = id.next();
        id
    }

    fn current_primary_id(&self) -> Option<LoadId> {
        match &self.state {
            LoadState::Empty => None,
            LoadState::Loading(id) | LoadState::Ready { id, .. } | LoadState::Failed { id, .. } => {
                Some(*id)
            }
        }
    }

    fn current_secondary_id(&self) -> Option<LoadId> {
        match &self.secondary_state {
            LoadState::Empty => None,
            LoadState::Loading(id) | LoadState::Ready { id, .. } | LoadState::Failed { id, .. } => {
                Some(*id)
            }
        }
    }

    fn reset_image_context(&mut self) {
        self.startup_error = None;
        self.aux.metadata = None;
        self.aux.metadata_requested_for = None;
        self.aux.secondary_metadata = None;
        self.aux.secondary_metadata_requested_for = None;
        self.aux.osd_hint = None;
        if matches!(self.aux.overlay, OverlayState::ContextMenu { .. }) {
            self.aux.overlay = OverlayState::None;
        }
        self.transform.reset();
        self.viewport.reset_for_new_image(0, 0);
    }

    fn stop_animation(&mut self) {
        let generation = self.aux.animation.generation.wrapping_add(1);
        self.aux.animation = AnimationState {
            generation,
            ..AnimationState::default()
        };
    }

    fn stop_slideshow_silently(&mut self) {
        if self.aux.slideshow.active {
            self.aux.slideshow.active = false;
            self.aux.slideshow.generation = self.aux.slideshow.generation.wrapping_add(1);
        }
    }

    fn begin_spread_load(&mut self) -> Vec<Effect> {
        self.stop_animation();
        self.reset_image_context();

        let Some((primary_path, secondary_path)) = self.resolve_spread_paths() else {
            self.state = LoadState::Empty;
            self.secondary_state = LoadState::Empty;
            return Vec::new();
        };

        let id1 = self.alloc_load_id();
        self.state = LoadState::Loading(id1);
        let mut effects = vec![Effect::Decode {
            id: id1,
            path: primary_path.clone(),
        }];
        if self.emit_metadata_on_load {
            self.aux.metadata_requested_for = Some(id1);
            effects.push(Effect::ExtractMetadata {
                id: id1,
                path: primary_path,
            });
        }

        if let Some(sec_path) = secondary_path {
            let id2 = self.alloc_load_id();
            self.secondary_state = LoadState::Loading(id2);
            effects.push(Effect::Decode {
                id: id2,
                path: sec_path.clone(),
            });
            if self.emit_metadata_on_load {
                self.aux.secondary_metadata_requested_for = Some(id2);
                effects.push(Effect::ExtractMetadata {
                    id: id2,
                    path: sec_path,
                });
            }
        } else {
            self.secondary_state = LoadState::Empty;
        }

        effects
    }

    fn resolve_spread_paths(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        let list = self.list.as_ref()?;
        let (first_idx, opt_second_idx) = list.spread_reading_indices(self.reading_mode)?;
        let first_path = list.files().get(first_idx)?.clone();
        let second_path = opt_second_idx.and_then(|idx| list.files().get(idx).cloned());
        Some((first_path, second_path))
    }

    fn current_path(&self) -> Option<PathBuf> {
        self.list
            .as_ref()
            .and_then(|l| l.primary_path(self.reading_mode))
            .map(Path::to_path_buf)
    }

    fn apply_slot_decode(
        &mut self,
        slot: PageSlot,
        id: LoadId,
        result: Result<Arc<DecodedImage>, ImageError>,
    ) -> (bool, Vec<Effect>) {
        let target = match slot {
            PageSlot::Primary => &mut self.state,
            PageSlot::Secondary => &mut self.secondary_state,
        };
        if !matches!(*target, LoadState::Loading(current) if current == id) {
            return (false, Vec::new());
        }
        match result {
            Err(ImageError::Cancelled) => (false, Vec::new()),
            Err(err) => {
                *target = LoadState::Failed {
                    id,
                    error: Arc::new(err),
                };
                if slot == PageSlot::Primary {
                    self.viewport.reset_for_new_image(0, 0);
                }
                (true, Vec::new())
            }
            Ok(image) => {
                *target = LoadState::Ready { id, image };
                self.sync_viewport_dimensions();
                let effects = (slot == PageSlot::Primary)
                    .then(|| {
                        self.list
                            .as_ref()
                            .map(|l| l.neighbor_paths(2))
                            .unwrap_or_default()
                    })
                    .filter(|n| !n.is_empty())
                    .map_or_else(Vec::new, |n| vec![Effect::PrefetchNeighbors(n)]);
                (true, effects)
            }
        }
    }

    fn combined_display_dimensions(&self) -> Option<(u32, u32)> {
        let LoadState::Ready { image, .. } = &self.state else {
            return None;
        };
        let (pw, ph) = self.transform.size_after(image.width, image.height);
        if let LoadState::Ready { image: sec, .. } = &self.secondary_state {
            let (sw, sh) = self.transform.size_after(sec.width, sec.height);
            Some((pw.saturating_add(sw), ph.max(sh)))
        } else {
            Some((pw, ph))
        }
    }

    fn sync_viewport_dimensions(&mut self) {
        if let Some((width, height)) = self.combined_display_dimensions() {
            self.viewport.set_image(width, height);
        }
    }

    fn schedule_anim_tick(&self, id: LoadId) -> Vec<Effect> {
        vec![Effect::ScheduleAnimTick {
            id,
            delay_ms: self.aux.animation.delay_ms.max(16),
        }]
    }

    fn emit_osd(&mut self, hint: OsdHint) -> Vec<Effect> {
        self.aux.osd_hint = Some(hint.clone());
        vec![Effect::ShowOsd(hint)]
    }

    fn dispatch_navigation(&mut self, cmd: Command) -> Vec<Effect> {
        let (policy, mode) = (self.config.nav_boundary, self.reading_mode);
        let Some(list) = self.list.as_mut() else {
            return Vec::new();
        };
        let outcome = match cmd {
            Command::NavNext => list.step_spread_with(1, mode, policy),
            Command::NavPrev => list.step_spread_with(-1, mode, policy),
            Command::NavStep(delta) => list.step_spread_with(delta, mode, policy),
            Command::NavFirst => list
                .first()
                .map_or(NavOutcome::Empty, |p| NavOutcome::Moved(p.to_path_buf())),
            Command::NavLast => list
                .last_in_mode(mode)
                .map_or(NavOutcome::Empty, |p| NavOutcome::Moved(p.to_path_buf())),
            Command::NavJump(index) => list
                .jump(index)
                .map_or(NavOutcome::Empty, |p| NavOutcome::Moved(p.to_path_buf())),
            _ => return Vec::new(),
        };
        match outcome {
            NavOutcome::Moved(_) => {
                self.stop_slideshow_silently();
                self.begin_spread_load()
            }
            NavOutcome::HitFirst => self.emit_osd(OsdHint::BoundaryFirst),
            NavOutcome::HitLast => self.emit_osd(OsdHint::BoundaryLast),
            NavOutcome::Empty => Vec::new(),
        }
    }

    fn set_sort_order(&mut self, order: SortOrder) -> Vec<Effect> {
        self.sort_order = order;
        let prev_spread = self.resolve_spread_paths();
        if let Some(list) = self.list.as_mut() {
            list.sort_by_with_provider(order, self.date_taken_provider.as_deref());
        }
        if self.reading_mode != ReadingMode::Single && prev_spread != self.resolve_spread_paths() {
            self.begin_spread_load()
        } else {
            Vec::new()
        }
    }

    fn set_reading_mode(&mut self, mode: ReadingMode) -> Vec<Effect> {
        self.reading_mode = mode;
        let effects = if self.list.as_ref().and_then(DocumentList::current).is_some() {
            self.begin_spread_load()
        } else {
            self.reset_image_context();
            self.state = LoadState::Empty;
            self.secondary_state = LoadState::Empty;
            Vec::new()
        };
        self.aux.osd_hint = Some(OsdHint::ReadingModeChanged(mode));
        effects
    }

    fn dispatch_viewport(&mut self, cmd: Command) {
        let mut zoomed = false;
        match cmd {
            Command::ViewFit => {
                self.viewport.fit();
                self.clear_zoom_percent_osd();
            }
            Command::ViewActualSize => {
                self.viewport.actual_size();
                self.clear_zoom_percent_osd();
            }
            Command::ViewZoomAt {
                notches,
                cursor_x: cx,
                cursor_y: cy,
            } => zoomed = self.viewport.zoom_at(notches, cx, cy),
            Command::ViewZoomFine {
                delta_pct,
                cursor_x: cx,
                cursor_y: cy,
            } => zoomed = self.viewport.zoom_fine_pct(delta_pct, cx, cy),
            Command::ViewZoomTo(target) => {
                let (vw, vh) = self.viewport.viewport_size();
                zoomed = self.viewport.zoom_to(target, vw * 0.5, vh * 0.5);
            }
            Command::ViewPanBy { dx, dy } => {
                let _ = self.viewport.pan_by(dx, dy);
            }
            Command::ViewResize { width, height } => self.viewport.set_viewport_size(width, height),
            Command::SetFitPolicy(policy) => self.viewport.set_fit_policy(policy),
            Command::ToggleStretchSmall => self
                .viewport
                .set_stretch_small(!self.viewport.stretch_small()),
            _ => {}
        }
        if zoomed {
            let pct = (self.viewport.zoom() * 100.0).round() as u32;
            self.aux.osd_hint = Some(OsdHint::ZoomPercent(pct));
        }
    }

    fn clear_zoom_percent_osd(&mut self) {
        if matches!(self.aux.osd_hint, Some(OsdHint::ZoomPercent(_))) {
            self.aux.osd_hint = None;
        }
    }

    fn dispatch_transform(&mut self, cmd: Command) {
        if !matches!(self.state, LoadState::Ready { .. }) {
            return;
        }
        let _ = match cmd {
            Command::RotateCw => self.transform.rotate_cw(),
            Command::RotateCcw => self.transform.rotate_ccw(),
            Command::FlipHorizontal => self.transform.flip_horizontal(),
            Command::FlipVertical => self.transform.flip_vertical(),
            Command::ResetTransform => self.transform.reset(),
            _ => return,
        };
        self.sync_viewport_dimensions();
    }

    fn dispatch_animation(&mut self, cmd: Command) -> Vec<Effect> {
        let count = self.aux.animation.frame_count;
        if !self.aux.animation.is_animated || count == 0 {
            return Vec::new();
        }
        let Some(id) = self.current_primary_id() else {
            return Vec::new();
        };
        let anim = &mut self.aux.animation;
        match cmd {
            Command::AnimTogglePlay => {
                anim.playing = !anim.playing;
                anim.generation = anim.generation.wrapping_add(1);
                if anim.playing {
                    return self.schedule_anim_tick(id);
                }
            }
            Command::AnimNextFrame => {
                anim.current_frame = (anim.current_frame + 1) % count;
                if anim.playing {
                    return self.schedule_anim_tick(id);
                }
            }
            Command::AnimPrevFrame => anim.current_frame = (anim.current_frame + count - 1) % count,
            Command::AnimFirstFrame => anim.current_frame = 0,
            Command::AnimLastFrame => anim.current_frame = count - 1,
            _ => {}
        }
        Vec::new()
    }

    fn slideshow_tick_effect(&self) -> Effect {
        Effect::ScheduleSlideshowTick {
            interval_ms: u32::from(self.aux.slideshow.interval_secs.clamp(1, 9)) * 1000,
        }
    }

    fn dispatch_slideshow(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::SlideshowStart { interval_secs } => {
                let secs = interval_secs.clamp(1, 9);
                self.aux.slideshow = SlideshowState {
                    active: true,
                    interval_secs: secs,
                    generation: self.aux.slideshow.generation.wrapping_add(1),
                };
                self.aux.osd_hint = Some(OsdHint::SlideshowStarted(secs));
                vec![self.slideshow_tick_effect()]
            }
            Command::SlideshowStop => {
                if self.aux.slideshow.active {
                    self.stop_slideshow_silently();
                    self.aux.osd_hint = Some(OsdHint::SlideshowStopped);
                }
                Vec::new()
            }
            Command::SlideshowTick if self.aux.slideshow.active => {
                let (policy, mode) = (self.config.nav_boundary, self.reading_mode);
                let outcome = self
                    .list
                    .as_mut()
                    .map_or(NavOutcome::Empty, |l| l.step_spread_with(1, mode, policy));
                match outcome {
                    NavOutcome::Moved(_) => {
                        let mut effects = self.begin_spread_load();
                        effects.push(self.slideshow_tick_effect());
                        effects
                    }
                    NavOutcome::HitLast => {
                        self.stop_slideshow_silently();
                        self.emit_osd(OsdHint::BoundaryLast)
                    }
                    NavOutcome::HitFirst | NavOutcome::Empty => {
                        self.stop_slideshow_silently();
                        Vec::new()
                    }
                }
            }
            _ => Vec::new(),
        }
    }

    fn toggle_exif_overlay(&mut self) -> Vec<Effect> {
        self.chrome.exif_visible = !self.chrome.exif_visible;
        if matches!(self.aux.overlay, OverlayState::Exif) {
            self.aux.overlay = OverlayState::None;
            return Vec::new();
        }
        self.aux.overlay = OverlayState::Exif;
        let mut effects = Vec::new();
        if let Some((path, sec_path)) = self.resolve_spread_paths() {
            if self.aux.metadata.is_none()
                && let Some(id) = self.current_primary_id()
                && self.aux.metadata_requested_for != Some(id)
            {
                self.aux.metadata_requested_for = Some(id);
                effects.push(Effect::ExtractMetadata { id, path });
            }
            if let Some(sec_path) = sec_path
                && self.aux.secondary_metadata.is_none()
                && let Some(id2) = self.current_secondary_id()
                && self.aux.secondary_metadata_requested_for != Some(id2)
            {
                self.aux.secondary_metadata_requested_for = Some(id2);
                effects.push(Effect::ExtractMetadata {
                    id: id2,
                    path: sec_path,
                });
            }
        }
        effects
    }

    fn dispatch_bookmarks_and_folders(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::AddBookmark => {
                let Some(path) = self.current_path() else {
                    return Vec::new();
                };
                if self.aux.bookmarks.iter().any(|entry| entry.path == path) {
                    return Vec::new();
                }
                let added_unix_secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let label = path.file_name().map(|n| n.to_string_lossy().into_owned());
                self.aux.bookmarks.push(BookmarkEntry {
                    path,
                    label,
                    added_unix_secs,
                });
                vec![Effect::PersistBookmarks]
            }
            Command::JumpBookmark(index) => {
                let Some(target) = self.aux.bookmarks.get(index).map(|b| b.path.clone()) else {
                    return Vec::new();
                };
                self.stop_slideshow_silently();
                if let Some(list) = self.list.as_mut()
                    && let Some(pos) = list.files().iter().position(|p| p == &target)
                {
                    let _ = list.jump(pos);
                    return self.begin_spread_load();
                }
                self.with_open_list(DocumentList::from_paths(vec![target], Some(0)))
            }
            Command::RemoveBookmark(index) if index < self.aux.bookmarks.len() => {
                self.aux.bookmarks.remove(index);
                vec![Effect::PersistBookmarks]
            }
            Command::CopyToPhotoFolder(slot) if (1..=20).contains(&slot) => {
                let (Some(dest), Some(src)) = (
                    self.config
                        .photo_folders
                        .get(usize::from(slot - 1))
                        .cloned(),
                    self.current_path(),
                ) else {
                    return Vec::new();
                };
                self.aux.osd_hint = Some(OsdHint::CopiedToFolder(dest.clone()));
                vec![Effect::CopyFileToFolder {
                    src,
                    dest_dir: dest,
                }]
            }
            Command::MoveToPhotoFolder(slot) if (1..=20).contains(&slot) => {
                let (Some(dest), Some(src)) = (
                    self.config
                        .photo_folders
                        .get(usize::from(slot - 1))
                        .cloned(),
                    self.current_path(),
                ) else {
                    return Vec::new();
                };
                vec![Effect::MoveFileToFolder {
                    src,
                    dest_dir: dest,
                }]
            }
            _ => Vec::new(),
        }
    }
}
