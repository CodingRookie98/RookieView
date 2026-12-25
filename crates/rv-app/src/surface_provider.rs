// SPDX-License-Identifier: GPL-3.0-only
//! GPU surface provider and dual-spread layout extracted from `main.rs`.

use std::sync::{Arc, OnceLock};

use rv_core::{ImageError, LoadId, ReadingMode};
use rv_render::RenderBudget;
use rv_render::tile_cache::{TileRect, ViewportRect, split_dual_page_rects_for_pages};
use rv_render::wgpu_engine::{
    PageLayer, RenderScene, TilePixelSource, ViewportRenderSession, WgpuGpuContext,
};
use rv_ui::presenter::{SurfaceFrame, SurfaceRenderRequest, ViewportSurfaceProvider};
use rv_ui::shell::{SurfaceProviderInit, SurfaceProviderPoller};

pub(crate) struct BorrowedRgbaTileSource<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba8: &'a [u8],
}

impl TilePixelSource for BorrowedRgbaTileSource<'_> {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        let step = 1u32 << rect.key.level.min(10);
        dst.clear();
        dst.reserve(rect.byte_len());
        if step == 1 {
            let src_stride = (self.width as usize) * 4;
            let row_bytes = (rect.width as usize) * 4;
            for ty in 0..rect.height {
                let sy = (rect.y + ty).min(self.height.saturating_sub(1)) as usize;
                let sx = (rect.x as usize).min(self.width as usize);
                let start = sy * src_stride + sx * 4;
                let avail = self.rgba8.len().saturating_sub(start).min(row_bytes);
                if avail > 0 {
                    dst.extend_from_slice(&self.rgba8[start..start + avail]);
                }
                if avail < row_bytes {
                    dst.resize(dst.len() + (row_bytes - avail), 0);
                }
            }
            return;
        }
        for ty in 0..rect.height {
            let sy = ((rect.y + ty) * step).min(self.height.saturating_sub(1));
            let row_base = (sy as usize) * (self.width as usize) * 4;
            for tx in 0..rect.width {
                let sx = ((rect.x + tx) * step).min(self.width.saturating_sub(1));
                let idx = row_base + (sx as usize) * 4;
                if let Some(pixel) = self.rgba8.get(idx..idx + 4) {
                    dst.extend_from_slice(pixel);
                } else {
                    dst.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
    }
}

pub(crate) struct WgpuSurfaceProvider {
    session: ViewportRenderSession,
}

impl WgpuSurfaceProvider {
    pub(crate) fn new(session: ViewportRenderSession) -> Self {
        Self { session }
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

impl ViewportSurfaceProvider for WgpuSurfaceProvider {
    fn render_surface(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
    ) -> Result<SurfaceFrame, ImageError> {
        let rects = split_dual_page_rects_for_pages(
            req.phys_width,
            req.phys_height,
            8,
            req.reading_mode,
            req.secondary.is_some(),
        );
        // T-0b keeps the existing RGBA8 tile path: RGBA8 sources are borrowed zero-copy and
        // linear RGBA16F sources use the SDR fallback until the linear GPU pipeline lands.
        let primary_sdr = req.primary.to_rgba8_sdr();
        let primary_src = BorrowedRgbaTileSource {
            width: req.primary.width,
            height: req.primary.height,
            rgba8: primary_sdr.as_ref(),
        };
        let secondary_sdr = req
            .secondary
            .map(|(sec_id, sec_img)| (sec_id, sec_img, sec_img.to_rgba8_sdr()));
        let secondary_src = secondary_sdr.as_ref().map(|(sec_id, sec_img, sdr)| {
            (
                *sec_id,
                *sec_img,
                BorrowedRgbaTileSource {
                    width: sec_img.width,
                    height: sec_img.height,
                    rgba8: sdr.as_ref(),
                },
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

        let frame = self.session.render_frame(&RenderScene {
            viewport_width: req.phys_width,
            viewport_height: req.phys_height,
            filter: req.filter,
            is_interacting: req.is_interacting,
            checkerboard: req.checkerboard,
            checkerboard_size_px: 8.0,
            clear_color: rv_ui::theme::rgb_u32_to_rgba_f32(req.canvas_bg),
            pages: &pages,
        })?;

        Ok(SurfaceFrame {
            width: frame.width,
            height: frame.height,
            bgra8: frame.bgra8,
        })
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
