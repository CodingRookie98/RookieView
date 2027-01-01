// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 capture pipeline: full-resolution clipboard image, visible-view save, and CPU fallback.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rv_core::{
    ColorChannelView, ColorInfo, ColorManagementMode, DecodedImage, ImageError, ImageFilterKind,
    ImageTransform, PixelBuffer, ReadingMode, TransferFunction, TransparencyBgMode, ViewSnapshot,
    half_to_f32,
};

#[path = "capture_filter.rs"]
mod capture_filter;

use crate::presenter::{SurfaceFrame, SurfaceRenderEffects};

pub use crate::capture_primary::capture_primary_frame;
pub use crate::capture_primary::capture_primary_gpu_surface_frame;

/// Maximum pixel count permitted for a single capture frame (aligned with `rv-core` 50 MP limit).
pub const MAX_CAPTURE_PIXELS: u64 = 50_000_000;

/// Maximum tightly packed RGBA8 byte size permitted for a single capture frame (`50_000_000 * 4`).
pub const MAX_CAPTURE_RGBA8_BYTES: usize = 200_000_000;

/// Maximum number of float rows retained simultaneously by the streaming capture filter.
pub const MAX_FILTER_RING_ROWS: usize = 5;

/// Maximum byte budget permitted for the rolling float filter ring buffer (64 MiB).
pub const MAX_FILTER_RING_BYTES: usize = 64 * 1024 * 1024;

pub(crate) fn try_alloc_zeroed<T: Copy>(
    len: usize,
    zero: T,
    label: &str,
) -> Result<Vec<T>, ImageError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len).map_err(|err| {
        ImageError::TooLarge(format!(
            "failed to allocate {label} ({len} elements): {err}"
        ))
    })?;
    buf.resize(len, zero);
    Ok(buf)
}

/// Validate that the rolling filter ring buffer for `width` and `filter` fits [`MAX_FILTER_RING_BYTES`].
///
/// # Errors
///
/// Returns [`ImageError::TooLarge`] on arithmetic overflow or when the ring exceeds 64 MiB.
pub fn validate_filter_ring_budget(
    width: u32,
    filter: ImageFilterKind,
) -> Result<usize, ImageError> {
    let ring_rows = capture_filter_ring_rows(filter);
    if ring_rows == 0 {
        return Ok(0);
    }
    let elems = (width as usize).checked_mul(ring_rows).ok_or_else(|| {
        ImageError::TooLarge(format!("capture filter ring overflow for width {width}"))
    })?;
    let bytes = elems
        .checked_mul(std::mem::size_of::<[f32; 4]>())
        .ok_or_else(|| {
            ImageError::TooLarge(format!(
                "capture filter ring byte overflow for width {width}"
            ))
        })?;
    if bytes > MAX_FILTER_RING_BYTES {
        return Err(ImageError::TooLarge(format!(
            "capture filter ring {bytes} bytes exceeds budget {MAX_FILTER_RING_BYTES} for width {width}"
        )));
    }
    Ok(bytes)
}

/// Owned RGBA8 capture frame ready for clipboard export or atomic save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedRgba8 {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Tightly packed, non-premultiplied RGBA8 pixels.
    pub rgba8: Vec<u8>,
}

impl CapturedRgba8 {
    /// Validate dimensions and buffer length for a capture frame.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Decode`] for zero dimensions or a mismatched buffer length and
    /// [`ImageError::TooLarge`] when dimensions exceed the capture memory budget or overflow.
    pub fn from_parts(width: u32, height: u32, rgba8: Vec<u8>) -> Result<Self, ImageError> {
        let expected = validate_capture_budget(width, height)?;
        if rgba8.len() != expected {
            return Err(ImageError::Decode(format!(
                "invalid RGBA8 capture length for {width}x{height}: expected {expected} bytes, got {}",
                rgba8.len()
            )));
        }
        Ok(Self {
            width,
            height,
            rgba8,
        })
    }

    /// Borrow tightly packed RGBA8 pixels.
    pub fn as_slice(&self) -> &[u8] {
        &self.rgba8
    }

    /// Consume into `(width, height, rgba8)`.
    pub fn into_parts(self) -> (u32, u32, Vec<u8>) {
        (self.width, self.height, self.rgba8)
    }
}

