// SPDX-License-Identifier: GPL-3.0-only
//! Render implementation for `ViewerShell`, preserved as a pure move from `shell.rs`.

use super::*;
use gpui::{AnyElement, ObjectFit, RenderImage, WindowBackgroundAppearance};
use rv_core::{ActiveHdrPipeline, SlideshowTransition};

use crate::modes::slideshow_transition::{LayerRect, LayerVisual};
use crate::presenter::{NativeHdrSyncRequest, SurfaceRenderEffects};

impl Render for ViewerShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_modal_views(window, cx);
        self.sync_resource_lifecycle(cx);
        self.sync_title_if_changed(window);
        let _ = self.poll_surface_provider();
        // Fire the startup-first-frame hook on every first render path (empty screen,
        // loading/error, and image-ready) so post-update cleanup/seen marking never depend
        // on an image being loaded.
        if let Some(cb) = self.on_first_frame.take() {
            self.telemetry.mark("first_render_gate");
            cb();
        }

        let viewport = window.viewport_size();
        let view_w = if viewport.width.as_f32() > 0.0 {
            viewport.width.as_f32()
        } else {
            1200.0
        };
        let view_h = if viewport.height.as_f32() > 0.0 {
            viewport.height.as_f32()
        } else {
            800.0
        };
        if self.session.snapshot().viewport.viewport_size() != (view_w, view_h) {
            let _ = self.session.dispatch(Command::ViewResize {
                width: view_w,
                height: view_h,
            });
        }
        self.sync_overflow_menus_for_viewport(view_w);

        let palette =
            ThemePalette::from_preference(self.session.snapshot().config.theme, self.os_is_dark);
        let empty_text_color = palette.empty_text;
        let canvas_bg = palette.canvas_bg;
        let non_ready =
            classify_non_ready(&self.session.snapshot(), self.version, &self.translator);
        if let Some(action) = non_ready {
            let dropped = self.render.transition.cancel();
            Self::drop_transition_images(dropped, window);
            let base = match action {
                NonReadyLayer::Clear(msg) => {
                    let was_hdr =
                        self.render.presenter.active_hdr_pipeline() != ActiveHdrPipeline::SdrSrgb;
                    self.render.presenter.hide_native_hdr_underlay();
                    self.ui_state.hdr_display_caps.active_pipeline = ActiveHdrPipeline::SdrSrgb;
                    if was_hdr {
                        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                    }
                    self.evict_all_cached_ids();
                    self.clear_animation_state();
                    self.render.presenter.clear_and_drop(window);
                    self.render.presenter.release_offscreen_target();
                    self.render.last_render_key = None;
                    self.render.last_image_rect = None;
                    self.render.presented_primary_id = None;
                    msg.map(|text| render_empty_center(text, empty_text_color))
                }
                NonReadyLayer::LoadingOnly => None,
            };
            let snap = self.session.snapshot();
            return self.compose_layers(base, &snap, window, cx);
        }

        let snap = self.session.snapshot();
        let LoadState::Ready { id, image } = snap.state else {
            return self.compose_layers(None, &snap, window, cx);
        };
        let primary_id = *id;
        let primary_image = Arc::clone(image);
        let secondary = match snap.secondary_state {
            LoadState::Ready {
                id: sid,
                image: simg,
            } => Some((*sid, Arc::clone(simg))),
            _ => {
                if matches!(snap.secondary_state, LoadState::Empty)
                    && let Some(old_sec) = self.render.last_secondary_id.take()
                {
                    self.render.presenter.evict_image(old_sec);
                }
                None
            }
        };
        let (disp_w, disp_h) = snap.viewport.display_size();
        let (off_x, off_y) = snap.viewport.offset();
        let zoom = snap.viewport.zoom();
        let transform = snap.transform;
        let reading_mode = snap.document.reading_mode;
        let filter = snap.config.resample_filter;

        let (active_primary_image, anim_frame_seq) = if let Some(anim) =
            &self.media_jobs.active_animation
            && anim.load_id == primary_id
            && let Some(frame_img) = &anim.current_frame
        {
            (Arc::clone(frame_img), anim.frame_seq)
        } else {
            (primary_image, 0)
        };

        let (phys_w, phys_h) = physical_viewport_size(view_w, view_h, window.scale_factor());
        let scale = if view_w > 0.0 {
            phys_w as f32 / view_w
        } else {
            window.scale_factor().max(1.0)
        };
        let phys_zoom = zoom * scale;
        let phys_pan_x = off_x * scale;
        let phys_pan_y = off_y * scale;
        let checkerboard = format_has_alpha(active_primary_image.format);
        let color_management_mode = snap.config.color_management_mode;
        let monitor_icc = if color_management_mode == rv_core::ColorManagementMode::Monitor {
            self.host.monitor_icc_profile()
        } else {
            None
        };
        let surface_effects = SurfaceRenderEffects {
            image_filter: snap.config.image_filter,
            adjustments: snap.effects.adjustments,
            tone_map_operator: snap.config.tone_map_operator,
            color_management_mode,
            monitor_icc,
            transparency_bg_mode: snap.config.transparency_bg_mode,
            channel_view: snap.effects.channel_view,
        };
        let hdr_output_mode = snap.config.hdr_output_mode;
        let hdr_peak_nits_override = snap.config.hdr_peak_nits_override;
        let hdr_sdr_white_nits_override = snap.config.hdr_sdr_white_nits_override;
        let prev_hdr_pipeline = self.render.presenter.active_hdr_pipeline();
        let hdr_req = SurfaceRenderRequest {
            primary_id,
            primary: &active_primary_image,
            secondary: secondary.as_ref().map(|(sid, simg)| (*sid, simg.as_ref())),
            transform,
            reading_mode,
            zoom: phys_zoom,
            pan_x: phys_pan_x,
            pan_y: phys_pan_y,
            phys_width: phys_w,
            phys_height: phys_h,
            filter,
            is_interacting: self.render.is_interacting,
            checkerboard,
            canvas_bg,
        };
        let active_hdr_pipeline = if self.render.presenter.has_provider() {
            let p = self
                .render
                .presenter
                .sync_native_hdr_state(NativeHdrSyncRequest {
                    window_visible: true,
                    scene: &hdr_req,
                    effects: &surface_effects,
                    hdr_output_mode,
                    hdr_peak_nits_override,
                    hdr_sdr_white_nits_override,
                });
            self.ui_state.hdr_display_caps = self.render.presenter.hdr_display_capabilities();
            p
        } else {
            ActiveHdrPipeline::SdrSrgb
        };
        if active_hdr_pipeline != prev_hdr_pipeline {
            let appearance = if active_hdr_pipeline == ActiveHdrPipeline::SdrSrgb {
                WindowBackgroundAppearance::Opaque
            } else {
                WindowBackgroundAppearance::Transparent
            };
            window.set_background_appearance(appearance);
        }

        let key = SurfaceRenderKey::new(
            primary_id,
            secondary.as_ref().map(|(sid, _)| *sid),
            anim_frame_seq,
            transform,
            reading_mode,
            phys_zoom,
            phys_pan_x,
            phys_pan_y,
            phys_w,
            phys_h,
            filter,
            self.render.is_interacting,
            checkerboard,
            canvas_bg,
            self.render.presenter.has_provider(),
            surface_effects.clone(),
        )
        .with_hdr_state(
            hdr_output_mode,
            hdr_peak_nits_override,
            hdr_sdr_white_nits_override,
            active_hdr_pipeline,
        );

        if active_hdr_pipeline != ActiveHdrPipeline::SdrSrgb {
            self.telemetry.schedule_first_frame(window);
            self.render.rendered_via_surface = true;
            self.render.last_render_key = Some(key);
            self.render.presented_primary_id = Some(primary_id);
            self.render.last_image_rect = Some(LayerRect {
                left: 0.0,
                top: 0.0,
                width: view_w,
                height: view_h,
            });
            return self.compose_layers(None, &snap, window, cx);
        }

        let mut retained_old: Option<Arc<RenderImage>> = None;
        let render_image = if self.render.last_render_key.as_ref() == Some(&key)
            && let Some(active) = self.render.presenter.active_image()
        {
            Arc::clone(active)
        } else {
            let render_started = Instant::now();
            let gpu_res = if self.render.presenter.has_provider() {
                let req = SurfaceRenderRequest {
                    primary_id,
                    primary: &active_primary_image,
                    secondary: secondary.as_ref().map(|(sid, simg)| (*sid, simg.as_ref())),
                    transform,
                    reading_mode,
                    zoom: phys_zoom,
                    pan_x: phys_pan_x,
                    pan_y: phys_pan_y,
                    phys_width: phys_w,
                    phys_height: phys_h,
                    filter,
                    is_interacting: self.render.is_interacting,
                    checkerboard,
                    canvas_bg,
                };
                match self.render.presenter.present_surface_with_effects(
                    &req,
                    surface_effects.clone(),
                    |old| {
                        retained_old = Some(old);
                    },
                ) {
                    Ok(img) => {
                        self.render.rendered_via_surface = true;
                        Some(Ok(img))
                    }
                    Err(gpu_err) => {
                        log::warn!("GPU render failed, falling back to CPU: {gpu_err}");
                        None
                    }
                }
            } else {
                None
            };
            let result = match gpu_res {
                Some(res) => res,
                None => {
                    self.render.rendered_via_surface = false;
                    let host_for_color = Arc::clone(&self.host);
                    self.render.presenter.present_fallback_with_effects(
                        primary_id,
                        &active_primary_image,
                        transform,
                        &surface_effects,
                        move |pixels: &mut [u8],
                              color: &rv_core::ColorInfo,
                              mode: rv_core::ColorManagementMode,
                              monitor: Option<&[u8]>| {
                            host_for_color
                                .apply_color_management_rgba8(pixels, color, mode, monitor);
                        },
                        self.media.transformer,
                        |old| {
                            retained_old = Some(old);
                        },
                    )
                }
            };

            match result {
                Ok(img) => {
                    self.render.last_render_key = Some(key);
                    let transition_kind = snap.playback.slideshow.transition;
                    let primary_changed = self.render.presented_primary_id != Some(primary_id);
                    if let Some(outgoing) = retained_old {
                        if snap.playback.slideshow.active
                            && primary_changed
                            && transition_kind != SlideshowTransition::None
                        {
                            let incoming_rect = LayerRect {
                                left: if self.render.rendered_via_surface {
                                    0.0
                                } else {
                                    off_x
                                },
                                top: if self.render.rendered_via_surface {
                                    0.0
                                } else {
                                    off_y
                                },
                                width: if self.render.rendered_via_surface {
                                    view_w
                                } else {
                                    disp_w
                                },
                                height: if self.render.rendered_via_surface {
                                    view_h
                                } else {
                                    disp_h
                                },
                            };
                            let outgoing_rect =
                                self.render.last_image_rect.unwrap_or(incoming_rect);
                            let dropped = self.render.transition.begin(
                                transition_kind,
                                outgoing,
                                outgoing_rect,
                                Instant::now(),
                            );
                            Self::drop_transition_images(dropped, window);
                        } else {
                            let _ = window.drop_image(outgoing);
                            let dropped = self.render.transition.cancel();
                            Self::drop_transition_images(dropped, window);
                        }
                    }
                    self.render.presented_primary_id = Some(primary_id);
                    if rv_timing_enabled() {
                        let frame_ms = render_started.elapsed().as_secs_f64() * 1000.0;
                        let backend = if self.render.rendered_via_surface {
                            self.render.backend_name.as_str()
                        } else {
                            "cpu-fallback"
                        };
                        eprintln!("[rv-render] backend={backend} frame_ms={frame_ms:.3}");
                    }
                    img
                }
                Err(err) => {
                    if let Some(old) = retained_old.take() {
                        let _ = window.drop_image(old);
                    }
                    let dropped = self.render.transition.cancel();
                    Self::drop_transition_images(dropped, window);
                    let msg = crate::error_format::format_image_error(&err, &self.translator);
                    return self.compose_layers(
                        Some(render_empty_center(msg, empty_text_color)),
                        &snap,
                        window,
                        cx,
                    );
                }
            }
        };

        self.telemetry.schedule_first_frame(window);
        let (lx, ly, lw, lh) = if self.render.rendered_via_surface {
            (0.0, 0.0, view_w, view_h)
        } else {
            (off_x, off_y, disp_w, disp_h)
        };
        let incoming_rect = LayerRect {
            left: lx,
            top: ly,
            width: lw,
            height: lh,
        };
        self.render.last_image_rect = Some(incoming_rect);
        let invalid_transition = !snap.playback.slideshow.active
            || snap.playback.slideshow.transition == SlideshowTransition::None
            || self
                .render
                .transition
                .active_kind()
                .is_some_and(|kind| kind != snap.playback.slideshow.transition);
        if invalid_transition {
            let dropped = self.render.transition.cancel();
            Self::drop_transition_images(dropped, window);
        }
        let step = self
            .render
            .transition
            .advance(Instant::now(), incoming_rect, view_w);
        let visual = step.visual;
        Self::drop_transition_images(step.dropped, window);
        let base_layer = if let Some(visual) = visual {
            let mut container = div().absolute().inset_0();
            if let Some(outgoing_visual) = visual.outgoing
                && let Some(outgoing_image) = self.render.transition.outgoing()
            {
                container = container.child(transition_layer(
                    Arc::clone(outgoing_image),
                    outgoing_visual,
                ));
            }
            if let Some(incoming_visual) = visual.incoming {
                container =
                    container.child(transition_layer(Arc::clone(&render_image), incoming_visual));
            }
            window.request_animation_frame();
            container.into_any_element()
        } else {
            let source: ImageSource = render_image.into();
            div()
                .absolute()
                .left(px(lx))
                .top(px(ly))
                .w(px(lw))
                .h(px(lh))
                .child(img(source).size_full())
                .into_any_element()
        };

        self.compose_layers(Some(base_layer), &snap, window, cx)
    }
}

