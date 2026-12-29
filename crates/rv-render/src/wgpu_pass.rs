// SPDX-License-Identifier: GPL-3.0-only

//! Private GPU tile pass helpers split from `wgpu_engine`.

use bytemuck::{Pod, Zeroable};
use rv_core::{ImageError, ResampleFilterKind};

use crate::d4::{d4_disp_to_src, d4_src_to_disp, encode_d4, encode_filter};
use crate::effects::{
    F16_MAX_FINITE, OutputColorSpace, PQ_MAX_LUMINANCE_NITS, RenderEffects, TileEffectUniforms,
    encode_backdrop_mode,
};
use crate::tile_cache::{TileRect, mip_dimensions};
use crate::tile_source::TilePixelFormat;
use crate::wgpu_engine::{PageLayer, RenderScene, WgpuGpuContext};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct TileUniforms {
    ndc_rect: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
    effects: TileEffectUniforms,
}

pub(crate) struct GpuTile {
    pub(crate) _texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: TilePixelFormat,
}

pub(crate) struct OffscreenTarget {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) bytes_per_pixel: u32,
    pub(crate) bytes_per_row: u32,
    pub(crate) texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) staging: wgpu::Buffer,
}

/// Select a `wgpu` instance and high-performance adapter, preferring DX12 on Windows so Route A
/// native HDR underlay surfaces share a compatible adapter (falling back to `PRIMARY` only when
/// DX12 adapter selection fails).
pub(crate) fn select_instance_and_adapter() -> Result<(wgpu::Instance, wgpu::Adapter), ImageError> {
    let req_opts = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        ..Default::default()
    };
    #[cfg(target_os = "windows")]
    {
        let dx12 = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        if let Ok(adapter) = crate::d4::block_on(dx12.request_adapter(&req_opts)) {
            return Ok((dx12, adapter));
        }
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = crate::d4::block_on(instance.request_adapter(&req_opts))
        .map_err(|e| ImageError::Decode(format!("no suitable GPU adapter: {e}")))?;
    Ok((instance, adapter))
}

/// Byte width of supported offscreen/swapchain render target formats.
pub(crate) fn texture_format_bytes_per_pixel(
    format: wgpu::TextureFormat,
) -> Result<u32, ImageError> {
    match format {
        wgpu::TextureFormat::Bgra8Unorm
        | wgpu::TextureFormat::Rgba8Unorm
        | wgpu::TextureFormat::Rgb10a2Unorm => Ok(4),
        wgpu::TextureFormat::Rgba16Float => Ok(8),
        other => Err(ImageError::Decode(format!(
            "unsupported render target format: {other:?}"
        ))),
    }
}

pub(crate) struct TileDrawCall {
    bind_group: wgpu::BindGroup,
    scissor: [u32; 4],
}

pub(crate) struct PageVisibility {
    img_x0: f32,
    img_y0: f32,
    img_w_px: f32,
    img_h_px: f32,
    lvl_dims: (u32, u32),
    filter_used: ResampleFilterKind,
    scissor: [u32; 4],
    pub(crate) src_rect: (f32, f32, f32, f32),
}

pub(crate) fn validate_page_layer(page: &PageLayer<'_>) -> Result<(), ImageError> {
    if page.image_width == 0 || page.image_height == 0 || !page.zoom.is_finite() || page.zoom <= 0.0
    {
        return Err(ImageError::Decode(format!(
            "invalid page dimensions {}x{} zoom {}",
            page.image_width, page.image_height, page.zoom
        )));
    }
    if !page.offset_x.is_finite() || !page.offset_y.is_finite() {
        return Err(ImageError::Decode(format!(
            "invalid page offset ({}, {})",
            page.offset_x, page.offset_y
        )));
    }
    let rect = page.target_rect;
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width < 0.0
        || rect.height < 0.0
    {
        return Err(ImageError::Decode(format!(
            "invalid page target_rect ({}, {}, {}, {})",
            rect.x, rect.y, rect.width, rect.height
        )));
    }
    Ok(())
}

