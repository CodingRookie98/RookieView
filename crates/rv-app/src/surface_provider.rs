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
        rgba8: Vec<u8>,
        color: ColorInfo,
    },
    OwnedRgba16F {
        width: u32,
        height: u32,
        rgba16f: Vec<u16>,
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

fn rgba8_is_plain_srgb(color: &ColorInfo) -> bool {
    color.icc_profile.is_none()
        && !color.is_hdr
        && color.primaries == ColorPrimaries::Bt709
        && matches!(
            color.transfer,
            TransferFunction::Srgb | TransferFunction::Unknown
        )
}

/// Prepare a GPU tile source with v0.3.0 color management: Rgba8 is transformed through
/// moxcms source->sRGB or source->monitor before upload; Rgba16F linear pixels are converted
/// from wider primaries into the linear Rec.709 working space before the WGSL pipeline.
fn prepare_surface_tile_source<'a>(
    image: &'a DecodedImage,
    effects: &SurfaceRenderEffects,
) -> SurfaceTileSource<'a> {
    match &image.pixels {
        PixelBuffer::Rgba8(bytes) => {
            let mode = effects.color_management_mode;
            if mode == ColorManagementMode::Off
                || (mode == ColorManagementMode::Srgb && rgba8_is_plain_srgb(&image.color))
            {
                return SurfaceTileSource::Rgba8(BorrowedRgbaTileSource {
                    width: image.width,
                    height: image.height,
                    rgba8: bytes,
                    color: image.color.clone(),
                });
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
                return SurfaceTileSource::Rgba8(BorrowedRgbaTileSource {
                    width: image.width,
                    height: image.height,
                    rgba8: bytes,
                    color: image.color.clone(),
                });
            }
            SurfaceTileSource::OwnedRgba8 {
                width: image.width,
                height: image.height,
                rgba8: managed,
                color: image.color.clone(),
            }
        }
        PixelBuffer::Rgba16F(words) => {
            if let Some(converted) =
                rv_image::color::convert_linear_rgba16f_to_rec709(words, &image.color)
            {
                let mut working = image.color.clone();
                working.primaries = ColorPrimaries::Bt709;
                working.transfer = TransferFunction::Linear;
                working.icc_profile = None;
                working.icc_description = None;
                return SurfaceTileSource::OwnedRgba16F {
                    width: image.width,
                    height: image.height,
                    rgba16f: converted,
                    color: working,
                };
            }
            SurfaceTileSource::Rgba16F(BorrowedRgba16FTileSource {
                width: image.width,
                height: image.height,
                rgba16f: words,
                color: image.color.clone(),
            })
        }
    }
}
pub(crate) struct WgpuSurfaceProvider {
    session: ViewportRenderSession,
    uploaded_color_identity: Option<(ColorManagementMode, Option<Arc<[u8]>>)>,
    touched_image_ids: HashSet<u64>,
}