fn transition_layer(image: Arc<RenderImage>, visual: LayerVisual) -> AnyElement {
    let rect = visual.rect;
    let source: ImageSource = image.into();
    div()
        .absolute()
        .left(px(rect.left))
        .top(px(rect.top))
        .w(px(rect.width))
        .h(px(rect.height))
        .opacity(visual.opacity)
        .child(img(source).size_full().object_fit(ObjectFit::Fill))
        .into_any_element()
}

#[cfg(test)]
mod lifecycle_tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::super::shell_thumbnails::{
        PrefetchCacheScope, THUMBNAIL_IDLE_RETAIN_BYTES, THUMBNAIL_IDLE_TRIM_DELAY,
        ThumbnailIdleTracker, ThumbnailIdleTransition, apply_thumbnail_idle_trim,
        clear_prefetch_cache_on_scope_change, resolve_snapshot_directory,
    };
    use super::super::{NeighborPrefetcher, ThumbnailFrame, ThumbnailProvider};
    use rv_core::DecodedImage;

    struct RecordingThumbnailProvider {
        trim_limits: Mutex<Vec<usize>>,
    }

    impl RecordingThumbnailProvider {
        fn new() -> Self {
            Self {
                trim_limits: Mutex::new(Vec::new()),
            }
        }

        fn trim_limits(&self) -> Vec<usize> {
            self.trim_limits.lock().expect("lock trim limits").clone()
        }
    }

    impl ThumbnailProvider for RecordingThumbnailProvider {
        fn request_window(&self, _generation: u64, _paths: Vec<PathBuf>) {}

        fn get_if_ready(&self, _path: &Path) -> Option<ThumbnailFrame> {
            None
        }

        fn cancel_older_than(&self, _generation: u64) {}

        fn trim_to(&self, max_bytes: usize) {
            self.trim_limits
                .lock()
                .expect("lock trim limits")
                .push(max_bytes);
        }
    }

    struct RecordingPrefetcher {
        clears: AtomicUsize,
    }

    impl RecordingPrefetcher {
        fn new() -> Self {
            Self {
                clears: AtomicUsize::new(0),
            }
        }

        fn clears(&self) -> usize {
            self.clears.load(Ordering::SeqCst)
        }
    }

    impl NeighborPrefetcher for RecordingPrefetcher {
        fn request_neighbors(&self, _generation: u64, _paths: Vec<PathBuf>) {}

        fn take_if_ready(&self, _path: &Path) -> Option<Arc<DecodedImage>> {
            None
        }

        fn cancel_older_than(&self, _generation: u64) {}

        fn clear(&self) {
            self.clears.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn thumbnail_idle_timer_trims_after_close_and_is_cancelled_by_reopen() {
        assert_eq!(THUMBNAIL_IDLE_TRIM_DELAY, Duration::from_secs(30));
        assert_eq!(THUMBNAIL_IDLE_RETAIN_BYTES, 8 * 1024 * 1024);
        let provider = RecordingThumbnailProvider::new();
        let mut tracker = ThumbnailIdleTracker::default();
        assert_eq!(
            tracker.on_file_navigator_visibility(false),
            ThumbnailIdleTransition::None
        );
        assert_eq!(
            tracker.on_file_navigator_visibility(true),
            ThumbnailIdleTransition::CancelTimer
        );
        let ThumbnailIdleTransition::StartTimer(first_gen) =
            tracker.on_file_navigator_visibility(false)
        else {
            panic!("closing FileNavigator must start the idle timer");
        };

        assert_eq!(
            tracker.on_file_navigator_visibility(true),
            ThumbnailIdleTransition::CancelTimer
        );
        assert!(!apply_thumbnail_idle_trim(
            &mut tracker,
            first_gen,
            Some(&provider)
        ));
        assert!(
            provider.trim_limits().is_empty(),
            "reopening FileNavigator cancels the pending trim"
        );

        let ThumbnailIdleTransition::StartTimer(second_gen) =
            tracker.on_file_navigator_visibility(false)
        else {
            panic!("second close must start a fresh idle timer");
        };
        assert_ne!(first_gen, second_gen);
        assert!(!apply_thumbnail_idle_trim(
            &mut tracker,
            first_gen,
            Some(&provider)
        ));
        assert!(
            provider.trim_limits().is_empty(),
            "stale timer generation must not trim after reopen"
        );
        assert!(apply_thumbnail_idle_trim(
            &mut tracker,
            second_gen,
            Some(&provider)
        ));
        assert_eq!(provider.trim_limits(), vec![8 * 1024 * 1024]);
        assert!(!apply_thumbnail_idle_trim(
            &mut tracker,
            second_gen,
            Some(&provider)
        ));
        assert_eq!(
            provider.trim_limits(),
            vec![8 * 1024 * 1024],
            "each idle deadline trims at most once"
        );
    }

    #[test]
    fn prefetch_scope_clears_only_on_directory_change_or_empty_transition() {
        let dir_a = Path::new("photos/a");
        let dir_b = Path::new("photos/b");
        let pool = RecordingPrefetcher::new();
        let mut scope = PrefetchCacheScope::new(Some(dir_a.to_path_buf()));
        assert!(!clear_prefetch_cache_on_scope_change(
            &mut scope,
            Some(&pool),
            Some(dir_a),
            false,
        ));
        assert_eq!(pool.clears(), 0);

        assert!(clear_prefetch_cache_on_scope_change(
            &mut scope,
            Some(&pool),
            Some(dir_b),
            false,
        ));
        assert_eq!(pool.clears(), 1);
        assert!(!clear_prefetch_cache_on_scope_change(
            &mut scope,
            Some(&pool),
            Some(dir_b),
            false,
        ));
        assert_eq!(pool.clears(), 1);

        assert!(clear_prefetch_cache_on_scope_change(
            &mut scope,
            Some(&pool),
            Some(dir_b),
            true,
        ));
        assert_eq!(pool.clears(), 2);
        assert!(!clear_prefetch_cache_on_scope_change(
            &mut scope,
            Some(&pool),
            Some(dir_b),
            true,
        ));
        assert_eq!(pool.clears(), 2);

        assert!(!clear_prefetch_cache_on_scope_change(
            &mut scope,
            Some(&pool),
            Some(dir_a),
            false,
        ));
        assert_eq!(
            pool.clears(),
            2,
            "first directory after an empty transition is already cleared"
        );

        let mut seeded = PrefetchCacheScope::new(Some(dir_a.to_path_buf()));
        assert!(!clear_prefetch_cache_on_scope_change(
            &mut seeded,
            Some(&pool),
            Some(dir_a),
            false,
        ));
        assert_eq!(
            pool.clears(),
            2,
            "initial directory seeds scope without discarding startup prefetch"
        );
        assert!(clear_prefetch_cache_on_scope_change(
            &mut seeded,
            Some(&pool),
            Some(dir_b),
            false,
        ));
        assert_eq!(pool.clears(), 3);

        let mut bare = PrefetchCacheScope::default();
        assert!(!clear_prefetch_cache_on_scope_change(
            &mut bare,
            None,
            Some(dir_a),
            false,
        ));
        assert!(clear_prefetch_cache_on_scope_change(
            &mut bare,
            None,
            Some(dir_b),
            false,
        ));
    }

    #[test]
    fn snapshot_directory_prefers_current_path_parent_then_first_file() {
        let current = PathBuf::from("photos/a/current.png");
        let files = vec![PathBuf::from("photos/a/other.png")];
        assert_eq!(
            resolve_snapshot_directory(Some(&current), &files),
            Some(PathBuf::from("photos/a"))
        );
        assert_eq!(
            resolve_snapshot_directory(None, &files),
            Some(PathBuf::from("photos/a"))
        );
        assert_eq!(
            resolve_snapshot_directory(Some(Path::new("bare.png")), &[]),
            None
        );
        assert_eq!(resolve_snapshot_directory(None, &[]), None);
    }
}