pub(crate) fn compute_page_visibility(
    viewport_width: u32,
    viewport_height: u32,
    page: &PageLayer<'_>,
    mip_level: u32,
    filter_used: ResampleFilterKind,
) -> Option<PageVisibility> {
    let vw = viewport_width as f32;
    let vh = viewport_height as f32;
    let (disp_w, disp_h) = page
        .transform
        .size_after(page.image_width, page.image_height);
    let img_x0 = page.target_rect.x + page.offset_x;
    let img_y0 = page.target_rect.y + page.offset_y;
    let img_w_px = disp_w as f32 * page.zoom;
    let img_h_px = disp_h as f32 * page.zoom;

    let vis_x0 = img_x0.max(page.target_rect.x).max(0.0);
    let vis_y0 = img_y0.max(page.target_rect.y).max(0.0);
    let vis_x1 = (img_x0 + img_w_px)
        .min(page.target_rect.x + page.target_rect.width)
        .min(vw);
    let vis_y1 = (img_y0 + img_h_px)
        .min(page.target_rect.y + page.target_rect.height)
        .min(vh);

    if vis_x0 >= vis_x1 || vis_y0 >= vis_y1 || img_w_px <= 0.0 || img_h_px <= 0.0 {
        return None;
    }

    let sx = (vis_x0.floor().max(0.0) as u32).min(viewport_width);
    let sy = (vis_y0.floor().max(0.0) as u32).min(viewport_height);
    let ex = (vis_x1.ceil().max(0.0) as u32).min(viewport_width);
    let ey = (vis_y1.ceil().max(0.0) as u32).min(viewport_height);
    if ex <= sx || ey <= sy {
        return None;
    }

    let dx0 = ((vis_x0 - img_x0) / img_w_px).clamp(0.0, 1.0);
    let dy0 = ((vis_y0 - img_y0) / img_h_px).clamp(0.0, 1.0);
    let dx1 = ((vis_x1 - img_x0) / img_w_px).clamp(0.0, 1.0);
    let dy1 = ((vis_y1 - img_y0) / img_h_px).clamp(0.0, 1.0);

    let (sa_x, sa_y) = d4_disp_to_src(dx0, dy0, page.transform);
    let (sb_x, sb_y) = d4_disp_to_src(dx1, dy1, page.transform);
    let src_rect = (
        sa_x.min(sb_x) * page.image_width as f32,
        sa_y.min(sb_y) * page.image_height as f32,
        sa_x.max(sb_x) * page.image_width as f32,
        sa_y.max(sb_y) * page.image_height as f32,
    );

    Some(PageVisibility {
        img_x0,
        img_y0,
        img_w_px,
        img_h_px,
        lvl_dims: mip_dimensions(page.image_width, page.image_height, mip_level),
        filter_used,
        scissor: [sx, sy, ex - sx, ey - sy],
        src_rect,
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "tile draw call builder binds GPU context, scene, effects, page, visibility, tile rect, tile texture and optional 3D LUT"
)]
pub(crate) fn build_tile_draw_call(
    gpu: &WgpuGpuContext,
    scene: &RenderScene<'_>,
    effects: &RenderEffects,
    page: &PageLayer<'_>,
    vis: &PageVisibility,
    rect: TileRect,
    gpu_tile: &GpuTile,
    lut_view: &wgpu::TextureView,
    lut_size: u32,
    has_monitor_lut: bool,
) -> TileDrawCall {
    let su0 = rect.x as f32 / vis.lvl_dims.0 as f32;
    let sv0 = rect.y as f32 / vis.lvl_dims.1 as f32;
    let su1 = (rect.x + rect.width) as f32 / vis.lvl_dims.0 as f32;
    let sv1 = (rect.y + rect.height) as f32 / vis.lvl_dims.1 as f32;

    let (da_x, da_y) = d4_src_to_disp(su0, sv0, page.transform);
    let (db_x, db_y) = d4_src_to_disp(su1, sv1, page.transform);

    let px_x0 = vis.img_x0 + da_x.min(db_x) * vis.img_w_px;
    let px_y0 = vis.img_y0 + da_y.min(db_y) * vis.img_h_px;
    let px_x1 = vis.img_x0 + da_x.max(db_x) * vis.img_w_px;
    let px_y1 = vis.img_y0 + da_y.max(db_y) * vis.img_h_px;

    let vw = scene.viewport_width as f32;
    let vh = scene.viewport_height as f32;
    let source_is_hdr = page.source.color_info().is_hdr;
    let source_is_float = gpu_tile.format == TilePixelFormat::Rgba16Float;
    let gamut_matrix = page.source.gamut_matrix().or(effects.gamut_matrix);
    let lut_active = has_monitor_lut
        && effects.apply_monitor_lut
        && effects.output_color_space == OutputColorSpace::SdrSrgb;
    let uniforms = TileUniforms {
        ndc_rect: [
            (px_x0 / vw) * 2.0 - 1.0,
            1.0 - (px_y0 / vh) * 2.0,
            (px_x1 / vw) * 2.0 - 1.0,
            1.0 - (px_y1 / vh) * 2.0,
        ],
        params: [
            gpu_tile.width as f32,
            gpu_tile.height as f32,
            encode_filter(vis.filter_used) as f32,
            encode_d4(page.transform) as f32,
        ],
        extra: [
            encode_backdrop_mode(scene.checkerboard, effects.transparency_bg_mode),
            if scene.checkerboard_size_px.is_finite() {
                scene.checkerboard_size_px.max(2.0)
            } else {
                8.0
            },
            lut_size.max(1) as f32,
            if lut_active { 1.0 } else { 0.0 },
        ],
        effects: TileEffectUniforms::from_effects_with_scene(
            effects,
            source_is_hdr,
            source_is_float,
            gamut_matrix,
            scene.clear_color,
        ),
    };

    let ubuf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rv-tile-uniform"),
        size: size_of::<TileUniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&ubuf, 0, bytemuck::bytes_of(&uniforms));

    let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rv-tile-bg"),
        layout: &gpu.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: ubuf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&gpu_tile.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&gpu.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(lut_view),
            },
        ],
    });
    TileDrawCall {
        bind_group,
        scissor: vis.scissor,
    }
}

