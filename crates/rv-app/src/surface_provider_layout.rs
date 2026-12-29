// SPDX-License-Identifier: GPL-3.0-only
//! Dual-spread page placement helpers extracted from `surface_provider.rs`.

use rv_core::{DecodedImage, LoadId, ReadingMode};
use rv_render::DualPageRects;
use rv_render::tile_cache::ViewportRect;
use rv_render::wgpu_engine::{PageLayer, TilePixelSource};
use rv_ui::presenter::SurfaceRenderRequest;

pub(crate) fn build_page_layers<'a, S: TilePixelSource>(
    req: &SurfaceRenderRequest<'_>,
    rects: DualPageRects,
    primary_src: &'a S,
    secondary_src: Option<&'a (LoadId, &'a DecodedImage, S)>,
) -> Vec<PageLayer<'a>> {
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
            source: primary_src,
        });
        return pages;
    }
    let primary_dims = req
        .transform
        .size_after(req.primary.width, req.primary.height);
    let secondary_dims =
        secondary_src.map(|(_, simg, _)| req.transform.size_after(simg.width, simg.height));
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
        source: primary_src,
    });
    if let (Some(sec_rect), Some((sec_id, sec_img, sec_src)), Some(sec_place)) =
        (rects.secondary, secondary_src, layout.secondary)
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
    pages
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