/// Physical viewport geometry used to capture the currently visible view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibleGeometry {
    /// Physical viewport width.
    pub phys_width: u32,
    /// Physical viewport height.
    pub phys_height: u32,
    /// Physical zoom relative to original image pixels.
    pub zoom: f32,
    /// Physical horizontal pan offset.
    pub pan_x: f32,
    /// Physical vertical pan offset.
    pub pan_y: f32,
}

/// Validate non-zero dimensions and enforce the explicit capture memory budget before allocation.
///
/// Rejects zero dimensions with [`ImageError::Decode`] and frames exceeding [`MAX_CAPTURE_PIXELS`]
/// (`50_000_000` pixels) or [`MAX_CAPTURE_RGBA8_BYTES`] (`200_000_000` RGBA8 bytes) with
/// [`ImageError::TooLarge`].
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for zero dimensions and [`ImageError::TooLarge`] when the frame
/// overflows or exceeds the capture budget.
pub fn validate_capture_budget(width: u32, height: u32) -> Result<usize, ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Decode(format!(
            "invalid capture dimensions: {width}x{height}"
        )));
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or_else(|| {
            ImageError::TooLarge(format!("capture dimensions overflow: {width}x{height}"))
        })?;
    if pixels > MAX_CAPTURE_PIXELS {
        return Err(ImageError::TooLarge(format!(
            "capture dimensions {width}x{height} = {pixels} pixels exceed the \
             {MAX_CAPTURE_PIXELS}-pixel limit ({MAX_CAPTURE_RGBA8_BYTES} RGBA8 bytes)"
        )));
    }
    pixels
        .checked_mul(4)
        .and_then(|bytes| usize::try_from(bytes).ok())
        .filter(|&bytes| bytes <= MAX_CAPTURE_RGBA8_BYTES)
        .ok_or_else(|| {
            ImageError::TooLarge(format!(
                "capture buffer for {width}x{height} exceeds the \
                 {MAX_CAPTURE_RGBA8_BYTES}-byte capture budget"
            ))
        })
}

/// Number of rolling `[f32; 4]` scratch rows needed for `filter` (`0` for `None`, `3` for
/// `Soften`, `5` for `SoftenAndSharpen`).
pub const fn capture_filter_ring_rows(filter: ImageFilterKind) -> usize {
    match filter {
        ImageFilterKind::None => 0,
        ImageFilterKind::Soften => 3,
        ImageFilterKind::SoftenAndSharpen => 5,
    }
}

/// Whether any pixel in `image` has alpha below full opacity.
///
/// The full-resolution GPU surface pass composites over an opaque canvas, so transparent
/// images must take the straight-alpha CPU pipeline instead of that path.
pub fn decoded_has_transparency(image: &DecodedImage) -> bool {
    match &image.pixels {
        PixelBuffer::Rgba8(bytes) => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] < u8::MAX),
        PixelBuffer::Rgba16F(words) => words.as_chunks::<4>().0.iter().any(|pixel| {
            let alpha = half_to_f32(pixel[3]);
            !alpha.is_finite() || alpha < 1.0
        }),
    }
}

/// Build render effects from the session snapshot, mirroring the live render path.
///
/// The monitor ICC profile is retained only for [`ColorManagementMode::Monitor`].
pub fn surface_effects_from_snapshot(
    snap: &ViewSnapshot<'_>,
    monitor_icc: Option<Arc<[u8]>>,
) -> SurfaceRenderEffects {
    let color_management_mode = snap.config.color_management_mode;
    SurfaceRenderEffects {
        image_filter: snap.config.image_filter,
        adjustments: snap.effects.adjustments,
        tone_map_operator: snap.config.tone_map_operator,
        color_management_mode,
        monitor_icc: if color_management_mode == ColorManagementMode::Monitor {
            monitor_icc
        } else {
            None
        },
        transparency_bg_mode: snap.config.transparency_bg_mode,
        channel_view: snap.effects.channel_view,
    }
}

/// Compute physical viewport geometry using the same formulas as the live renderer.
pub fn visible_geometry(
    snap: &ViewSnapshot<'_>,
    view_w: f32,
    view_h: f32,
    scale_factor: f32,
) -> VisibleGeometry {
    let (phys_width, phys_height) =
        crate::presenter::physical_viewport_size(view_w, view_h, scale_factor);
    let scale = if view_w > 0.0 && view_w.is_finite() {
        phys_width as f32 / view_w
    } else {
        if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        }
    };
    let (offset_x, offset_y) = snap.viewport.offset();
    VisibleGeometry {
        phys_width,
        phys_height,
        zoom: snap.viewport.zoom() * scale,
        pan_x: offset_x * scale,
        pan_y: offset_y * scale,
    }
}

