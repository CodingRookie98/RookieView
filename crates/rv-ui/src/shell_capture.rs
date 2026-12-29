// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 capture orchestration for clipboard image copy and visible-view save.

use super::*;
use crate::capture::{
    CapturedRgba8, VisibleGeometry, bgra_frame_to_rgba8, capture_primary_gpu_surface_frame,
    compose_visible_cpu_with_bg, render_primary_cpu_rgba8, surface_effects_from_snapshot,
    validate_capture_budget, visible_geometry,
};
use crate::presenter::{SurfaceFrame, SurfaceRenderEffects};
use rv_core::{
    ColorInfo, ColorManagementMode, DecodedImage, ImageTransform, ReadingMode, ResampleFilterKind,
};

/// Trigger-time frozen snapshot for full-resolution primary capture (`Ctrl+C`).
pub(super) struct PrimaryCapturePlan {
    pub(super) primary_id: LoadId,
    pub(super) primary_image: Arc<DecodedImage>,
    pub(super) transform: ImageTransform,
    pub(super) resample_filter: ResampleFilterKind,
    pub(super) effects: SurfaceRenderEffects,
    pub(super) host: Arc<dyn HostPlatform>,
    pub(super) transformer: PixelTransformFn,
    pub(super) has_gpu_provider: bool,
}

impl PrimaryCapturePlan {
    /// Execute the full-resolution CPU fallback pipeline (effects, color management, transform).
    pub(super) fn render_cpu(&self) -> Result<CapturedRgba8, String> {
        let host = Arc::clone(&self.host);
        let color_manager = move |pixels: &mut [u8],
                                  color: &ColorInfo,
                                  mode: ColorManagementMode,
                                  monitor: Option<&[u8]>| {
            host.apply_color_management_rgba8(pixels, color, mode, monitor);
        };
        render_primary_cpu_rgba8(
            &self.primary_image,
            self.transform,
            &self.effects,
            &color_manager,
            self.transformer,
        )
        .map_err(|err| err.to_string())
    }
}

/// Trigger-time frozen snapshot for CPU fallback visible-view compositing (`Ctrl+Alt+S`).
pub(super) struct VisibleCpuCapturePlan {
    primary_image: Arc<DecodedImage>,
    secondary_image: Option<Arc<DecodedImage>>,
    transform: ImageTransform,
    reading_mode: ReadingMode,
    effects: SurfaceRenderEffects,
    geometry: VisibleGeometry,
    canvas_bg: u32,
    checkerboard: bool,
    host: Arc<dyn HostPlatform>,
    transformer: PixelTransformFn,
}

impl VisibleCpuCapturePlan {
    fn render_cpu(self) -> Result<CapturedRgba8, String> {
        let host = Arc::clone(&self.host);
        let color_manager = move |pixels: &mut [u8],
                                  color: &ColorInfo,
                                  mode: ColorManagementMode,
                                  monitor: Option<&[u8]>| {
            host.apply_color_management_rgba8(pixels, color, mode, monitor);
        };
        let primary = render_primary_cpu_rgba8(
            &self.primary_image,
            self.transform,
            &self.effects,
            &color_manager,
            self.transformer,
        )
        .map_err(|err| err.to_string())?;
        let secondary = match (&self.secondary_image, self.reading_mode) {
            (Some(image), ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. }) => Some(
                render_primary_cpu_rgba8(
                    image,
                    self.transform,
                    &self.effects,
                    &color_manager,
                    self.transformer,
                )
                .map_err(|err| err.to_string())?,
            ),
            _ => None,
        };
        compose_visible_cpu_with_bg(
            &primary,
            secondary.as_ref(),
            self.reading_mode,
            self.geometry.zoom,
            self.geometry.pan_x,
            self.geometry.pan_y,
            self.geometry.phys_width,
            self.geometry.phys_height,
            self.canvas_bg,
            self.effects.transparency_bg_mode,
            self.checkerboard && self.effects.channel_view != rv_core::ColorChannelView::Alpha,
        )
        .map_err(|err| err.to_string())
    }
}

/// Frozen visible-view capture payload ready for background RGBA8 materialization.
pub(super) enum VisibleCaptureSource {
    GpuFrame(SurfaceFrame),
    CpuFallback(Box<VisibleCpuCapturePlan>),
}

impl VisibleCaptureSource {
    /// Materialize tightly packed RGBA8 pixels on a background executor thread.
    pub(super) fn into_rgba8(self) -> Result<CapturedRgba8, String> {
        match self {
            Self::GpuFrame(frame) => bgra_frame_to_rgba8(frame).map_err(|err| err.to_string()),
            Self::CpuFallback(plan) => plan.render_cpu(),
        }
    }
}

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

    /// Freeze trigger-time inputs for asynchronous full-resolution primary capture (`Ctrl+C`).
    pub(super) fn prepare_primary_capture(&self) -> Result<PrimaryCapturePlan, String> {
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
        validate_capture_budget(primary_image.width, primary_image.height)
            .map_err(|err| err.to_string())?;
        let (out_w, out_h) = transform.size_after(primary_image.width, primary_image.height);
        validate_capture_budget(out_w, out_h).map_err(|err| err.to_string())?;
        Ok(PrimaryCapturePlan {
            primary_id,
            primary_image,
            transform,
            resample_filter,
            effects,
            host: Arc::clone(&self.host),
            transformer: self.media.transformer,
            has_gpu_provider: self.render.presenter.has_provider(),
        })
    }

    /// Run the opaque-only GPU surface readback for a frozen primary capture plan.
    pub(super) fn capture_primary_gpu_surface(
        &mut self,
        plan: &PrimaryCapturePlan,
    ) -> Result<Option<SurfaceFrame>, String> {
        capture_primary_gpu_surface_frame(
            plan.primary_id,
            &plan.primary_image,
            plan.transform,
            plan.resample_filter,
            &plan.effects,
            &mut self.render.presenter,
        )
        .map_err(|err| err.to_string())
    }

    /// Freeze trigger-time inputs for asynchronous visible-view capture (`Ctrl+Alt+S`).
    ///
    /// Offloads BGRA->RGBA8 conversion and all CPU fallback rendering/compositing to the
    /// background executor while preserving the exact viewport snapshot at trigger time.
    pub(super) fn prepare_visible_capture(
        &mut self,
        window: &Window,
    ) -> Result<VisibleCaptureSource, String> {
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
        validate_capture_budget(geometry.phys_width, geometry.phys_height)
            .map_err(|err| err.to_string())?;
        validate_capture_budget(primary_image.width, primary_image.height)
            .map_err(|err| err.to_string())?;
        if matches!(
            reading_mode,
            ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. }
        ) && let Some(image) = &secondary_image
        {
            validate_capture_budget(image.width, image.height).map_err(|err| err.to_string())?;
        }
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
                Ok(frame) => return Ok(VisibleCaptureSource::GpuFrame(frame)),
                Err(err) => {
                    log::warn!("GPU visible capture failed, using CPU fallback: {err}");
                }
            }
        }
        Ok(VisibleCaptureSource::CpuFallback(Box::new(
            VisibleCpuCapturePlan {
                primary_image,
                secondary_image,
                transform,
                reading_mode,
                effects,
                geometry,
                canvas_bg,
                checkerboard,
                host: Arc::clone(&self.host),
                transformer: self.media.transformer,
            },
        )))
    }
}
