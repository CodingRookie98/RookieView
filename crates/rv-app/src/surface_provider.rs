// SPDX-License-Identifier: GPL-3.0-only
//! GPU surface provider and dual-spread layout extracted from `main.rs`.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use rv_core::{
    ColorInfo, ColorManagementMode, DecodedImage, ImageError, LoadId, PixelBuffer, ReadingMode,
};
use rv_render::tile_cache::{TileRect, ViewportRect, split_dual_page_rects_for_pages};
use rv_render::wgpu_engine::{
    PageLayer, RenderScene, TilePixelSource, ViewportRenderSession, WgpuGpuContext,
};
use rv_render::{ColorLut3D, RenderBudget, RenderEffects, TilePixelFormat};

/// Edge length of the GPU `Rgba16Float` 3D LUT baked for `ColorManagementMode::Monitor`.
pub(crate) const MONITOR_LUT_3D_SIZE: u32 = 33;

/// Hard byte ceiling for full-frame CPU-prepared `Rgba8` ICC buffers inside `PreparedColorCache`.
/// Over-budget pages degrade to on-demand per-tile (`512x512`) ICC conversion with zero full copy.
pub(crate) const MAX_PREPARED_COLOR_CACHE_BYTES: usize = 256 * 1024 * 1024;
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
/// Wide-gamut primaries are transformed on the GPU via `gamut_matrix()` with zero CPU copy.
pub(crate) struct BorrowedRgba16FTileSource<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba16f: &'a [u16],
    pub(crate) color: ColorInfo,
    pub(crate) gamut_matrix: Option<[[f32; 3]; 3]>,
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

    fn gamut_matrix(&self) -> Option<[[f32; 3]; 3]> {
        self.gamut_matrix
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
    Rgba8OnDemandSrgb(BorrowedRgbaTileSource<'a>),
    Rgba16F(BorrowedRgba16FTileSource<'a>),
    OwnedRgba8 {
        width: u32,
        height: u32,
        rgba8: &'a [u8],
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
            Self::Rgba8OnDemandSrgb(source) => {
                source.read_tile_rgba8(rect, dst);
                let _ = rv_image::color::apply_color_management_rgba8(
                    dst,
                    &source.color,
                    ColorManagementMode::Srgb,
                    None,
                );
            }
            Self::Rgba16F(source) => source.read_tile_rgba8(rect, dst),
            Self::OwnedRgba8 {
                width,
                height,
                rgba8,
                ..
            } => read_rgba8_owned(*width, *height, rgba8, rect, dst),
        }
    }

    fn pixel_format(&self) -> TilePixelFormat {
        match self {
            Self::Rgba8(source) | Self::Rgba8OnDemandSrgb(source) => source.pixel_format(),
            Self::Rgba16F(source) => source.pixel_format(),
            Self::OwnedRgba8 { .. } => TilePixelFormat::Rgba8Unorm,
        }
    }

    fn read_tile_rgba16f(&self, rect: TileRect, dst: &mut Vec<u16>) {
        match self {
            Self::Rgba8(source) | Self::Rgba8OnDemandSrgb(source) => {
                source.read_tile_rgba16f(rect, dst);
            }
            Self::Rgba16F(source) => source.read_tile_rgba16f(rect, dst),
            Self::OwnedRgba8 { .. } => {
                dst.clear();
                dst.resize(rect.width as usize * rect.height as usize * 4, 0);
            }
        }
    }

    fn color_info(&self) -> ColorInfo {
        match self {
            Self::Rgba8(source) | Self::Rgba8OnDemandSrgb(source) => source.color_info(),
            Self::Rgba16F(source) => source.color_info(),
            Self::OwnedRgba8 { color, .. } => color.clone(),
        }
    }

    fn gamut_matrix(&self) -> Option<[[f32; 3]; 3]> {
        match self {
            Self::Rgba16F(source) => source.gamut_matrix(),
            _ => None,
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
}

impl OwnedSurfaceBuffer {
    fn byte_len(&self) -> usize {
        match self {
            Self::Rgba8 { rgba8, .. } => rgba8.len(),
        }
    }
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
    primary_on_demand: bool,
    secondary_on_demand: bool,
}

impl PreparedColorCache {
    fn byte_len(&self) -> usize {
        self.primary
            .as_ref()
            .map_or(0, OwnedSurfaceBuffer::byte_len)
            + self
                .secondary
                .as_ref()
                .map_or(0, OwnedSurfaceBuffer::byte_len)
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn evict_image(&mut self, id: u64) {
        let Some(key) = &self.key else {
            return;
        };
        if key.primary_id == id {
            self.primary = None;
            self.primary_on_demand = false;
        }
        if key.secondary_id == Some(id) {
            self.secondary = None;
            self.secondary_on_demand = false;
        }
        if self.primary.is_none()
            && self.secondary.is_none()
            && !self.primary_on_demand
            && !self.secondary_on_demand
        {
            self.key = None;
        }
    }
}

enum PreparedSurfaceOutcome {
    ZeroCopy,
    Owned(OwnedSurfaceBuffer),
    OnDemandSrgbTile,
}

/// Prepare one image for the working linear-Rec.709 / sRGB space.
///
/// - `Rgba16F` is ALWAYS zero-copy (`M_prep = 0`): wide primaries apply on GPU via `gamut_matrix`.
/// - `Rgba8` converts non-sRGB sources to `sRGB` working space once when within `budget_bytes`;
///   Monitor ICC is applied afterward on GPU via the 33³ 3D LUT so sRGB `Rgba8` stays zero-copy
///   even in Monitor mode. Oversized or allocation-failed `Rgba8` falls back to per-tile ICC.
fn prepare_owned_surface_with_budget(
    image: &DecodedImage,
    effects: &SurfaceRenderEffects,
    budget_bytes: usize,
) -> PreparedSurfaceOutcome {
    let mode = effects.color_management_mode;
    match &image.pixels {
        PixelBuffer::Rgba8(bytes) => {
            if mode == ColorManagementMode::Off
                || rv_image::color::is_srgb_unchanged_color(&image.color)
            {
                return PreparedSurfaceOutcome::ZeroCopy;
            }
            if bytes.len() > budget_bytes {
                return PreparedSurfaceOutcome::OnDemandSrgbTile;
            }
            let mut managed = Vec::new();
            if managed.try_reserve_exact(bytes.len()).is_err() {
                return PreparedSurfaceOutcome::OnDemandSrgbTile;
            }
            managed.extend_from_slice(bytes);
            let report = rv_image::color::apply_color_management_rgba8(
                &mut managed,
                &image.color,
                ColorManagementMode::Srgb,
                None,
            );
            if matches!(
                report.outcome,
                rv_image::color::ColorTransformOutcome::UnchangedSrgb
                    | rv_image::color::ColorTransformOutcome::BypassedOff
                    | rv_image::color::ColorTransformOutcome::FallbackSrgb
            ) {
                return PreparedSurfaceOutcome::ZeroCopy;
            }
            PreparedSurfaceOutcome::Owned(OwnedSurfaceBuffer::Rgba8 {
                width: image.width,
                height: image.height,
                rgba8: managed,
                color: image.color.clone(),
            })
        }
        PixelBuffer::Rgba16F(_) => PreparedSurfaceOutcome::ZeroCopy,
    }
}

#[cfg(test)]
fn prepare_owned_surface(
    image: &DecodedImage,
    effects: &SurfaceRenderEffects,
) -> Option<OwnedSurfaceBuffer> {
    match prepare_owned_surface_with_budget(image, effects, MAX_PREPARED_COLOR_CACHE_BYTES) {
        PreparedSurfaceOutcome::Owned(buf) => Some(buf),
        PreparedSurfaceOutcome::ZeroCopy | PreparedSurfaceOutcome::OnDemandSrgbTile => None,
    }
}

fn cached_tile_source<'a>(
    image: &'a DecodedImage,
    owned: Option<&'a OwnedSurfaceBuffer>,
    on_demand_srgb: bool,
    mode: ColorManagementMode,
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
        };
    }
    match &image.pixels {
        PixelBuffer::Rgba8(bytes) => {
            let src = BorrowedRgbaTileSource {
                width: image.width,
                height: image.height,
                rgba8: bytes,
                color: image.color.clone(),
            };
            if on_demand_srgb {
                SurfaceTileSource::Rgba8OnDemandSrgb(src)
            } else {
                SurfaceTileSource::Rgba8(src)
            }
        }
        PixelBuffer::Rgba16F(words) => {
            let gamut_matrix = if mode == ColorManagementMode::Off {
                None
            } else {
                rv_image::color::primaries_to_rec709_matrix(image.color.primaries)
            };
            SurfaceTileSource::Rgba16F(BorrowedRgba16FTileSource {
                width: image.width,
                height: image.height,
                rgba16f: words,
                color: image.color.clone(),
                gamut_matrix,
            })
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
    color_prep_budget_bytes: usize,
    monitor_lut_cache: Option<(Arc<[u8]>, u64)>,
    next_lut_id: u64,
    #[cfg(test)]
    color_prep_builds: u64,
    #[cfg(test)]
    monitor_lut_builds: u64,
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
            color_prep_budget_bytes: MAX_PREPARED_COLOR_CACHE_BYTES,
            monitor_lut_cache: None,
            next_lut_id: 1,
            #[cfg(test)]
            color_prep_builds: 0,
            #[cfg(test)]
            monitor_lut_builds: 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn color_prep_byte_len(&self) -> usize {
        self.color_prep.byte_len()
    }

    #[cfg(test)]
    pub(crate) fn set_color_prep_budget_bytes(&mut self, budget_bytes: usize) {
        self.color_prep_budget_bytes = budget_bytes;
    }

    fn ensure_monitor_lut(&mut self, effects: &SurfaceRenderEffects) -> bool {
        if effects.color_management_mode != ColorManagementMode::Monitor {
            return false;
        }
        let Some(monitor_icc) = effects.monitor_icc.as_ref() else {
            return false;
        };
        if let Some((cached_icc, _)) = self.monitor_lut_cache.as_ref()
            && (Arc::ptr_eq(cached_icc, monitor_icc) || cached_icc.as_ref() == monitor_icc.as_ref())
        {
            return true;
        }
        let words = match rv_image::color::bake_srgb_to_monitor_lut_3d_rgba16f(
            monitor_icc,
            MONITOR_LUT_3D_SIZE,
        ) {
            Ok(words) => words,
            Err(err) => {
                log::warn!("failed to bake monitor 3D LUT, falling back to sRGB: {err}");
                self.monitor_lut_cache = None;
                let _ = self.session.set_monitor_lut_3d(None);
                return false;
            }
        };
        let lut_id = self.next_lut_id;
        self.next_lut_id = self.next_lut_id.wrapping_add(1).max(1);
        let lut = match ColorLut3D::new(lut_id, MONITOR_LUT_3D_SIZE, Arc::from(words)) {
            Ok(lut) => lut,
            Err(err) => {
                log::warn!(
                    "failed to construct monitor 3D LUT descriptor, falling back to sRGB: {err}"
                );
                self.monitor_lut_cache = None;
                let _ = self.session.set_monitor_lut_3d(None);
                return false;
            }
        };
        if let Err(err) = self.session.set_monitor_lut_3d(Some(lut)) {
            log::warn!("failed to upload monitor 3D LUT, falling back to sRGB: {err}");
            self.monitor_lut_cache = None;
            return false;
        }
        self.monitor_lut_cache = Some((Arc::clone(monitor_icc), lut_id));
        #[cfg(test)]
        {
            self.monitor_lut_builds += 1;
        }
        true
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
            let mut next_cache = PreparedColorCache {
                key: Some(prep_key),
                ..PreparedColorCache::default()
            };
            match prepare_owned_surface_with_budget(
                req.primary,
                &effects,
                self.color_prep_budget_bytes,
            ) {
                PreparedSurfaceOutcome::ZeroCopy => {}
                PreparedSurfaceOutcome::Owned(buf) => next_cache.primary = Some(buf),
                PreparedSurfaceOutcome::OnDemandSrgbTile => next_cache.primary_on_demand = true,
            }
            if let Some((_, image)) = req.secondary {
                let remaining = self
                    .color_prep_budget_bytes
                    .saturating_sub(next_cache.byte_len());
                match prepare_owned_surface_with_budget(image, &effects, remaining) {
                    PreparedSurfaceOutcome::ZeroCopy => {}
                    PreparedSurfaceOutcome::Owned(buf) => next_cache.secondary = Some(buf),
                    PreparedSurfaceOutcome::OnDemandSrgbTile => {
                        next_cache.secondary_on_demand = true;
                    }
                }
            }
            self.color_prep = next_cache;
            #[cfg(test)]
            {
                self.color_prep_builds += 1;
            }
        }
        let apply_monitor_lut = self.ensure_monitor_lut(&effects);
        let rects = split_dual_page_rects_for_pages(
            req.phys_width,
            req.phys_height,
            8,
            req.reading_mode,
            req.secondary.is_some(),
        );
        // Color prep is cached by (primary+secondary load/source identities, mode, monitor ICC)
        // and kept alive here so tile reads borrow it across pan/zoom frames without rebuilding.
        let primary_src = cached_tile_source(
            req.primary,
            self.color_prep.primary.as_ref(),
            self.color_prep.primary_on_demand,
            effects.color_management_mode,
        );
        let secondary_src = req.secondary.map(|(sec_id, sec_img)| {
            (
                sec_id,
                sec_img,
                cached_tile_source(
                    sec_img,
                    self.color_prep.secondary.as_ref(),
                    self.color_prep.secondary_on_demand,
                    effects.color_management_mode,
                ),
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
            apply_monitor_lut,
            ..RenderEffects::default()
        };
        let frame = self.session.render_frame_with_effects(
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
        self.color_prep.evict_image(id.get());
        self.touched_image_ids.remove(&id.get());
        let _ = self.session.evict_image(id.get());
    }

    fn release_offscreen_target(&mut self) {
        self.color_prep.clear();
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