/// Suggested filename for saving the current visible view; always defaults to PNG.
pub fn suggest_visible_save_name(snap: &ViewSnapshot<'_>) -> String {
    if snap.document.is_archive_session
        && let Some(stem) = crate::archive_flow::archive_friendly_save_stem(snap)
    {
        return format!("{stem}-visible.png");
    }
    let stem = snap
        .document
        .file_name
        .as_deref()
        .and_then(|name| Path::new(name).file_stem())
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("clipboard");
    format!("{stem}-visible.png")
}

/// Directory used to seed the visible-view save prompt.
pub fn visible_prompt_directory(snap: &ViewSnapshot<'_>) -> PathBuf {
    if let Some(parent) = snap
        .document
        .current_path
        .and_then(Path::parent)
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        return parent.to_path_buf();
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Convert a BGRA8 surface frame from the renderer into an RGBA8 capture frame.
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for zero dimensions or invalid buffer length and
/// [`ImageError::TooLarge`] when dimensions exceed the capture budget or overflow.
pub fn bgra_frame_to_rgba8(frame: SurfaceFrame) -> Result<CapturedRgba8, ImageError> {
    let expected = validate_capture_budget(frame.width, frame.height)?;
    if frame.bgra8.len() != expected {
        return Err(ImageError::Decode(format!(
            "invalid BGRA8 frame for {}x{}: expected {expected} bytes, got {}",
            frame.width,
            frame.height,
            frame.bgra8.len()
        )));
    }
    let mut rgba8 = frame.bgra8;
    // Swapping red and blue is symmetric for BGRA -> RGBA and RGBA -> BGRA.
    crate::viewport_lite::rgba_to_bgra_in_place(&mut rgba8);
    Ok(CapturedRgba8 {
        width: frame.width,
        height: frame.height,
        rgba8,
    })
}

/// Bounded rolling row ring buffer (`<= 5` rows) for streaming spatial convolution.
struct RollingRowRing {
    width: usize,
    ring_rows: usize,
    slots: Vec<[f32; 4]>,
}

impl RollingRowRing {
    fn new(width: usize, ring_rows: usize) -> Result<Self, ImageError> {
        debug_assert!(ring_rows > 0 && ring_rows <= MAX_FILTER_RING_ROWS);
        let len = width.checked_mul(ring_rows).ok_or_else(|| {
            ImageError::TooLarge(format!("capture filter ring overflow for width {width}"))
        })?;
        let bytes = len
            .checked_mul(std::mem::size_of::<[f32; 4]>())
            .ok_or_else(|| {
                ImageError::TooLarge(format!(
                    "capture filter ring byte overflow for width {width}"
                ))
            })?;
        if bytes > MAX_FILTER_RING_BYTES {
            return Err(ImageError::TooLarge(format!(
                "capture filter ring {bytes} bytes exceeds budget {MAX_FILTER_RING_BYTES} for width {width}"
            )));
        }
        Ok(Self {
            width,
            ring_rows,
            slots: try_alloc_zeroed(len, [0.0_f32; 4], "capture filter ring")?,
        })
    }

    fn load_row(&mut self, pixels: &PixelBuffer, src_y: usize) {
        let slot = src_y % self.ring_rows;
        let start = slot * self.width;
        capture_filter::decode_source_row(
            pixels,
            src_y,
            self.width,
            &mut self.slots[start..start + self.width],
        );
    }

    #[inline]
    fn row(&self, src_y: usize) -> &[[f32; 4]] {
        let slot = src_y % self.ring_rows;
        let start = slot * self.width;
        &self.slots[start..start + self.width]
    }
}

/// Process a decoded image through the CPU fallback effects pipeline and color management.
///
/// Mirrors the linear-light renderer (spatial filter, adjustments, exposure, HDR tone map,
/// sRGB output, monitor/sRGB color management). RGBA16F sources honor the selected tone-map
/// operator; RGBA8 sources use the fast path when all effects are identity.
///
/// # Errors
///
/// Returns [`ImageError::Decode`]/[`ImageError::TooLarge`] for invalid buffers.
pub fn process_decoded_to_rgba8<C>(
    image: &DecodedImage,
    effects: &SurfaceRenderEffects,
    color_manager: &C,
) -> Result<CapturedRgba8, ImageError>
where
    C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
{
    let expected = validate_capture_budget(image.width, image.height)?;
    validate_filter_ring_budget(image.width, effects.image_filter)?;
    let identity = effects.image_filter == ImageFilterKind::None
        && effects.adjustments.is_identity()
        && effects.channel_view.is_rgb()
        && !image.color.is_hdr;
    let effective_color = if image.as_rgba16f().is_some() {
        ColorInfo {
            primaries: image.color.primaries,
            transfer: TransferFunction::Srgb,
            is_hdr: false,
            hdr_metadata: None,
            icc_profile: None,
            icc_description: None,
            gain_map: None,
        }
    } else {
        image.color.clone()
    };
    let is_rgb_single = matches!(
        effects.channel_view,
        ColorChannelView::Red | ColorChannelView::Green | ColorChannelView::Blue
    );
    if is_rgb_single && effects.color_management_mode != ColorManagementMode::Off {
        // Match GPU shader order: convert source primaries into working sRGB BEFORE extracting
        // an isolated R/G/B channel, then apply the monitor profile strictly to grayscale.
        let rgba8 = capture_filter::process_single_channel_cm(
            image,
            expected,
            &effective_color,
            effects,
            color_manager,
        )?;
        return CapturedRgba8::from_parts(image.width, image.height, rgba8);
    }
    let mut rgba8 = if identity && let Some(bytes) = image.as_rgba8() {
        if bytes.len() != expected {
            return Err(ImageError::Decode(format!(
                "invalid RGBA8 buffer length for {}x{}: expected {expected} bytes, got {}",
                image.width,
                image.height,
                bytes.len()
            )));
        }
        let mut copy = Vec::new();
        copy.try_reserve_exact(expected).map_err(|err| {
            ImageError::TooLarge(format!(
                "failed to allocate capture copy ({expected} bytes): {err}"
            ))
        })?;
        copy.extend_from_slice(bytes);
        copy
    } else {
        capture_filter::process_pixels(image, effects)?
    };
    if effects.color_management_mode != ColorManagementMode::Off
        && effects.channel_view != ColorChannelView::Alpha
    {
        color_manager(
            &mut rgba8,
            &effective_color,
            effects.color_management_mode,
            effects.monitor_icc.as_deref(),
        );
    }
    CapturedRgba8::from_parts(image.width, image.height, rgba8)
}

/// Capture the full-resolution primary image with effects, color management, and transform.
///
/// Effects/color management run first, then `transformer` applies the geometric transform.
///
/// # Errors
///
/// Propagates image/color buffer validation and transformer failures.
pub fn render_primary_cpu_rgba8<C, T>(
    image: &DecodedImage,
    transform: ImageTransform,
    effects: &SurfaceRenderEffects,
    color_manager: &C,
    transformer: T,
) -> Result<CapturedRgba8, ImageError>
where
    C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
    T: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
{
    let processed = process_decoded_to_rgba8(image, effects, color_manager)?;
    if transform.is_identity() {
        return Ok(processed);
    }
    let (width, height, bytes) = transformer(
        transform,
        processed.width,
        processed.height,
        &processed.rgba8,
    )?;
    CapturedRgba8::from_parts(width, height, bytes)
}

struct PagePlacement<'a> {
    page: &'a CapturedRgba8,
    zoom: f32,
    offset_x: f32,
    offset_y: f32,
}

