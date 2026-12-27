// SPDX-License-Identifier: GPL-3.0-only
//! Full-resolution primary capture routing between the GPU surface pass and straight-alpha CPU path.

use rv_core::{
    ColorInfo, ColorManagementMode, DecodedImage, ImageError, ImageTransform, LoadId, ReadingMode,
    ResampleFilterKind,
};

use crate::capture::{
    CapturedRgba8, bgra_frame_to_rgba8, decoded_has_transparency, render_primary_cpu_rgba8,
};
use crate::presenter::{GpuiFramePresenter, SurfaceRenderEffects, SurfaceRenderRequest};

/// Capture the full-resolution primary image, preferring the GPU surface pass only for opaque images.
///
/// The offscreen surface pass composites over an opaque canvas, so images with any non-opaque
/// pixel bypass it to preserve straight alpha. Opaque images keep the fast GPU path and fall
/// back to the CPU pipeline when the surface provider fails.
///
/// # Errors
///
/// Propagates image/color buffer validation and transformer failures.
#[expect(
    clippy::too_many_arguments,
    reason = "full-resolution capture composes primary image, transform, effects, presenter, color management and transformer"
)]
pub fn capture_primary_frame<C, T>(
    primary_id: LoadId,
    primary_image: &DecodedImage,
    transform: ImageTransform,
    resample_filter: ResampleFilterKind,
    effects: &SurfaceRenderEffects,
    presenter: &mut GpuiFramePresenter,
    color_manager: &C,
    transformer: T,
) -> Result<CapturedRgba8, ImageError>
where
    C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
    T: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
{
    if presenter.has_provider() && !decoded_has_transparency(primary_image) {
        let (out_w, out_h) = transform.size_after(primary_image.width, primary_image.height);
        let request = SurfaceRenderRequest {
            primary_id,
            primary: primary_image,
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
        match presenter.capture_surface_frame(&request, effects) {
            Ok(frame) => return bgra_frame_to_rgba8(frame),
            Err(err) => {
                log::warn!("GPU full-resolution capture failed, using CPU fallback: {err}");
            }
        }
    }
    render_primary_cpu_rgba8(
        primary_image,
        transform,
        effects,
        color_manager,
        transformer,
    )
}
