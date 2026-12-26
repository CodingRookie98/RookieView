// SPDX-License-Identifier: GPL-3.0-only
//! GPU surface provider and dual-spread layout extracted from `main.rs`.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use rv_core::{
    ColorInfo, ColorManagementMode, ColorPrimaries, DecodedImage, ImageError, LoadId, PixelBuffer,
    ReadingMode, TransferFunction,
};
use rv_render::TilePixelFormat;
use rv_render::tile_cache::{TileRect, ViewportRect, split_dual_page_rects_for_pages};
use rv_render::wgpu_engine::{
    PageLayer, RenderScene, TilePixelSource, ViewportRenderSession, WgpuGpuContext,
};
use rv_render::{RenderBudget, RenderEffects};
use rv_ui::presenter::{
    SurfaceFrame, SurfaceRenderEffects, SurfaceRenderRequest, ViewportSurfaceProvider,
};
use rv_ui::shell::{SurfaceProviderInit, SurfaceProviderPoller};

pub(crate) struct BorrowedRgbaTileSource<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba8: &'a [u8],
    pub(crate) color: ColorInfo,
}

impl TilePixelSource for BorrowedRgbaTileSource<'_> {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        read_rgba8_owned(self.width, self.height, self.rgba8, rect, dst);
    }

    fn color_info(&self) -> ColorInfo {
        self.color.clone()
    }
}

/// Borrowed linear-light RGBA16F tile source (zero copy, zero 8-bit downsampling).
pub(crate) struct BorrowedRgba16FTileSource<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba16f: &'a [u16],
    pub(crate) color: ColorInfo,
}

impl TilePixelSource for BorrowedRgba16FTileSource<'_> {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        read_rgba16f_as_rgba8(self.width, self.height, self.rgba16f, rect, dst);
    }

    fn pixel_format(&self) -> TilePixelFormat {
        TilePixelFormat::Rgba16Float
    }

    fn read_tile_rgba16f(&self, rect: TileRect, dst: &mut Vec<u16>) {
        read_rgba16f_owned(self.width, self.height, self.rgba16f, rect, dst);
    }

    fn color_info(&self) -> ColorInfo {
        self.color.clone()
    }
}