impl WgpuSurfaceProvider {
    pub(crate) fn new(session: ViewportRenderSession) -> Self {
        Self {
            session,
            uploaded_color_identity: None,
            touched_image_ids: HashSet::new(),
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
        if self.uploaded_color_identity.as_ref() != Some(&color_identity) {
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
        let rects = split_dual_page_rects_for_pages(
            req.phys_width,
            req.phys_height,
            8,
            req.reading_mode,
            req.secondary.is_some(),
        );
        // Apply color management before upload; Rgba8 plain sRGB stays zero-copy and Rgba16F
        // keeps linear half-float precision (no 8-bit downsampling).
        let primary_src = prepare_surface_tile_source(req.primary, &effects);
        let secondary_src = req.secondary.map(|(sec_id, sec_img)| {
            (
                sec_id,
                sec_img,
                prepare_surface_tile_source(sec_img, &effects),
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
mod surface_pipeline_tests {
    use super::*;
    use rv_core::{
        ColorInfo, ColorManagementMode, ColorPrimaries, FormatKind, ImageAdjustments,
        ImageFilterKind, ImageTransform, ReadingMode, ResampleFilterKind, ToneMapOperator,
        TransferFunction,
    };
    use rv_render::wgpu_engine::WgpuGpuContext;
    use rv_ui::presenter::{SurfaceRenderEffects, SurfaceRenderRequest, ViewportSurfaceProvider};

    fn hdr_two_point_zero() -> DecodedImage {
        DecodedImage::from_rgba16f(
            1,
            1,
            // IEEE 754 binary16: 2.0 = 0x4000, 1.0 = 0x3c00.
            vec![0x4000, 0x4000, 0x4000, 0x3c00],
            FormatKind::Hdr,
        )
        .with_color(ColorInfo {
            is_hdr: true,
            ..ColorInfo::srgb()
        })
    }

    fn rgba8_solid(r: u8, g: u8, b: u8) -> DecodedImage {
        DecodedImage::from_rgba8(1, 1, vec![r, g, b, 255], FormatKind::Png)
    }

    fn request_for(image: &DecodedImage, primary_id: u64) -> SurfaceRenderRequest<'_> {
        SurfaceRenderRequest {
            primary_id: LoadId::new(primary_id),
            primary: image,
            secondary: None,
            transform: ImageTransform::new(),
            reading_mode: ReadingMode::Single,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            phys_width: image.width,
            phys_height: image.height,
            filter: ResampleFilterKind::Bilinear,
            is_interacting: false,
            checkerboard: false,
            canvas_bg: 0x202020,
        }
    }

    fn bgra_rgb(frame: &SurfaceFrame, index: usize) -> [u8; 3] {
        let offset = index * 4;
        [
            frame.bgra8[offset + 2],
            frame.bgra8[offset + 1],
            frame.bgra8[offset],
        ]
    }

    #[test]
    fn surface_tile_source_keeps_rgba16f_words_without_downsampling() {
        let words = vec![
            0x4000, 0x3800, 0x0000, 0x3c00, 0x3c00, 0x4200, 0x3400, 0x3c00,
        ];
        let image = DecodedImage::from_rgba16f(2, 1, words.clone(), FormatKind::Hdr).with_color(
            ColorInfo {
                is_hdr: true,
                ..ColorInfo::srgb()
            },
        );
        let source = prepare_surface_tile_source(&image, &SurfaceRenderEffects::default());
        assert_eq!(source.pixel_format(), TilePixelFormat::Rgba16Float);
        assert!(source.color_info().is_hdr);
        let rect = TileRect {
            key: rv_render::TileKey {
                image_id: 1,
                level: 0,
                col: 0,
                row: 0,
            },
            x: 0,
            y: 0,
            width: 2,
            height: 1,
        };
        let mut out = Vec::new();
        source.read_tile_rgba16f(rect, &mut out);
        assert_eq!(out, words, "Rgba16F words must be copied losslessly");

        let rgba8 = DecodedImage::from_rgba8(1, 1, vec![10, 20, 30, 255], FormatKind::Png);
        let source8 = prepare_surface_tile_source(&rgba8, &SurfaceRenderEffects::default());
        assert_eq!(source8.pixel_format(), TilePixelFormat::Rgba8Unorm);
        let mut out8 = Vec::new();
        source8.read_tile_rgba8(
            TileRect {
                key: rect.key,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            &mut out8,
        );
        assert_eq!(out8, vec![10, 20, 30, 255]);
    }

    #[test]
    fn wgpu_surface_provider_forwards_rgba16f_tone_map_color_and_filter_effects() {
        let Ok(context) = WgpuGpuContext::new() else {
            eprintln!("[rv-app surface test] skipping: no local wgpu adapter");
            return;
        };
        let gpu = Arc::new(context);
        let new_provider = || {
            WgpuSurfaceProvider::new(ViewportRenderSession::new(
                Arc::clone(&gpu),
                RenderBudget {
                    tile_size_px: 512,
                    gpu_cache_bytes: 8 * 1024 * 1024,
                },
            ))
        };

        // 1) Rgba16F HDR 2.0 reaches WGSL un-downsampled and tone-map choice is forwarded.
        let hdr = hdr_two_point_zero();
        let req = request_for(&hdr, 1);
        let mut provider = new_provider();
        let bt2408 = provider
            .render_surface_with_effects(
                &req,
                SurfaceRenderEffects {
                    tone_map_operator: ToneMapOperator::Bt2408,
                    ..SurfaceRenderEffects::default()
                },
            )
            .expect("BT.2408 HDR surface");
        let reinhard = provider
            .render_surface_with_effects(
                &req,
                SurfaceRenderEffects {
                    tone_map_operator: ToneMapOperator::Reinhard,
                    ..SurfaceRenderEffects::default()
                },
            )
            .expect("Reinhard HDR surface");
        let bt_px = bgra_rgb(&bt2408, 0);
        let rh_px = bgra_rgb(&reinhard, 0);
        assert!(
            bt_px[0].abs_diff(250) <= 3,
            "BT.2408 2.0 -> 250, got {bt_px:?}"
        );
        assert!(
            rh_px[0].abs_diff(213) <= 3,
            "Reinhard 2.0 -> 213, got {rh_px:?}"
        );
        assert_ne!(bt2408.bgra8, reinhard.bgra8);
        assert_eq!((bt2408.bgra8[3], reinhard.bgra8[3]), (255, 255));
        // Downsampled RGBA8 fallback would clip 2.0 to white (255) for both tone maps.
        assert!(bt_px[0] < 255 && rh_px[0] < 255);

        // 2) Color adjustments are forwarded (Invert on an Rgba8 SDR surface).
        let white = rgba8_solid(255, 255, 255);
        let white_req = request_for(&white, 2);
        let baseline = provider
            .render_surface_with_effects(&white_req, SurfaceRenderEffects::default())
            .expect("baseline white");
        assert_eq!(bgra_rgb(&baseline, 0), [255, 255, 255]);
        let inverted = provider
            .render_surface_with_effects(
                &white_req,
                SurfaceRenderEffects {
                    adjustments: ImageAdjustments {
                        invert: true,
                        ..ImageAdjustments::default()
                    },
                    ..SurfaceRenderEffects::default()
                },
            )
            .expect("inverted surface");
        assert_eq!(
            bgra_rgb(&inverted, 0),
            [0, 0, 0],
            "invert adjustment must be forwarded"
        );

        // 3) ImageFilterKind is forwarded: Soften on a 3x3 white impulse spreads energy.
        let mut pixels = vec![0u8; 3 * 3 * 4];
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        pixels[4 * 4..4 * 4 + 4].copy_from_slice(&[255, 255, 255, 255]);
        let impulse = DecodedImage::from_rgba8(3, 3, pixels, FormatKind::Png);
        let impulse_req = request_for(&impulse, 3);
        let sharp = provider
            .render_surface_with_effects(&impulse_req, SurfaceRenderEffects::default())
            .expect("unfiltered impulse");
        let softened = provider
            .render_surface_with_effects(
                &impulse_req,
                SurfaceRenderEffects {
                    image_filter: ImageFilterKind::Soften,
                    ..SurfaceRenderEffects::default()
                },
            )
            .expect("softened impulse");
        assert_eq!(bgra_rgb(&sharp, 4), [255, 255, 255]);
        let center = bgra_rgb(&softened, 4);
        assert!(
            center[0].abs_diff(64) <= 3,
            "Soften must filter the center impulse to ~64, got {center:?}"
        );
        assert_ne!(sharp.bgra8, softened.bgra8);
    }

    #[test]
    fn wgpu_surface_provider_applies_off_srgb_monitor_management_to_display_p3() {
        let Ok(context) = WgpuGpuContext::new() else {
            eprintln!("[rv-app surface test] skipping: no local wgpu adapter");
            return;
        };
        let p3_icc = moxcms::ColorProfile::new_display_p3()
            .encode()
            .unwrap_or_else(|error| panic!("encode P3 ICC: {error}"));
        let adobe_icc = moxcms::ColorProfile::new_adobe_rgb()
            .encode()
            .unwrap_or_else(|error| panic!("encode Adobe RGB ICC: {error}"));
        let raw = vec![180, 120, 60, 255];
        let color = ColorInfo {
            primaries: ColorPrimaries::DisplayP3,
            icc_profile: Some(Arc::from(p3_icc)),
            icc_description: Some("Display P3".to_owned()),
            ..ColorInfo::srgb()
        };
        let image =
            DecodedImage::from_rgba8(1, 1, raw.clone(), FormatKind::Png).with_color(color.clone());
        let req = request_for(&image, 1);
        let gpu = Arc::new(context);
        let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
            Arc::clone(&gpu),
            RenderBudget {
                tile_size_px: 512,
                gpu_cache_bytes: 8 * 1024 * 1024,
            },
        ));
        let effects = |mode, monitor: Option<Vec<u8>>| SurfaceRenderEffects {
            color_management_mode: mode,
            monitor_icc: monitor.map(Arc::from),
            ..SurfaceRenderEffects::default()
        };
        let expected_for = |mode, monitor: Option<&[u8]>| {
            let mut pixels = raw.clone();
            let report =
                rv_image::color::apply_color_management_rgba8(&mut pixels, &color, mode, monitor);
            assert!(report.warning.is_none(), "{report:?}");
            [pixels[0], pixels[1], pixels[2]]
        };
        let off_frame = provider
            .render_surface_with_effects(&req, effects(ColorManagementMode::Off, None))
            .expect("off surface");
        let srgb_frame = provider
            .render_surface_with_effects(&req, effects(ColorManagementMode::Srgb, None))
            .expect("srgb surface");
        let monitor_frame = provider
            .render_surface_with_effects(
                &req,
                effects(ColorManagementMode::Monitor, Some(adobe_icc.clone())),
            )
            .expect("monitor surface");
        let fallback_frame = provider
            .render_surface_with_effects(&req, effects(ColorManagementMode::Monitor, None))
            .expect("monitor fallback surface");

        let off = bgra_rgb(&off_frame, 0);
        let srgb = bgra_rgb(&srgb_frame, 0);
        let monitor = bgra_rgb(&monitor_frame, 0);
        let fallback = bgra_rgb(&fallback_frame, 0);
        let expected_off = expected_for(ColorManagementMode::Off, None);
        let expected_srgb = expected_for(ColorManagementMode::Srgb, None);
        let expected_monitor = expected_for(ColorManagementMode::Monitor, Some(&adobe_icc));
        for (actual, expected, label) in [
            (off, expected_off, "Off"),
            (srgb, expected_srgb, "Srgb"),
            (monitor, expected_monitor, "Monitor"),
            (fallback, expected_srgb, "Monitor fallback"),
        ] {
            for channel in 0..3 {
                assert!(
                    actual[channel].abs_diff(expected[channel]) <= 3,
                    "{label} channel {channel}: got {actual:?}, expected {expected:?}"
                );
            }
        }
        assert_ne!(
            off, srgb,
            "Display P3 -> sRGB must differ from raw Off pixels"
        );
        assert_ne!(
            srgb, monitor,
            "sRGB target and Adobe RGB monitor target must differ"
        );
        assert_ne!(off, monitor);
        assert_eq!(
            fallback, srgb,
            "unavailable monitor ICC must fail closed to sRGB"
        );
        assert_ne!(fallback, off);
    }

    #[test]
    fn surface_provider_converts_rgba16f_wide_primaries_to_linear_rec709_working_space() {
        let Ok(context) = WgpuGpuContext::new() else {
            eprintln!("[rv-app surface test] skipping: no local wgpu adapter");
            return;
        };
        let half = |value: f32| rv_image::color::f32_to_f16(value);
        let raw_words = vec![half(0.2), half(0.8), half(0.1), half(1.0)];
        let p3 = ColorInfo {
            primaries: ColorPrimaries::DisplayP3,
            transfer: TransferFunction::Linear,
            is_hdr: true,
            ..ColorInfo::srgb()
        };
        let bt709 = ColorInfo {
            primaries: ColorPrimaries::Bt709,
            transfer: TransferFunction::Linear,
            is_hdr: true,
            ..ColorInfo::srgb()
        };
        let converted = rv_image::color::convert_linear_rgba16f_to_rec709(&raw_words, &p3)
            .expect("Display P3 linear RGBA16F has a Rec.709 conversion matrix");
        assert_ne!(
            converted, raw_words,
            "working-space conversion must change wide-gamut samples"
        );
        let p3_image =
            DecodedImage::from_rgba16f(1, 1, raw_words.clone(), FormatKind::Hdr).with_color(p3);
        let raw_709_image =
            DecodedImage::from_rgba16f(1, 1, raw_words, FormatKind::Hdr).with_color(bt709.clone());
        let converted_image =
            DecodedImage::from_rgba16f(1, 1, converted, FormatKind::Hdr).with_color(bt709);
        let gpu = Arc::new(context);
        let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
            Arc::clone(&gpu),
            RenderBudget {
                tile_size_px: 512,
                gpu_cache_bytes: 8 * 1024 * 1024,
            },
        ));
        let p3_req = request_for(&p3_image, 1);
        let raw_req = request_for(&raw_709_image, 2);
        let converted_req = request_for(&converted_image, 3);
        let p3_frame = provider
            .render_surface_with_effects(&p3_req, SurfaceRenderEffects::default())
            .expect("P3 Rgba16F surface");
        let raw_frame = provider
            .render_surface_with_effects(&raw_req, SurfaceRenderEffects::default())
            .expect("raw Rgba16F surface");
        let converted_frame = provider
            .render_surface_with_effects(&converted_req, SurfaceRenderEffects::default())
            .expect("converted Rgba16F surface");
        assert_ne!(
            p3_frame.bgra8, raw_frame.bgra8,
            "wide-gamut Rgba16F must be converted before the WGSL pipeline"
        );
        assert_eq!(
            p3_frame.bgra8, converted_frame.bgra8,
            "P3 Rgba16F output must match explicitly converted linear Rec.709 input"
        );
        assert_ne!(converted_frame.bgra8, raw_frame.bgra8);
    }
}