/// Match `shader.wgsl`'s 8px alternating checkerboard colors (`0.76` light / `0.56` dark).
fn checkerboard_pixel(x: usize, y: usize, cell_px: f32) -> [u8; 4] {
    let size = cell_px.max(2.0);
    let cx = (x as f32 / size).floor() as u32;
    let cy = (y as f32 / size).floor() as u32;
    let c = if ((cx + cy) & 1) == 0 {
        capture_filter::quantize_channel(0.76)
    } else {
        capture_filter::quantize_channel(0.56)
    };
    [c, c, c, 255]
}

fn draw_page(
    canvas: &mut [u8],
    canvas_w: usize,
    canvas_h: usize,
    placement: &PagePlacement<'_>,
    transparency_bg_mode: TransparencyBgMode,
    checkerboard: bool,
) {
    let page = placement.page;
    let page_w = page.width as usize;
    let page_h = page.height as usize;
    let zoom = placement.zoom;
    if page_w == 0 || page_h == 0 || !zoom.is_finite() || zoom <= 0.0 {
        return;
    }
    let left = placement.offset_x;
    let top = placement.offset_y;
    let right = left + page.width as f32 * zoom;
    let bottom = top + page.height as f32 * zoom;
    let start_x = left.floor().max(0.0) as isize;
    let end_x = right.ceil().min(canvas_w as f32) as isize;
    let start_y = top.floor().max(0.0) as isize;
    let end_y = bottom.ceil().min(canvas_h as f32) as isize;
    let sample_at = |ix: i32, iy: i32| -> [f32; 4] {
        let cx = ix.clamp(0, page_w as i32 - 1) as usize;
        let cy = iy.clamp(0, page_h as i32 - 1) as usize;
        let offset = (cy * page_w + cx) * 4;
        [
            f32::from(page.rgba8[offset]),
            f32::from(page.rgba8[offset + 1]),
            f32::from(page.rgba8[offset + 2]),
            f32::from(page.rgba8[offset + 3]),
        ]
    };
    for dy in start_y..end_y {
        for dx in start_x..end_x {
            if dx < 0 || dy < 0 || dx >= canvas_w as isize || dy >= canvas_h as isize {
                continue;
            }
            let local_x = (dx as f32 + 0.5 - left) / zoom;
            let local_y = (dy as f32 + 0.5 - top) / zoom;
            if local_x < 0.0
                || local_y < 0.0
                || local_x >= page_w as f32
                || local_y >= page_h as f32
            {
                continue;
            }
            let sx = local_x - 0.5;
            let sy = local_y - 0.5;
            let x0 = sx.floor() as i32;
            let y0 = sy.floor() as i32;
            let tx = sx - sx.floor();
            let ty = sy - sy.floor();
            let p00 = sample_at(x0, y0);
            let p10 = sample_at(x0 + 1, y0);
            let p01 = sample_at(x0, y0 + 1);
            let p11 = sample_at(x0 + 1, y0 + 1);
            let mut src = [0.0_f32; 4];
            for channel in 0..4 {
                let top_row = p00[channel] * (1.0 - tx) + p10[channel] * tx;
                let bottom_row = p01[channel] * (1.0 - tx) + p11[channel] * tx;
                src[channel] = top_row * (1.0 - ty) + bottom_row * ty;
            }
            let alpha = (src[3] / 255.0).clamp(0.0, 1.0);
            let offset = (dy as usize * canvas_w + dx as usize) * 4;
            let backdrop = if checkerboard {
                match transparency_bg_mode {
                    TransparencyBgMode::Checkerboard => {
                        checkerboard_pixel(dx as usize, dy as usize, 8.0)
                    }
                    TransparencyBgMode::Black => [0, 0, 0, 255],
                    TransparencyBgMode::White => [255, 255, 255, 255],
                    TransparencyBgMode::ThemeBg => {
                        [canvas[offset], canvas[offset + 1], canvas[offset + 2], 255]
                    }
                }
            } else {
                [canvas[offset], canvas[offset + 1], canvas[offset + 2], 255]
            };
            for channel in 0..3 {
                let destination = f32::from(backdrop[channel]);
                let blended = src[channel] * alpha + destination * (1.0 - alpha);
                canvas[offset + channel] = capture_filter::quantize_channel(blended / 255.0);
            }
            canvas[offset + 3] = 255;
        }
    }
}