/// Convert an sRGB-encoded canvas clear color into the active render pass output space.
///
/// `SdrSrgb` returns `clear_color` unchanged; `ScRgbLinear` and `Hdr10Pq` apply exact sRGB EOTF
/// first so letterbox bars match `TransparencyBgMode::ThemeBg` inside `shader.wgsl`.
pub(crate) fn encode_clear_color_for_output(
    clear_color: [f32; 4],
    effects: &RenderEffects,
) -> [f32; 4] {
    if effects.output_color_space == OutputColorSpace::SdrSrgb {
        return clear_color;
    }
    let srgb_to_linear = |v: f32| {
        let c = v.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lin = [
        srgb_to_linear(clear_color[0]),
        srgb_to_linear(clear_color[1]),
        srgb_to_linear(clear_color[2]),
    ];
    let rgb = match effects.output_color_space {
        OutputColorSpace::SdrSrgb => lin,
        OutputColorSpace::ScRgbLinear => {
            let scale = if effects.sdr_white_scale.is_finite() && effects.sdr_white_scale > 0.0 {
                effects.sdr_white_scale
            } else {
                1.0
            };
            lin.map(|c| (c * scale).clamp(0.0, F16_MAX_FINITE))
        }
        OutputColorSpace::Hdr10Pq => {
            let white_nits = effects.sdr_white_nits();
            let bt2020 = [
                (0.627_403_9 * lin[0] + 0.329_283 * lin[1] + 0.043_313_1 * lin[2]).max(0.0),
                (0.069_097_3 * lin[0] + 0.919_540_4 * lin[1] + 0.011_362_3 * lin[2]).max(0.0),
                (0.016_391_4 * lin[0] + 0.088_013_3 * lin[1] + 0.895_595_3 * lin[2]).max(0.0),
            ];
            let m1 = 2610.0_f32 / 16384.0;
            let m2 = (2523.0_f32 / 4096.0) * 128.0;
            let c1 = 3424.0_f32 / 4096.0;
            let c2 = (2413.0_f32 / 4096.0) * 32.0;
            let c3 = (2392.0_f32 / 4096.0) * 32.0;
            bt2020.map(|c| {
                let x = ((c * white_nits) / PQ_MAX_LUMINANCE_NITS).clamp(0.0, 1.0);
                if x <= 0.0 {
                    0.0
                } else {
                    let xm1 = x.powf(m1);
                    ((c1 + c2 * xm1) / (1.0 + c3 * xm1))
                        .clamp(0.0, 1.0)
                        .powf(m2)
                }
            })
        }
    };
    [rgb[0], rgb[1], rgb[2], clear_color[3]]
}

pub(crate) fn record_render_pass(
    pipeline: &wgpu::RenderPipeline,
    target: &OffscreenTarget,
    clear_color: [f32; 4],
    draw_calls: &[TileDrawCall],
    encoder: &mut wgpu::CommandEncoder,
) {
    record_render_pass_to_view(pipeline, &target.view, clear_color, draw_calls, encoder);
}

pub(crate) fn record_render_pass_to_view(
    pipeline: &wgpu::RenderPipeline,
    view: &wgpu::TextureView,
    clear_color: [f32; 4],
    draw_calls: &[TileDrawCall],
    encoder: &mut wgpu::CommandEncoder,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("rv-tile-pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: f64::from(clear_color[0]),
                    g: f64::from(clear_color[1]),
                    b: f64::from(clear_color[2]),
                    a: f64::from(clear_color[3]),
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    for call in draw_calls {
        pass.set_scissor_rect(
            call.scissor[0],
            call.scissor[1],
            call.scissor[2],
            call.scissor[3],
        );
        pass.set_bind_group(0, &call.bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}

pub(crate) fn record_target_copy(target: &OffscreenTarget, encoder: &mut wgpu::CommandEncoder) {
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target.texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &target.staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(target.bytes_per_row),
                rows_per_image: Some(target.height),
            },
        },
        wgpu::Extent3d {
            width: target.width,
            height: target.height,
            depth_or_array_layers: 1,
        },
    );
}

pub(crate) fn readback_staging_buffer(
    device: &wgpu::Device,
    target: &OffscreenTarget,
    submission_index: Option<wgpu::SubmissionIndex>,
) -> Result<Vec<u8>, ImageError> {
    let slice = target.staging.slice(..);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index,
            timeout: None,
        })
        .map_err(|e| ImageError::Decode(format!("GPU device poll failed: {e}")))?;
    rx.recv()
        .map_err(|e| ImageError::Decode(format!("staging map channel closed: {e}")))?
        .map_err(|e| ImageError::Decode(format!("failed to map staging buffer: {e}")))?;

    let mapped = slice
        .get_mapped_range()
        .map_err(|e| ImageError::Decode(format!("failed to read mapped staging buffer: {e}")))?;
    let row_bytes = (target.width as usize).saturating_mul(target.bytes_per_pixel as usize);
    let stride = target.bytes_per_row as usize;
    let total_bytes = row_bytes.saturating_mul(target.height as usize);
    let mut pixels = Vec::with_capacity(total_bytes);
    if stride == row_bytes {
        pixels.extend_from_slice(&mapped[..total_bytes]);
    } else {
        for row in 0..target.height as usize {
            let start = row * stride;
            pixels.extend_from_slice(&mapped[start..start + row_bytes]);
        }
    }
    // Read back tightly packed rows without COPY_BYTES_PER_ROW_ALIGNMENT padding.
    drop(mapped);
    target.staging.unmap();
    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_cache::ViewportRect;
    use crate::tile_source::{ProceduralTileSource, TilePixelSource};
    use rv_core::ImageTransform;

    fn valid_page(source: &dyn TilePixelSource) -> PageLayer<'_> {
        PageLayer {
            image_id: 1,
            image_width: 100,
            image_height: 80,
            target_rect: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 80.0,
            },
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            transform: ImageTransform::new(),
            source,
        }
    }

    #[test]
    fn validate_page_layer_rejects_non_finite_offsets_and_invalid_target_rects() {
        let src = ProceduralTileSource { seed: 1 };
        assert!(validate_page_layer(&valid_page(&src)).is_ok());

        let mut bad_offset_x = valid_page(&src);
        bad_offset_x.offset_x = f32::NAN;
        assert!(validate_page_layer(&bad_offset_x).is_err());

        let mut bad_offset_y = valid_page(&src);
        bad_offset_y.offset_y = f32::INFINITY;
        assert!(validate_page_layer(&bad_offset_y).is_err());

        let mut bad_rect_pos = valid_page(&src);
        bad_rect_pos.target_rect.x = f32::NEG_INFINITY;
        assert!(validate_page_layer(&bad_rect_pos).is_err());

        let mut negative_rect_w = valid_page(&src);
        negative_rect_w.target_rect.width = -1.0;
        assert!(validate_page_layer(&negative_rect_w).is_err());

        let mut nan_rect_h = valid_page(&src);
        nan_rect_h.target_rect.height = f32::NAN;
        assert!(validate_page_layer(&nan_rect_h).is_err());
    }

    #[test]
    fn texture_format_bytes_per_pixel_supports_sdr_and_hdr_targets() {
        assert_eq!(std::mem::size_of::<TileUniforms>(), 160);
        assert_eq!(
            texture_format_bytes_per_pixel(wgpu::TextureFormat::Bgra8Unorm).ok(),
            Some(4)
        );
        assert_eq!(
            texture_format_bytes_per_pixel(wgpu::TextureFormat::Rgba8Unorm).ok(),
            Some(4)
        );
        assert_eq!(
            texture_format_bytes_per_pixel(wgpu::TextureFormat::Rgb10a2Unorm).ok(),
            Some(4)
        );
        assert_eq!(
            texture_format_bytes_per_pixel(wgpu::TextureFormat::Rgba16Float).ok(),
            Some(8)
        );
        assert!(texture_format_bytes_per_pixel(wgpu::TextureFormat::R8Unorm).is_err());
    }
}
