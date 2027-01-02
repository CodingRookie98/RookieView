// SPDX-License-Identifier: GPL-3.0-only
//! Session decode/viewport/dispatch helpers extracted from `session.rs`.

use std::borrow::Cow;
use std::time::{SystemTime, UNIX_EPOCH};

use super::*;
use crate::cli_overrides::SharedCliOverrides;
use crate::slideshow::SlideshowAdvance;

pub(super) fn initial_slideshow_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |duration| duration.as_nanos() as u64)
}

impl ViewerSession {
    pub(super) fn set_natural_or_archive_sort_mode(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::SetNaturalSortMode(m) => self.config.natural_sort_mode = m,
            Command::SetArchiveGroupMode(m) => self.config.archive_group_mode = m,
            _ => return Vec::new(),
        }
        self.resort_session_documents();
        let mut e = vec![Effect::PersistConfig];
        if !matches!(self.reading_mode, ReadingMode::Single) {
            e.extend(self.begin_spread_load());
        }
        e
    }

    pub(super) fn document_file_name<'a>(
        &'a self,
        list: Option<&'a DocumentList>,
    ) -> Option<Cow<'a, str>> {
        list.and_then(|list| list.primary_file_name(self.reading_mode))
            .or_else(|| self.memory_label.as_deref().map(Cow::Borrowed))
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

    pub(super) fn dispatch_v040_command(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::SetSlideshowRepeat(_)
            | Command::SetSlideshowShuffle(_)
            | Command::SetSlideshowTransition(_) => self.dispatch_slideshow_settings(cmd),
            Command::SetExternalEditorPath(path) => self.set_external_editor_path(path),
            Command::OpenMemoryImage { image, label } => self.open_memory_image(image, label),
            _ => Vec::new(),
        }
    }

    pub(super) fn dispatch_color_and_hdr(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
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
            Command::SetHdrOutputMode(mode) => {
                if self.config.hdr_output_mode == mode {
                    Vec::new()
                } else {
                    self.config.hdr_output_mode = mode;
                    vec![Effect::PersistConfig]
                }
            }
            Command::SetHdrPeakNitsOverride(nits) => {
                let normalized = crate::color::normalize_hdr_peak_nits_override(nits);
                if self.config.hdr_peak_nits_override == normalized {
                    Vec::new()
                } else {
                    self.config.hdr_peak_nits_override = normalized;
                    vec![Effect::PersistConfig]
                }
            }
            Command::SetHdrSdrWhiteNitsOverride(nits) => {
                let normalized = crate::color::normalize_hdr_sdr_white_nits_override(nits);
                if crate::color::canonical_opt_f32_bits(self.config.hdr_sdr_white_nits_override)
                    == crate::color::canonical_opt_f32_bits(normalized)
                {
                    Vec::new()
                } else {
                    self.config.hdr_sdr_white_nits_override = normalized;
                    vec![Effect::PersistConfig]
                }
            }
            Command::ResetHdrOverrides => {
                if self.config.hdr_peak_nits_override.is_none()
                    && self.config.hdr_sdr_white_nits_override.is_none()
                {
                    Vec::new()
                } else {
                    self.config.hdr_peak_nits_override = None;
                    self.config.hdr_sdr_white_nits_override = None;
                    vec![Effect::PersistConfig]
                }
            }
            Command::SetTransparencyBgMode(mode) => {
                if self.config.transparency_bg_mode == mode {
                    Vec::new()
                } else {
                    self.config.transparency_bg_mode = mode;
                    vec![Effect::PersistConfig]
                }
            }
            Command::SetImageAdjustments(adjustments) => {
                self.image_adjustments = adjustments.clamped();
                Vec::new()
            }
            Command::ResetImageAdjustments => {
                self.image_adjustments = ImageAdjustments::default();
                self.channel_view = ColorChannelView::Rgb;
                Vec::new()
            }
            Command::SetColorChannelView(view) => {
                self.channel_view = view;
                Vec::new()
            }
            Command::ResetColorChannelView => {
                self.channel_view = ColorChannelView::Rgb;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn alloc_load_id(&mut self) -> LoadId {
        let id = self.next_load_id;
        self.next_load_id = id.next();
        id
    }

    pub(super) fn current_primary_id(&self) -> Option<LoadId> {
        match &self.state {
            LoadState::Empty => None,
            LoadState::Loading(id) | LoadState::Ready { id, .. } | LoadState::Failed { id, .. } => {
                Some(*id)
            }
        }
    }

    pub(super) fn current_secondary_id(&self) -> Option<LoadId> {
        match &self.secondary_state {
            LoadState::Empty => None,
            LoadState::Loading(id) | LoadState::Ready { id, .. } | LoadState::Failed { id, .. } => {
                Some(*id)
            }
        }
    }

    pub(super) fn reset_image_context(&mut self) {
        self.startup_error = None;
        self.aux.metadata = None;
        self.aux.metadata_requested_for = None;
        self.aux.secondary_metadata = None;
        self.aux.secondary_metadata_requested_for = None;
        self.aux.osd_hint = None;
        self.memory_label = None;
        if matches!(self.aux.overlay, OverlayState::ContextMenu { .. }) {
            self.aux.overlay = OverlayState::None;
        }
        self.transform.reset();
        self.viewport.reset_for_new_image(0, 0);
    }

    pub(super) fn stop_animation(&mut self) {
        let generation = self.aux.animation.generation.wrapping_add(1);
        self.aux.animation = AnimationState {
            generation,
            ..AnimationState::default()
        };
    }

    pub(super) fn stop_slideshow_silently(&mut self) {
        if self.aux.slideshow.active {
            self.aux.slideshow.active = false;
            self.aux.slideshow.generation = self.aux.slideshow.generation.wrapping_add(1);
        }
    }

    pub(super) fn begin_spread_load(&mut self) -> Vec<Effect> {
        self.stop_animation();
        self.reset_image_context();

        let Some((primary_doc, secondary_doc)) = self.resolve_spread_docs() else {
            self.state = LoadState::Empty;
            self.secondary_state = LoadState::Empty;
            return Vec::new();
        };

        let id1 = self.alloc_load_id();
        self.state = LoadState::Loading(id1);
        let mut effects = vec![self.decode_effect(id1, primary_doc.clone())];
        if self.emit_metadata_on_load
            && let Some(path) = primary_doc.as_disk_path().map(Path::to_path_buf)
        {
            self.aux.metadata_requested_for = Some(id1);
            effects.push(Effect::ExtractMetadata { id: id1, path });
        }

        if let Some(sec_doc) = secondary_doc {
            let id2 = self.alloc_load_id();
            self.secondary_state = LoadState::Loading(id2);
            effects.push(self.decode_effect(id2, sec_doc.clone()));
            if self.emit_metadata_on_load
                && let Some(path) = sec_doc.as_disk_path().map(Path::to_path_buf)
            {
                self.aux.secondary_metadata_requested_for = Some(id2);
                effects.push(Effect::ExtractMetadata { id: id2, path });
            }
        } else {
            self.secondary_state = LoadState::Empty;
        }

        effects
    }

    fn decode_effect(&self, id: LoadId, doc: DocumentRef) -> Effect {
        match doc {
            DocumentRef::Disk(path) => Effect::Decode { id, path },
            DocumentRef::ArchiveMember { .. } => Effect::DecodeArchiveMember { id, doc },
        }
    }

    pub(super) fn resolve_spread_docs(&self) -> Option<(DocumentRef, Option<DocumentRef>)> {
        let list = self.list.as_ref()?;
        let (first_idx, second_idx) = list.spread_reading_indices(self.reading_mode)?;
        let first_doc = list.doc_at(first_idx)?.clone();
        let second_doc = second_idx.and_then(|idx| list.doc_at(idx).cloned());
        Some((first_doc, second_doc))
    }

    pub(super) fn resolve_spread_paths(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        let (first, second) = self.resolve_spread_docs()?;
        let first_path = first.as_disk_path()?.to_path_buf();
        Some((
            first_path,
            second.and_then(|doc| doc.as_disk_path().map(Path::to_path_buf)),
        ))
    }

    pub(super) fn current_path(&self) -> Option<PathBuf> {
        self.primary_doc()
            .and_then(DocumentRef::as_disk_path)
            .map(Path::to_path_buf)
    }

    pub(super) fn primary_doc(&self) -> Option<&DocumentRef> {
        self.list
            .as_ref()
            .and_then(|l| l.primary_doc(self.reading_mode))
    }

    pub(super) fn apply_slot_decode(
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

    pub(super) fn combined_display_dimensions(&self) -> Option<(u32, u32)> {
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

    pub(super) fn sync_viewport_dimensions(&mut self) {
        if let Some((width, height)) = self.combined_display_dimensions() {
            self.viewport.set_image(width, height);
        }
    }

    pub(super) fn schedule_anim_tick(&self, id: LoadId) -> Vec<Effect> {
        vec![Effect::ScheduleAnimTick {
            id,
            delay_ms: self.aux.animation.delay_ms.max(16),
        }]
    }

    pub(super) fn emit_osd(&mut self, hint: OsdHint) -> Vec<Effect> {
        self.aux.osd_hint = Some(hint.clone());
        vec![Effect::ShowOsd(hint)]
    }

    pub(super) fn dispatch_navigation(&mut self, cmd: Command) -> Vec<Effect> {
        let (policy, mode) = (self.config.nav_boundary, self.reading_mode);
        let Some(list) = self.list.as_mut() else {
            return Vec::new();
        };
        let outcome = match cmd {
            Command::NavNext => list.step_spread_with(1, mode, policy),
            Command::NavPrev => list.step_spread_with(-1, mode, policy),
            Command::NavStep(delta) => list.step_spread_with(delta, mode, policy),
            // Typed coverage: `first()`/`last_in_mode()` return `Option<&Path>` and silently
            // yield `None` for archive members even after mutating `current`.
            Command::NavFirst => list.first_in_mode(mode),
            Command::NavLast => list.last_in_mode(mode),
            Command::NavJump(index) => list
                .jump(index)
                .map(|path| NavOutcome::Moved(path.to_path_buf()))
                .unwrap_or(NavOutcome::Empty),
            _ => return Vec::new(),
        };
        match outcome {
            NavOutcome::HitFirst | NavOutcome::DocHitFirst => self.emit_osd(OsdHint::BoundaryFirst),
            NavOutcome::HitLast | NavOutcome::DocHitLast => self.emit_osd(OsdHint::BoundaryLast),
            NavOutcome::Empty => Vec::new(),
            _ => {
                self.stop_slideshow_silently();
                self.begin_spread_load()
            }
        }
    }

    pub(super) fn project_list_from_source(&mut self, anchor: Option<&DocumentRef>) {
        let Some(source) = self.source_docs.as_deref() else {
            return;
        };
        let (docs, index) = if self.config.group_paired_files {
            crate::grouping::collapse_paired_documents(
                source,
                anchor,
                self.config.grouping_preference,
            )
        } else {
            let idx = anchor
                .and_then(|target| source.iter().position(|candidate| candidate == target))
                .or_else(|| (!source.is_empty()).then_some(0));
            (source.to_vec(), idx)
        };
        self.list = Some(DocumentList::from_documents(docs, index));
    }

    pub(super) fn apply_grouping_config_change(&mut self) -> Vec<Effect> {
        let mut effects = vec![Effect::PersistConfig];
        if self.source_docs.is_some() {
            let prev_spread = self.resolve_spread_paths();
            let anchor = self.primary_doc().cloned();
            self.project_list_from_source(anchor.as_ref());
            if self.resolve_spread_paths() != prev_spread {
                effects.extend(self.begin_spread_load());
            }
        }
        effects
    }

    pub(super) fn sort_list_with_config(&mut self, list: &mut DocumentList) {
        list.sort_documents_with_meta(
            self.sort_order,
            self.config.natural_sort_mode,
            self.config.archive_group_mode,
            self.natural_comparator.as_ref(),
            self.date_taken_provider.as_deref(),
        );
    }

    /// Replace the current document list, always sorting it with the session's active sort
    /// order, natural-collation mode, archive-group mode, and injected comparator before loading.
    pub fn with_open_list_sorted(&mut self, mut list: DocumentList) -> Vec<Effect> {
        self.stop_slideshow_silently();
        self.stop_animation();
        self.sort_list_with_config(&mut list);
        self.open_list_inner(list)
    }

    pub(super) fn open_list_inner(&mut self, list: DocumentList) -> Vec<Effect> {
        let selected = list.current_doc().cloned();
        self.source_docs = Some(list.docs().to_vec());
        self.project_list_from_source(selected.as_ref());
        let has_current = self.list.as_ref().and_then(|l| l.current_doc()).is_some();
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

    pub(super) fn resort_session_documents(&mut self) {
        let anchor = self.primary_doc().cloned();
        if let Some(source_docs) = self.source_docs.take() {
            let mut full_list = DocumentList::from_documents(source_docs, None);
            self.sort_list_with_config(&mut full_list);
            self.source_docs = Some(full_list.docs().to_vec());
            self.project_list_from_source(anchor.as_ref());
        }
        if self.list.is_some() {
            let mut list = self.list.take();
            if let Some(ref mut list) = list {
                self.sort_list_with_config(list);
            }
            self.list = list;
        }
    }

    pub(super) fn set_sort_order(&mut self, order: SortOrder) -> Vec<Effect> {
        self.sort_order = order;
        self.config.sort_order = order;
        let mut effects = vec![Effect::PersistConfig];
        let prev_spread = self.resolve_spread_paths();
        let prev_primary = self.primary_doc().cloned();
        self.resort_session_documents();
        if (self.reading_mode != ReadingMode::Single && prev_spread != self.resolve_spread_paths())
            || prev_primary != self.primary_doc().cloned()
        {
            effects.extend(self.begin_spread_load());
        }
        effects
    }

    pub(super) fn set_reading_mode(&mut self, mode: ReadingMode) -> Vec<Effect> {
        self.reading_mode = mode;
        let effects = if self
            .list
            .as_ref()
            .and_then(DocumentList::current_doc)
            .is_some()
        {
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

    pub(super) fn dispatch_viewport(&mut self, cmd: Command) {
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

    pub(super) fn clear_zoom_percent_osd(&mut self) {
        if matches!(self.aux.osd_hint, Some(OsdHint::ZoomPercent(_))) {
            self.aux.osd_hint = None;
        }
    }

    pub(super) fn dispatch_transform(&mut self, cmd: Command) {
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

    pub(super) fn dispatch_animation(&mut self, cmd: Command) -> Vec<Effect> {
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

    pub(super) fn slideshow_tick_effect(&self) -> Effect {
        Effect::ScheduleSlideshowTick {
            interval_ms: u32::from(self.aux.slideshow.interval_secs.clamp(1, 9)) * 1000,
        }
    }

    pub(super) fn slideshow_position_span(&self) -> Option<(usize, usize)> {
        let list = self.list.as_ref()?;
        let current = list.spread_group_index(self.reading_mode)?;
        let len = list.spread_group_count(self.reading_mode);
        (len > 0).then_some((len, current))
    }

    pub(super) fn dispatch_slideshow_settings(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::SetSlideshowRepeat(enabled) => {
                self.config.slideshow_repeat = enabled;
                self.aux.slideshow.repeat = enabled;
                let mut effects = self.emit_osd(OsdHint::SlideshowRepeatChanged(enabled));
                effects.push(Effect::PersistConfig);
                effects
            }
            Command::SetSlideshowShuffle(enabled) => {
                self.config.slideshow_shuffle = enabled;
                self.aux.slideshow.shuffle = enabled;
                if self.aux.slideshow.active {
                    match self.slideshow_position_span() {
                        Some((len, current)) => {
                            self.aux.slideshow.prepare_shuffle_deck(len, current);
                        }
                        None => self.aux.slideshow.clear_shuffle_deck(),
                    }
                } else {
                    self.aux.slideshow.clear_shuffle_deck();
                }
                let mut effects = self.emit_osd(OsdHint::SlideshowShuffleChanged(enabled));
                effects.push(Effect::PersistConfig);
                effects
            }
            Command::SetSlideshowTransition(transition) => {
                self.config.slideshow_transition = transition;
                self.aux.slideshow.transition = transition;
                let mut effects = self.emit_osd(OsdHint::SlideshowTransitionChanged(transition));
                effects.push(Effect::PersistConfig);
                effects
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn set_external_editor_path(&mut self, path: Option<PathBuf>) -> Vec<Effect> {
        self.config.external_editor_path = path.filter(|path| !path.as_os_str().is_empty());
        vec![Effect::PersistConfig]
    }

    pub(super) fn open_memory_image(
        &mut self,
        image: Arc<DecodedImage>,
        label: String,
    ) -> Vec<Effect> {
        self.stop_slideshow_silently();
        self.stop_animation();
        self.reset_image_context();
        self.source_docs = None;
        self.list = None;
        self.memory_label = Some(label);
        let id = self.alloc_load_id();
        self.state = LoadState::Ready { id, image };
        self.secondary_state = LoadState::Empty;
        self.sync_viewport_dimensions();
        Vec::new()
    }

    pub(super) fn dispatch_slideshow(&mut self, cmd: Command) -> Vec<Effect> {
        match cmd {
            Command::SlideshowStart { interval_secs } => {
                let secs = interval_secs.clamp(1, 9);
                let generation = self.aux.slideshow.generation.wrapping_add(1);
                let seed = self
                    .slideshow_seed
                    .wrapping_add(generation.wrapping_mul(0x9E37_79B9_7F4A_7C15));
                self.aux.slideshow = SlideshowState::start(
                    secs,
                    self.config.slideshow_repeat,
                    self.config.slideshow_shuffle,
                    self.config.slideshow_transition,
                    seed,
                    generation,
                );
                if let Some((len, current)) = self.slideshow_position_span() {
                    self.aux.slideshow.prepare_shuffle_deck(len, current);
                }
                self.aux.osd_hint = Some(OsdHint::SlideshowStarted(secs));
                let mut effects = vec![self.slideshow_tick_effect()];
                if self.config.slideshow_interval_secs != secs {
                    self.config.slideshow_interval_secs = secs;
                    effects.push(Effect::PersistConfig);
                }
                effects
            }
            Command::SlideshowStop => {
                if self.aux.slideshow.active {
                    self.stop_slideshow_silently();
                    self.aux.osd_hint = Some(OsdHint::SlideshowStopped);
                }
                Vec::new()
            }
            Command::SlideshowTick if self.aux.slideshow.active => {
                let Some((len, current)) = self.slideshow_position_span() else {
                    self.stop_slideshow_silently();
                    return Vec::new();
                };
                match self.aux.slideshow.advance(len, current) {
                    SlideshowAdvance::MoveTo(target) => {
                        let mode = self.reading_mode;
                        let moved = self
                            .list
                            .as_mut()
                            .is_some_and(|list| list.jump_spread_group(target, mode).is_some());
                        if !moved {
                            self.stop_slideshow_silently();
                            return Vec::new();
                        }
                        let mut effects = self.begin_spread_load();
                        effects.push(self.slideshow_tick_effect());
                        effects
                    }
                    SlideshowAdvance::Stay => vec![self.slideshow_tick_effect()],
                    SlideshowAdvance::Stop => {
                        self.stop_slideshow_silently();
                        self.emit_osd(OsdHint::BoundaryLast)
                    }
                    SlideshowAdvance::Empty => {
                        self.stop_slideshow_silently();
                        Vec::new()
                    }
                }
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn toggle_exif_overlay(&mut self) -> Vec<Effect> {
        self.chrome.exif_visible = !self.chrome.exif_visible;
        if matches!(self.aux.overlay, OverlayState::Exif) {
            self.aux.overlay = OverlayState::None;
            return Vec::new();
        }
        self.aux.overlay = OverlayState::Exif;
        let mut effects = Vec::new();
        if let Some(primary) = self.primary_doc()
            && self.aux.metadata.is_none()
            && let Some(id) = self.current_primary_id()
            && self.aux.metadata_requested_for != Some(id)
            && let Some(path) = primary.as_disk_path().map(Path::to_path_buf)
        {
            self.aux.metadata_requested_for = Some(id);
            effects.push(Effect::ExtractMetadata { id, path });
        }
        if let Some((_, Some(secondary))) = self.resolve_spread_docs()
            && self.aux.secondary_metadata.is_none()
            && let Some(id2) = self.current_secondary_id()
            && self.aux.secondary_metadata_requested_for != Some(id2)
            && let Some(path) = secondary.as_disk_path().map(Path::to_path_buf)
        {
            self.aux.secondary_metadata_requested_for = Some(id2);
            effects.push(Effect::ExtractMetadata { id: id2, path });
        }
        effects
    }

    pub(super) fn dispatch_bookmarks_and_folders(&mut self, cmd: Command) -> Vec<Effect> {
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
                if let Some(list) = self.list.as_mut() {
                    if let Some(pos) = list
                        .docs()
                        .iter()
                        .position(|doc| doc.as_disk_path() == Some(target.as_path()))
                    {
                        let _ = list.jump(pos);
                        return self.begin_spread_load();
                    }
                    if self.config.group_paired_files
                        && let Some(source) = self.source_docs.as_deref()
                        && source
                            .iter()
                            .any(|doc| doc.as_disk_path() == Some(target.as_path()))
                    {
                        let selected_doc = DocumentRef::Disk(target.clone());
                        let (_, mapped_idx) = crate::grouping::collapse_paired_documents(
                            source,
                            Some(&selected_doc),
                            self.config.grouping_preference,
                        );
                        if let Some(pos) = mapped_idx
                            && pos < list.len()
                        {
                            let _ = list.jump(pos);
                            return self.begin_spread_load();
                        }
                    }
                }
                self.with_open_list(DocumentList::from_documents(
                    vec![DocumentRef::Disk(target)],
                    Some(0),
                ))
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

impl ViewerSession {
    /// Attach the pre-CLI-override disk baseline used to keep temporary `--profile` overrides
    /// out of persisted configuration.
    ///
    /// Pass the [`AppConfig`] loaded from disk before `--profile=classic|default` changed
    /// `input_profile`, `esc_action`, and `nav_boundary`. All three fields start masked:
    /// [`Self::config`] keeps the effective override values, while
    /// [`Self::config_for_persistence`] restores the on-disk baseline until the user
    /// explicitly chooses a value with `Command::SetInputProfile`, `Command::SetEscAction`,
    /// or `Command::SetNavBoundary`.
    #[must_use]
    pub fn with_cli_profile_overrides(mut self, baseline: &AppConfig) -> Self {
        self.set_cli_profile_overrides(baseline);
        self
    }

    /// Record (or replace) the pre-override CLI profile baseline in place.
    ///
    /// Calling this again masks all three profile fields anew and forgets earlier explicit
    /// choices for persistence purposes.
    pub fn set_cli_profile_overrides(&mut self, baseline: &AppConfig) {
        self.cli_overrides = Some(CliConfigOverrides::from_baseline(baseline));
    }

    /// Attach this session to the process-wide CLI `--profile` override tracker.
    ///
    /// The session starts with the tracker's remaining mask. Explicit Settings choices made
    /// in another window therefore stay released for this session, while fields that were
    /// never edited keep their temporary CLI values and remain shielded from persistence.
    pub fn with_shared_cli_profile_overrides(mut self, shared: &SharedCliOverrides) -> Self {
        self.set_shared_cli_profile_overrides(shared);
        self
    }

    /// Record (or replace) this session's override state from the shared tracker.
    ///
    /// Calling this again resets this session to the tracker's current remaining mask and
    /// forgets earlier explicit choices made in this session.
    pub fn set_shared_cli_profile_overrides(&mut self, shared: &SharedCliOverrides) {
        self.cli_overrides = Some(shared.session_overrides());
    }

    /// Stop shielding any field from persistence and forget the CLI profile baseline.
    pub fn clear_cli_profile_overrides(&mut self) {
        self.cli_overrides = None;
    }

    /// Returns `true` while any temporary CLI `--profile` field is still shielded from
    /// persistence.
    pub fn has_cli_profile_overrides(&self) -> bool {
        self.cli_overrides
            .as_ref()
            .is_some_and(CliConfigOverrides::has_active_overrides)
    }

    /// Return the configuration that may be persisted to `config.json`.
    ///
    /// Every non-profile field matches [`Self::config`] (update-check timestamps, failure
    /// backoff, `last_seen_version`, theme, other explicit Settings choices, ...).
    /// Profile-controlled fields still owned by an unedited CLI `--profile` override are
    /// restored to their pre-override on-disk baseline values; fields the user explicitly
    /// changed persist their new values. [`Self::config`] keeps returning the live effective
    /// configuration, including temporary CLI overrides.
    pub fn config_for_persistence(&self) -> AppConfig {
        let mut persisted = self.config.clone();
        if let Some(overrides) = &self.cli_overrides {
            overrides.resolve_persisted_profile_values(&mut persisted);
        }
        persisted
    }

    /// Apply the result of a successful on-disk rename to the session state.
    ///
    /// Updates the current document list in place (preserving order and current index),
    /// the full source list used for later re-sorting/grouping, and every bookmark whose path
    /// matched old_path. The loaded pixels, zoom, transform, and adjustments are untouched.
    /// Returns [Effect::PersistBookmarks] when a bookmark changed, otherwise no effects.
    pub fn apply_rename_result(
        &mut self,
        old_path: impl AsRef<Path>,
        new_path: impl AsRef<Path>,
    ) -> Vec<Effect> {
        let old_path = old_path.as_ref();
        let new_path = new_path.as_ref();
        if old_path == new_path || new_path.as_os_str().is_empty() {
            return Vec::new();
        }
        if let Some(source) = self.source_docs.as_mut() {
            for doc in source.iter_mut() {
                if doc.as_disk_path() == Some(old_path) {
                    *doc = DocumentRef::Disk(new_path.to_path_buf());
                }
            }
        }
        if let Some(list) = self.list.as_mut() {
            let matches: Vec<usize> = list
                .docs()
                .iter()
                .enumerate()
                .filter_map(|(index, doc)| (doc.as_disk_path() == Some(old_path)).then_some(index))
                .collect();
            for index in matches {
                let _ = list.rename_at(index, new_path.to_path_buf());
            }
        }
        let mut bookmarks_changed = false;
        for bookmark in &mut self.aux.bookmarks {
            if bookmark.path == old_path {
                bookmark.path = new_path.to_path_buf();
                bookmarks_changed = true;
            }
        }
        if bookmarks_changed {
            vec![Effect::PersistBookmarks]
        } else {
            Vec::new()
        }
    }
}