/// Compose the visible viewport from transformed primary/secondary pages on a solid canvas.
///
/// Matches the GPU dual-spread layout (8px gap, 50% slots, fit + zoom multiplier + pan)
/// and single-page viewport pan/zoom, compositing page alpha over `canvas_bg`.
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for empty viewports or invalid page buffers.
#[expect(
    clippy::too_many_arguments,
    reason = "visible view composition needs both pages, reading mode, zoom/pan, viewport and background"
)]
pub fn compose_visible_cpu(
    primary: &CapturedRgba8,
    secondary: Option<&CapturedRgba8>,
    reading_mode: ReadingMode,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    phys_width: u32,
    phys_height: u32,
    canvas_bg: u32,
) -> Result<CapturedRgba8, ImageError> {
    compose_visible_cpu_with_bg(
        primary,
        secondary,
        reading_mode,
        zoom,
        pan_x,
        pan_y,
        phys_width,
        phys_height,
        canvas_bg,
        TransparencyBgMode::ThemeBg,
        false,
    )
}

/// Compose the visible viewport with the selected [`TransparencyBgMode`] backdrop behind
/// transparent pixels (matching the GPU `shader.wgsl` checkerboard/black/white/theme behavior).
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for empty viewports or invalid page buffers.
#[expect(
    clippy::too_many_arguments,
    reason = "visible view composition needs both pages, layout, viewport, canvas and transparency backdrop"
)]
pub fn compose_visible_cpu_with_bg(
    primary: &CapturedRgba8,
    secondary: Option<&CapturedRgba8>,
    reading_mode: ReadingMode,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    phys_width: u32,
    phys_height: u32,
    canvas_bg: u32,
    transparency_bg_mode: TransparencyBgMode,
    checkerboard: bool,
) -> Result<CapturedRgba8, ImageError> {
    let canvas_len = validate_capture_budget(phys_width, phys_height)?;
    for page in [Some(primary), secondary].into_iter().flatten() {
        let page_len = validate_capture_budget(page.width, page.height)?;
        if page.rgba8.len() != page_len {
            return Err(ImageError::Decode(format!(
                "invalid page buffer for {}x{}",
                page.width, page.height
            )));
        }
    }
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let pan_x = if pan_x.is_finite() { pan_x } else { 0.0 };
    let pan_y = if pan_y.is_finite() { pan_y } else { 0.0 };
    let background = [
        ((canvas_bg >> 16) & 0xff) as u8,
        ((canvas_bg >> 8) & 0xff) as u8,
        (canvas_bg & 0xff) as u8,
        255,
    ];
    let mut canvas = try_alloc_zeroed(canvas_len, 0_u8, "visible capture canvas")?;
    for pixel in canvas.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&background);
    }
    let canvas_w = phys_width as usize;
    let canvas_h = phys_height as usize;
    let mut placements: Vec<PagePlacement<'_>> = Vec::with_capacity(2);
    match (reading_mode, secondary) {
        (ReadingMode::Single, _) | (_, None) => {
            placements.push(PagePlacement {
                page: primary,
                zoom,
                offset_x: pan_x,
                offset_y: pan_y,
            });
        }
        (ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. }, Some(secondary_page)) => {
            let view_w = phys_width as f32;
            let view_h = phys_height as f32;
            let gap = 8.0_f32;
            let slot_w = ((view_w - gap).max(0.0)) * 0.5;
            let left_rect = (0.0_f32, slot_w);
            let right_rect = (slot_w + gap, slot_w);
            let (primary_rect, secondary_rect) = match reading_mode {
                ReadingMode::DualRtl { .. } => (right_rect, left_rect),
                _ => (left_rect, right_rect),
            };
            let spread_w = (primary.width.saturating_add(secondary_page.width)).max(1) as f32;
            let spread_h = primary.height.max(secondary_page.height).max(1) as f32;
            let spread_fit = (view_w / spread_w).min(view_h / spread_h).max(1e-4);
            let zoom_multiplier = (zoom / spread_fit).max(0.05);
            let centered_x = (view_w - spread_w * zoom) * 0.5;
            let centered_y = (view_h - spread_h * zoom) * 0.5;
            let pan_delta_x = pan_x - centered_x;
            let pan_delta_y = pan_y - centered_y;
            let place = |page: &CapturedRgba8, rect: (f32, f32)| -> (f32, f32, f32) {
                let image_w = page.width.max(1) as f32;
                let image_h = page.height.max(1) as f32;
                let slot_fit = (rect.1 / image_w).min(view_h / image_h).max(1e-4);
                let page_zoom = slot_fit * zoom_multiplier.max(0.05);
                let offset_x = (rect.1 - image_w * page_zoom) * 0.5 + pan_delta_x + rect.0;
                let offset_y = (view_h - image_h * page_zoom) * 0.5 + pan_delta_y;
                (page_zoom, offset_x, offset_y)
            };
            let (primary_zoom, primary_x, primary_y) = place(primary, primary_rect);
            placements.push(PagePlacement {
                page: primary,
                zoom: primary_zoom,
                offset_x: primary_x,
                offset_y: primary_y,
            });
            let (secondary_zoom, secondary_x, secondary_y) = place(secondary_page, secondary_rect);
            placements.push(PagePlacement {
                page: secondary_page,
                zoom: secondary_zoom,
                offset_x: secondary_x,
                offset_y: secondary_y,
            });
        }
    }
    for placement in &placements {
        draw_page(
            &mut canvas,
            canvas_w,
            canvas_h,
            placement,
            transparency_bg_mode,
            checkerboard,
        );
    }
    Ok(CapturedRgba8 {
        width: phys_width,
        height: phys_height,
        rgba8: canvas,
    })
}