fn linear_half_to_srgb_u8(bits: u16) -> u8 {
    let linear = rv_core::half_to_f32(bits);
    let clamped = if linear.is_finite() {
        linear.clamp(0.0, 1.0)
    } else if linear > 0.0 {
        1.0
    } else {
        0.0
    };
    let encoded = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn linear_half_to_unorm_u8(bits: u16) -> u8 {
    let linear = rv_core::half_to_f32(bits);
    let clamped = if linear.is_finite() {
        linear.clamp(0.0, 1.0)
    } else if linear > 0.0 {
        1.0
    } else {
        0.0
    };
    (clamped * 255.0).round() as u8
}

/// Borrowed tile source over one decoded image, preserving Rgba16F pixels losslessly.
enum SurfaceTileSource<'a> {
    Rgba8(BorrowedRgbaTileSource<'a>),
    Rgba16F(BorrowedRgba16FTileSource<'a>),
    OwnedRgba8 {
        width: u32,
        height: u32,
        rgba8: &'a [u8],
        color: ColorInfo,
    },
    OwnedRgba16F {
        width: u32,
        height: u32,
        rgba16f: &'a [u16],
        color: ColorInfo,
    },
}

fn read_rgba8_owned(width: u32, height: u32, rgba8: &[u8], rect: TileRect, dst: &mut Vec<u8>) {
    let step = 1u32 << rect.key.level.min(10);
    dst.clear();
    dst.reserve(rect.byte_len());
    if step == 1 {
        let src_stride = (width as usize) * 4;
        let row_bytes = (rect.width as usize) * 4;
        for ty in 0..rect.height {
            let sy = (rect.y + ty).min(height.saturating_sub(1)) as usize;
            let sx = (rect.x as usize).min(width as usize);
            let start = sy * src_stride + sx * 4;
            let avail = rgba8.len().saturating_sub(start).min(row_bytes);
            if avail > 0 {
                dst.extend_from_slice(&rgba8[start..start + avail]);
            }
            if avail < row_bytes {
                dst.resize(dst.len() + (row_bytes - avail), 0);
            }
        }
        return;
    }
    for ty in 0..rect.height {
        let sy = ((rect.y + ty) * step).min(height.saturating_sub(1));
        let row_base = (sy as usize) * (width as usize) * 4;
        for tx in 0..rect.width {
            let sx = ((rect.x + tx) * step).min(width.saturating_sub(1));
            let idx = row_base + (sx as usize) * 4;
            if let Some(pixel) = rgba8.get(idx..idx + 4) {
                dst.extend_from_slice(pixel);
            } else {
                dst.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
}

fn read_rgba16f_owned(
    width: u32,
    height: u32,
    rgba16f: &[u16],
    rect: TileRect,
    dst: &mut Vec<u16>,
) {
    let step = 1u32 << rect.key.level.min(10);
    dst.clear();
    dst.reserve(rect.width as usize * rect.height as usize * 4);
    for ty in 0..rect.height {
        let sy = ((rect.y + ty) * step).min(height.saturating_sub(1));
        let row_base = (sy as usize) * (width as usize) * 4;
        for tx in 0..rect.width {
            let sx = ((rect.x + tx) * step).min(width.saturating_sub(1));
            let idx = row_base + (sx as usize) * 4;
            if let Some(pixel) = rgba16f.get(idx..idx + 4) {
                dst.extend_from_slice(pixel);
            } else {
                dst.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
}

fn read_rgba16f_as_rgba8(
    width: u32,
    height: u32,
    rgba16f: &[u16],
    rect: TileRect,
    dst: &mut Vec<u8>,
) {
    let step = 1u32 << rect.key.level.min(10);
    dst.clear();
    dst.reserve(rect.byte_len());
    for ty in 0..rect.height {
        let sy = ((rect.y + ty) * step).min(height.saturating_sub(1));
        let row_base = (sy as usize) * (width as usize) * 4;
        for tx in 0..rect.width {
            let sx = ((rect.x + tx) * step).min(width.saturating_sub(1));
            let idx = row_base + (sx as usize) * 4;
            if let Some(pixel) = rgba16f.get(idx..idx + 4) {
                dst.extend_from_slice(&[
                    linear_half_to_srgb_u8(pixel[0]),
                    linear_half_to_srgb_u8(pixel[1]),
                    linear_half_to_srgb_u8(pixel[2]),
                    linear_half_to_unorm_u8(pixel[3]),
                ]);
            } else {
                dst.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
}

impl TilePixelSource for SurfaceTileSource<'_> {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        match self {
            Self::Rgba8(source) => source.read_tile_rgba8(rect, dst),
            Self::Rgba16F(source) => source.read_tile_rgba8(rect, dst),
            Self::OwnedRgba8 {
                width,
                height,
                rgba8,
                ..
            } => read_rgba8_owned(*width, *height, rgba8, rect, dst),
            Self::OwnedRgba16F {
                width,
                height,
                rgba16f,
                ..
            } => read_rgba16f_as_rgba8(*width, *height, rgba16f, rect, dst),
        }
    }

    fn pixel_format(&self) -> TilePixelFormat {
        match self {
            Self::Rgba8(source) => source.pixel_format(),
            Self::Rgba16F(source) => source.pixel_format(),
            Self::OwnedRgba8 { .. } => TilePixelFormat::Rgba8Unorm,
            Self::OwnedRgba16F { .. } => TilePixelFormat::Rgba16Float,
        }
    }

    fn read_tile_rgba16f(&self, rect: TileRect, dst: &mut Vec<u16>) {
        match self {
            Self::Rgba8(source) => source.read_tile_rgba16f(rect, dst),
            Self::Rgba16F(source) => source.read_tile_rgba16f(rect, dst),
            Self::OwnedRgba16F {
                width,
                height,
                rgba16f,
                ..
            } => read_rgba16f_owned(*width, *height, rgba16f, rect, dst),
            Self::OwnedRgba8 { .. } => {
                dst.clear();
                dst.resize(rect.width as usize * rect.height as usize * 4, 0);
            }
        }
    }

    fn color_info(&self) -> ColorInfo {
        match self {
            Self::Rgba8(source) => source.color_info(),
            Self::Rgba16F(source) => source.color_info(),
            Self::OwnedRgba8 { color, .. } | Self::OwnedRgba16F { color, .. } => color.clone(),
        }
    }
}

enum OwnedSurfaceBuffer {
    Rgba8 {
        width: u32,
        height: u32,
        rgba8: Vec<u8>,
        color: ColorInfo,
    },
    Rgba16F {
        width: u32,
        height: u32,
        rgba16f: Vec<u16>,
        color: ColorInfo,
    },
}

#[derive(Clone)]
struct SourceIdentity {
    bytes_per_sample: u8,
    ptr: usize,
    len: usize,
    width: u32,
    height: u32,
    color: ColorInfo,
}

fn same_icc_bytes(left: &Option<Arc<[u8]>>, right: &Option<Arc<[u8]>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.as_ref() == b.as_ref(),
        _ => false,
    }
}

impl PartialEq for SourceIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.bytes_per_sample == other.bytes_per_sample
            && self.ptr == other.ptr
            && self.len == other.len
            && self.width == other.width
            && self.height == other.height
            && self.color.primaries == other.color.primaries
            && self.color.transfer == other.color.transfer
            && self.color.is_hdr == other.color.is_hdr
            && self.color.hdr_metadata == other.color.hdr_metadata
            && self.color.icc_description == other.color.icc_description
            && same_icc_bytes(&self.color.icc_profile, &other.color.icc_profile)
    }
}

impl SourceIdentity {
    fn new(image: &DecodedImage) -> Self {
        match &image.pixels {
            PixelBuffer::Rgba8(bytes) => Self {
                bytes_per_sample: 8,
                ptr: bytes.as_ptr() as usize,
                len: bytes.len(),
                width: image.width,
                height: image.height,
                color: image.color.clone(),
            },
            PixelBuffer::Rgba16F(words) => Self {
                bytes_per_sample: 16,
                ptr: words.as_ptr() as usize,
                len: words.len(),
                width: image.width,
                height: image.height,
                color: image.color.clone(),
            },
        }
    }
}

#[derive(Clone)]
struct PreparedColorKey {
    primary_id: u64,
    secondary_id: Option<u64>,
    primary_source: SourceIdentity,
    secondary_source: Option<SourceIdentity>,
    mode: ColorManagementMode,
    monitor_icc: Option<Arc<[u8]>>,
}

impl PartialEq for PreparedColorKey {
    fn eq(&self, other: &Self) -> bool {
        self.primary_id == other.primary_id
            && self.secondary_id == other.secondary_id
            && self.primary_source == other.primary_source
            && self.secondary_source == other.secondary_source
            && self.mode == other.mode
            && same_icc_bytes(&self.monitor_icc, &other.monitor_icc)
    }
}

impl PreparedColorKey {
    fn new(req: &SurfaceRenderRequest<'_>, effects: &SurfaceRenderEffects) -> Self {
        Self {
            primary_id: req.primary_id.get(),
            secondary_id: req.secondary.map(|(id, _)| id.get()),
            primary_source: SourceIdentity::new(req.primary),
            secondary_source: req.secondary.map(|(_, image)| SourceIdentity::new(image)),
            mode: effects.color_management_mode,
            monitor_icc: effects.monitor_icc.clone(),
        }
    }
}

#[derive(Default)]
struct PreparedColorCache {
    key: Option<PreparedColorKey>,
    primary: Option<OwnedSurfaceBuffer>,
    secondary: Option<OwnedSurfaceBuffer>,
}

fn working_linear_rec709_color(source: &ColorInfo) -> ColorInfo {
    let mut working = source.clone();
    working.primaries = ColorPrimaries::Bt709;
    working.transfer = TransferFunction::Linear;
    working.icc_profile = None;
    working.icc_description = None;
    working
}

/// Build one owned transformed buffer for a frame key. Returns None when the raw decoded pixels
/// can be borrowed zero-copy (Off, plain/recognized-sRGB Srgb, or already-Rec.709 Off paths).
fn prepare_owned_surface(
    image: &DecodedImage,
    effects: &SurfaceRenderEffects,
) -> Option<OwnedSurfaceBuffer> {
    let mode = effects.color_management_mode;
    match &image.pixels {
        PixelBuffer::Rgba8(bytes) => {
            if mode == ColorManagementMode::Off
                || (mode == ColorManagementMode::Srgb
                    && rv_image::color::is_srgb_unchanged_color(&image.color))
            {
                return None;
            }
            let mut managed = bytes.clone();
            let report = rv_image::color::apply_color_management_rgba8(
                &mut managed,
                &image.color,
                mode,
                effects.monitor_icc.as_deref(),
            );
            if matches!(
                report.outcome,
                rv_image::color::ColorTransformOutcome::UnchangedSrgb
                    | rv_image::color::ColorTransformOutcome::BypassedOff
                    | rv_image::color::ColorTransformOutcome::FallbackSrgb
            ) {
                return None;
            }
            Some(OwnedSurfaceBuffer::Rgba8 {
                width: image.width,
                height: image.height,
                rgba8: managed,
                color: image.color.clone(),
            })
        }
        PixelBuffer::Rgba16F(words) => {
            // Off bypasses color management entirely (raw linear source primaries, no matrix).
            if mode == ColorManagementMode::Off {
                return None;
            }
            // Srgb and Monitor both need the linear Rec.709 working space before the WGSL
            // pipeline; Monitor additionally transforms the tone-mapped SDR output below.
            let converted = rv_image::color::convert_linear_rgba16f_to_rec709(words, &image.color)?;
            Some(OwnedSurfaceBuffer::Rgba16F {
                width: image.width,
                height: image.height,
                rgba16f: converted,
                color: working_linear_rec709_color(&image.color),
            })
        }
    }
}

fn cached_tile_source<'a>(
    image: &'a DecodedImage,
    owned: Option<&'a OwnedSurfaceBuffer>,
) -> SurfaceTileSource<'a> {
    if let Some(owned) = owned {
        return match owned {
            OwnedSurfaceBuffer::Rgba8 {
                width,
                height,
                rgba8,
                color,
            } => SurfaceTileSource::OwnedRgba8 {
                width: *width,
                height: *height,
                rgba8,
                color: color.clone(),
            },
            OwnedSurfaceBuffer::Rgba16F {
                width,
                height,
                rgba16f,
                color,
            } => SurfaceTileSource::OwnedRgba16F {
                width: *width,
                height: *height,
                rgba16f,
                color: color.clone(),
            },
        };
    }
    match &image.pixels {
        PixelBuffer::Rgba8(bytes) => SurfaceTileSource::Rgba8(BorrowedRgbaTileSource {
            width: image.width,
            height: image.height,
            rgba8: bytes,
            color: image.color.clone(),
        }),
        PixelBuffer::Rgba16F(words) => SurfaceTileSource::Rgba16F(BorrowedRgba16FTileSource {
            width: image.width,
            height: image.height,
            rgba16f: words,
            color: image.color.clone(),
        }),
    }
}

/// Displayed region of one Rgba16F page in viewport pixels, clipped to its slot and the frame.
fn monitor_page_region(
    page: &PageLayer<'_>,
    frame_w: u32,
    frame_h: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (disp_w, disp_h) = page
        .transform
        .size_after(page.image_width, page.image_height);
    let rect = page.target_rect;
    let x0 = (rect.x + page.offset_x).max(rect.x).max(0.0).floor();
    let y0 = (rect.y + page.offset_y).max(rect.y).max(0.0).floor();
    let x1 = (rect.x + page.offset_x + disp_w as f32 * page.zoom)
        .min(rect.x + rect.width)
        .min(frame_w as f32)
        .ceil();
    let y1 = (rect.y + page.offset_y + disp_h as f32 * page.zoom)
        .min(rect.y + rect.height)
        .min(frame_h as f32)
        .ceil();
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let left = x0.max(0.0) as u32;
    let top = y0.max(0.0) as u32;
    let right = (x1.max(0.0) as u32).min(frame_w);
    let bottom = (y1.max(0.0) as u32).min(frame_h);
    (right > left && bottom > top).then_some((left, top, right - left, bottom - top))
}

/// Monitor mode for Rgba16F: apply the monitor ICC to the already tone-mapped sRGB SDR output.
/// Only displayed Rgba16F page regions are transformed; checkerboard/transparency within those
/// regions is treated as part of the SDR surface (documented reduced scope for alpha overlays).
fn transform_monitor_region(
    bgra8: &mut [u8],
    frame_w: u32,
    region: (u32, u32, u32, u32),
    monitor_icc: &[u8],
) {
    let (x, y, w, h) = region;
    let row_bytes = (w as usize).saturating_mul(4);
    let mut rgba = Vec::with_capacity(row_bytes.saturating_mul(h as usize));
    for row in y..y + h {
        let start = ((row as usize) * (frame_w as usize) + x as usize) * 4;
        let Some(slice) = bgra8.get(start..start + row_bytes) else {
            return;
        };
        for px in slice.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    let report = rv_image::color::apply_color_management_rgba8(
        &mut rgba,
        &ColorInfo::srgb(),
        ColorManagementMode::Monitor,
        Some(monitor_icc),
    );
    if report.outcome != rv_image::color::ColorTransformOutcome::ConvertedMonitor {
        return;
    }
    for (row_offset, row) in (y..y + h).enumerate() {
        let start = ((row as usize) * (frame_w as usize) + x as usize) * 4;
        let Some(dst) = bgra8.get_mut(start..start + row_bytes) else {
            return;
        };
        let src = &rgba[row_offset * row_bytes..(row_offset + 1) * row_bytes];
        for (target, pixel) in dst
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0.iter())
        {
            target[0] = pixel[2];
            target[1] = pixel[1];
            target[2] = pixel[0];
            target[3] = pixel[3];
        }
    }
}

pub(crate) struct WgpuSurfaceProvider {
    session: ViewportRenderSession,
    uploaded_color_identity: Option<(ColorManagementMode, Option<Arc<[u8]>>)>,
    touched_image_ids: HashSet<u64>,
    uploaded_primary_source: Option<(u64, SourceIdentity)>,
    uploaded_secondary_source: Option<(u64, SourceIdentity)>,
    color_prep: PreparedColorCache,
    #[cfg(test)]
    color_prep_builds: u64,
}

impl WgpuSurfaceProvider {
    pub(crate) fn new(session: ViewportRenderSession) -> Self {
        Self {
            session,
            uploaded_color_identity: None,
            touched_image_ids: HashSet::new(),
            uploaded_primary_source: None,
            uploaded_secondary_source: None,
            color_prep: PreparedColorCache::default(),
            #[cfg(test)]
            color_prep_builds: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DualSlotPlacement {
    pub(crate) zoom: f32,
    pub(crate) offset_x: f32,
    pub(crate) offset_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DualSpreadLayout {
    pub(crate) zoom_multiplier: f32,
    pub(crate) primary: DualSlotPlacement,
    pub(crate) secondary: Option<DualSlotPlacement>,
}

fn fit_page_into_slot(
    disp_w: u32,
    disp_h: u32,
    rect: ViewportRect,
    zoom_multiplier: f32,
    pan_delta_x: f32,
    pan_delta_y: f32,
) -> DualSlotPlacement {
    let iw = disp_w.max(1) as f32;
    let ih = disp_h.max(1) as f32;
    let slot_fit = (rect.width / iw).min(rect.height / ih).max(1e-4);
    let page_zoom = slot_fit * zoom_multiplier.max(0.05);
    let offset_x = (rect.width - iw * page_zoom) * 0.5 + pan_delta_x;
    let offset_y = (rect.height - ih * page_zoom) * 0.5 + pan_delta_y;
    DualSlotPlacement {
        zoom: page_zoom,
        offset_x,
        offset_y,
    }
}

pub(crate) struct DualSpreadParams {
    pub(crate) phys_width: u32,
    pub(crate) phys_height: u32,
    pub(crate) primary_dims: (u32, u32),
    pub(crate) secondary_dims: Option<(u32, u32)>,
    pub(crate) primary_rect: ViewportRect,
    pub(crate) secondary_rect: Option<ViewportRect>,
    pub(crate) req_zoom: f32,
    pub(crate) req_pan_x: f32,
    pub(crate) req_pan_y: f32,
}

pub(crate) fn compute_dual_spread_layout(params: DualSpreadParams) -> DualSpreadLayout {
    let (pw, ph) = params.primary_dims;
    let (sw, sh) = params.secondary_dims.unwrap_or((0, 0));
    let spread_w = pw.saturating_add(sw).max(1) as f32;
    let spread_h = ph.max(sh).max(1) as f32;
    let spread_fit = (params.phys_width as f32 / spread_w)
        .min(params.phys_height as f32 / spread_h)
        .max(1e-4);
    let zoom_multiplier = (params.req_zoom / spread_fit).max(0.05);

    let centered_x = (params.phys_width as f32 - spread_w * params.req_zoom) * 0.5;
    let centered_y = (params.phys_height as f32 - spread_h * params.req_zoom) * 0.5;
    let pan_delta_x = params.req_pan_x - centered_x;
    let pan_delta_y = params.req_pan_y - centered_y;

    let primary = fit_page_into_slot(
        pw,
        ph,
        params.primary_rect,
        zoom_multiplier,
        pan_delta_x,
        pan_delta_y,
    );
    let secondary = match (params.secondary_rect, params.secondary_dims) {
        (Some(rect), Some((sec_w, sec_h))) => Some(fit_page_into_slot(
            sec_w,
            sec_h,
            rect,
            zoom_multiplier,
            pan_delta_x,
            pan_delta_y,
        )),
        _ => None,
    };

    DualSpreadLayout {
        zoom_multiplier,
        primary,
        secondary,
    }
}

impl WgpuSurfaceProvider {
    fn render_surface_inner(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        effects: SurfaceRenderEffects,
    ) -> Result<SurfaceFrame, ImageError> {
        let color_identity = (effects.color_management_mode, effects.monitor_icc.clone());
        if self
            .uploaded_color_identity
            .as_ref()
            .is_none_or(|(old_mode, old_icc)| {
                *old_mode != color_identity.0 || !same_icc_bytes(old_icc, &color_identity.1)
            })
        {
            if self.uploaded_color_identity.is_some() {
                for image_id in &self.touched_image_ids {
                    let _ = self.session.evict_image(*image_id);
                }
            }
            self.uploaded_color_identity = Some(color_identity);
        }
        self.touched_image_ids.insert(req.primary_id.get());
        if let Some((secondary_id, _)) = req.secondary {
            self.touched_image_ids.insert(secondary_id.get());
        }
        let primary_source_id = SourceIdentity::new(req.primary);
        if self
            .uploaded_primary_source
            .as_ref()
            .is_some_and(|(id, old)| *id == req.primary_id.get() && old != &primary_source_id)
        {
            let _ = self.session.evict_image(req.primary_id.get());
        }
        self.uploaded_primary_source = Some((req.primary_id.get(), primary_source_id));
        if let Some((secondary_id, secondary_image)) = req.secondary {
            let secondary_source_id = SourceIdentity::new(secondary_image);
            if self
                .uploaded_secondary_source
                .as_ref()
                .is_some_and(|(id, old)| *id == secondary_id.get() && old != &secondary_source_id)
            {
                let _ = self.session.evict_image(secondary_id.get());
            }
            self.uploaded_secondary_source = Some((secondary_id.get(), secondary_source_id));
        } else {
            self.uploaded_secondary_source = None;
        }
        let prep_key = PreparedColorKey::new(req, &effects);
        if self.color_prep.key.as_ref() != Some(&prep_key) {
            self.color_prep = PreparedColorCache {
                key: Some(prep_key),
                primary: prepare_owned_surface(req.primary, &effects),
                secondary: req
                    .secondary
                    .and_then(|(_, image)| prepare_owned_surface(image, &effects)),
            };
            #[cfg(test)]
            {
                self.color_prep_builds += 1;
            }
        }
        let rects = split_dual_page_rects_for_pages(
            req.phys_width,
            req.phys_height,
            8,
            req.reading_mode,
            req.secondary.is_some(),
        );
        // Color prep is cached by (primary+secondary load/source identities, mode, monitor ICC)
        // and kept alive here so tile reads borrow it across pan/zoom frames without rebuilding.
        let primary_src = cached_tile_source(req.primary, self.color_prep.primary.as_ref());
        let secondary_src = req.secondary.map(|(sec_id, sec_img)| {
            (
                sec_id,
                sec_img,
                cached_tile_source(sec_img, self.color_prep.secondary.as_ref()),
            )
        });

        let mut pages = Vec::with_capacity(2);
        if req.reading_mode == ReadingMode::Single {
            pages.push(PageLayer {
                image_id: req.primary_id.get(),
                image_width: req.primary.width,
                image_height: req.primary.height,
                target_rect: rects.primary,
                zoom: req.zoom,
                offset_x: req.pan_x,
                offset_y: req.pan_y,
                transform: req.transform,
                source: &primary_src,
            });
        } else {
            let primary_dims = req
                .transform
                .size_after(req.primary.width, req.primary.height);
            let secondary_dims = secondary_src
                .as_ref()
                .map(|(_, simg, _)| req.transform.size_after(simg.width, simg.height));
            let layout = compute_dual_spread_layout(DualSpreadParams {
                phys_width: req.phys_width,
                phys_height: req.phys_height,
                primary_dims,
                secondary_dims,
                primary_rect: rects.primary,
                secondary_rect: rects.secondary,
                req_zoom: req.zoom,
                req_pan_x: req.pan_x,
                req_pan_y: req.pan_y,
            });
            pages.push(PageLayer {
                image_id: req.primary_id.get(),
                image_width: req.primary.width,
                image_height: req.primary.height,
                target_rect: rects.primary,
                zoom: layout.primary.zoom,
                offset_x: layout.primary.offset_x,
                offset_y: layout.primary.offset_y,
                transform: req.transform,
                source: &primary_src,
            });
            if let (Some(sec_rect), Some((sec_id, sec_img, sec_src)), Some(sec_place)) =
                (rects.secondary, secondary_src.as_ref(), layout.secondary)
            {
                pages.push(PageLayer {
                    image_id: sec_id.get(),
                    image_width: sec_img.width,
                    image_height: sec_img.height,
                    target_rect: sec_rect,
                    zoom: sec_place.zoom,
                    offset_x: sec_place.offset_x,
                    offset_y: sec_place.offset_y,
                    transform: req.transform,
                    source: sec_src,
                });
            }
        }

        let render_effects = RenderEffects {
            image_filter: effects.image_filter,
            adjustments: effects.adjustments,
            tone_map_operator: effects.tone_map_operator,
            ..RenderEffects::default()
        };
        let monitor_regions: Vec<(u32, u32, u32, u32)> = if effects.color_management_mode
            == ColorManagementMode::Monitor
            && effects.monitor_icc.is_some()
        {
            pages
                .iter()
                .filter(|page| page.source.pixel_format() == TilePixelFormat::Rgba16Float)
                .filter_map(|page| monitor_page_region(page, req.phys_width, req.phys_height))
                .collect()
        } else {
            Vec::new()
        };
        let mut frame = self.session.render_frame_with_effects(
            &RenderScene {
                viewport_width: req.phys_width,
                viewport_height: req.phys_height,
                filter: req.filter,
                is_interacting: req.is_interacting,
                checkerboard: req.checkerboard,
                checkerboard_size_px: 8.0,
                clear_color: rv_ui::theme::rgb_u32_to_rgba_f32(req.canvas_bg),
                pages: &pages,
            },
            &render_effects,
        )?;
        if let Some(monitor_icc) = effects.monitor_icc.as_deref() {
            for region in monitor_regions {
                transform_monitor_region(&mut frame.bgra8, frame.width, region, monitor_icc);
            }
        }

        Ok(SurfaceFrame {
            width: frame.width,
            height: frame.height,
            bgra8: frame.bgra8,
        })
    }
}

impl ViewportSurfaceProvider for WgpuSurfaceProvider {
    fn render_surface(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
    ) -> Result<SurfaceFrame, ImageError> {
        self.render_surface_inner(req, SurfaceRenderEffects::default())
    }

    fn render_surface_with_effects(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        effects: SurfaceRenderEffects,
    ) -> Result<SurfaceFrame, ImageError> {
        self.render_surface_inner(req, effects)
    }

    fn evict_image(&mut self, id: LoadId) {
        let _ = self.session.evict_image(id.get());
    }

    fn release_offscreen_target(&mut self) {
        self.session.release_offscreen_target();
    }
}

pub(crate) type GpuInitCell = Arc<OnceLock<Result<Arc<WgpuGpuContext>, String>>>;

pub(crate) fn make_surface_poller(
    gpu_cell: GpuInitCell,
    gpu_budget_bytes: usize,
) -> SurfaceProviderPoller {
    Box::new(move || {
        let result = gpu_cell.get()?;
        match result {
            Ok(gpu) => {
                let session = ViewportRenderSession::new(
                    Arc::clone(gpu),
                    RenderBudget {
                        tile_size_px: 512,
                        gpu_cache_bytes: gpu_budget_bytes,
                    },
                );
                let backend_name = gpu.adapter_info().backend.clone();
                Some(Ok(SurfaceProviderInit {
                    provider: Box::new(WgpuSurfaceProvider::new(session)),
                    backend_name,
                }))
            }
            Err(err) => Some(Err(err.clone())),
        }
    })
}

#[cfg(test)]
#[path = "surface_provider_tests.rs"]
mod surface_pipeline_tests;
