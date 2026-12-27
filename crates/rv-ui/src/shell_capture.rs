// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 capture orchestration for clipboard image copy and visible-view save.

use super::*;
use crate::capture::{
    CapturedRgba8, bgra_frame_to_rgba8, compose_visible_cpu, render_primary_cpu_rgba8,
    surface_effects_from_snapshot, visible_geometry,
};
use rv_core::{ColorInfo, ColorManagementMode, DecodedImage, ReadingMode};

impl ViewerShell {
    pub(super) fn capture_active_primary_image(&self) -> Option<(LoadId, Arc<DecodedImage>)> {
        let snap = self.session.snapshot();
        let LoadState::Ready { id, image } = snap.state else {
            return None;
        };
        let primary = if let Some(anim) = &self.media_jobs.active_animation
            && anim.load_id == *id
            && let Some(frame) = &anim.current_frame
        {
            Arc::clone(frame)
        } else {
            Arc::clone(image)
        };
        Some((*id, primary))
    }

    /// Capture the full-resolution primary image with effects, color management and transform.
    pub(super) fn capture_primary_full_res(&mut self) -> Result<CapturedRgba8, String> {
        let Some((primary_id, primary_image)) = self.capture_active_primary_image() else {
            return Err("no image is displayed".to_owned());
        };
        let (transform, resample_filter, effects) = {
            let snap = self.session.snapshot();
            let mode = snap.config.color_management_mode;
            let monitor_icc = if mode == ColorManagementMode::Monitor {
                self.host.monitor_icc_profile()
            } else {
                None
            };
            (
                snap.transform,
                snap.config.resample_filter,
                surface_effects_from_snapshot(&snap, monitor_icc),
            )
        };
        let (out_w, out_h) = transform.size_after(primary_image.width, primary_image.height);
        if self.render.presenter.has_provider() {
            let request = SurfaceRenderRequest {
                primary_id,
                primary: primary_image.as_ref(),
                secondary: None,
                transform,
                reading_mode: ReadingMode::Single,
                zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
                phys_width: out_w,
                phys_height: out_h,
                filter: resample_filter,
                is_interacting: false,
                checkerboard: false,
                canvas_bg: 0,
            };
            match self
                .render
                .presenter
                .capture_surface_frame(&request, &effects)
            {
                Ok(frame) => return bgra_frame_to_rgba8(frame).map_err(|err| err.to_string()),
                Err(err) => {
                    log::warn!("GPU full-resolution capture failed, using CPU fallback: {err}");
                }
            }
        }
        let host = Arc::clone(&self.host);
        let color_manager = move |pixels: &mut [u8],
                                  color: &ColorInfo,
                                  mode: ColorManagementMode,
                                  monitor: Option<&[u8]>| {
            host.apply_color_management_rgba8(pixels, color, mode, monitor);
        };
        render_primary_cpu_rgba8(
            &primary_image,
            transform,
            &effects,
            &color_manager,
            self.media.transformer,
        )
        .map_err(|err| err.to_string())
    }

    /// Capture the current visible viewport (dual-page, zoom/pan, effects, color management).
    pub(super) fn capture_visible_view(
        &mut self,
        window: &Window,
    ) -> Result<CapturedRgba8, String> {
        let Some((primary_id, primary_image)) = self.capture_active_primary_image() else {
            return Err("no image is displayed".to_owned());
        };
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
        let scale_factor = window.scale_factor();
        let (secondary_id, secondary_image) = {
            let snap = self.session.snapshot();
            match snap.secondary_state {
                LoadState::Ready { id, image } => (Some(*id), Some(Arc::clone(image))),
                _ => (None, None),
            }
        };
        let (transform, resample_filter, reading_mode, effects, geometry, checkerboard, canvas_bg) = {
            let snap = self.session.snapshot();
            let mode = snap.config.color_management_mode;
            let monitor_icc = if mode == ColorManagementMode::Monitor {
                self.host.monitor_icc_profile()
            } else {
                None
            };
            let effects = surface_effects_from_snapshot(&snap, monitor_icc);
            let geometry = visible_geometry(&snap, view_w, view_h, scale_factor);
            let palette = ThemePalette::from_preference(snap.config.theme, self.os_is_dark);
            let checkerboard = format_has_alpha(primary_image.format);
            (
                snap.transform,
                snap.config.resample_filter,
                snap.document.reading_mode,
                effects,
                geometry,
                checkerboard,
                palette.canvas_bg,
            )
        };
        if self.render.presenter.has_provider() {
            let secondary = secondary_image
                .as_ref()
                .zip(secondary_id)
                .map(|(image, id)| (id, image.as_ref()));
            let request = SurfaceRenderRequest {
                primary_id,
                primary: primary_image.as_ref(),
                secondary,
                transform,
                reading_mode,
                zoom: geometry.zoom,
                pan_x: geometry.pan_x,
                pan_y: geometry.pan_y,
                phys_width: geometry.phys_width,
                phys_height: geometry.phys_height,
                filter: resample_filter,
                is_interacting: false,
                checkerboard,
                canvas_bg,
            };
            match self
                .render
                .presenter
                .capture_surface_frame(&request, &effects)
            {
                Ok(frame) => return bgra_frame_to_rgba8(frame).map_err(|err| err.to_string()),
                Err(err) => {
                    log::warn!("GPU visible capture failed, using CPU fallback: {err}");
                }
            }
        }
        let host = Arc::clone(&self.host);
        let color_manager = move |pixels: &mut [u8],
                                  color: &ColorInfo,
                                  mode: ColorManagementMode,
                                  monitor: Option<&[u8]>| {
            host.apply_color_management_rgba8(pixels, color, mode, monitor);
        };
        let primary = render_primary_cpu_rgba8(
            &primary_image,
            transform,
            &effects,
            &color_manager,
            self.media.transformer,
        )
        .map_err(|err| err.to_string())?;
        let secondary = match (&secondary_image, reading_mode) {
            (Some(image), ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. }) => Some(
                render_primary_cpu_rgba8(
                    image,
                    transform,
                    &effects,
                    &color_manager,
                    self.media.transformer,
                )
                .map_err(|err| err.to_string())?,
            ),
            _ => None,
        };
        compose_visible_cpu(
            &primary,
            secondary.as_ref(),
            reading_mode,
            geometry.zoom,
            geometry.pan_x,
            geometry.pan_y,
            geometry.phys_width,
            geometry.phys_height,
            canvas_bg,
        )
        .map_err(|err| err.to_string())
    }
}
