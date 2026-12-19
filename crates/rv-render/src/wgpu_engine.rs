// SPDX-License-Identifier: GPL-3.0-only

//! Cross-platform `wgpu 31` shared GPU context and per-window offscreen tile render sessions.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use rv_core::{ImageError, ImageTransform, ResampleFilterKind};

use crate::d4::{block_on, d4_disp_to_src, d4_src_to_disp, encode_d4, encode_filter};

use crate::tile_cache::{
    DEFAULT_TILE_BUDGET_BYTES, LruTileCache, TILE_SIZE, TileCacheStats, TileRect, ViewportRect,
    effective_filter, max_mip_level, mip_dimensions, select_mip_level, visible_tiles,
};
use crate::{RenderBudget, offscreen_texture_format, validate_target_dimensions};

/// Metadata describing the selected GPU adapter and backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuAdapterInfo {
    /// Human-readable GPU adapter name.
    pub name: String,
    /// Active graphics backend (`Vulkan`, `Dx12`, `Gl`, `Metal`, etc.).
    pub backend: String,
    /// Adapter device classification (`DiscreteGpu`, `IntegratedGpu`, `Cpu`, etc.).
    pub device_type: String,
    /// Maximum 2D texture dimension supported by the device limits.
    pub max_texture_dimension_2d: u32,
}

/// Compact BGRA8 frame rendered at physical viewport size, ready for GPUI `RenderImage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFrame {
    /// Frame width in physical pixels.
    pub width: u32,
    /// Frame height in physical pixels.
    pub height: u32,
    /// Tightly packed BGRA8 pixels (`width * height * 4` bytes).
    pub bgra8: Vec<u8>,
    /// Actual resampling filter used for this frame (accounts for 4K draft degradation).
    pub filter_used: ResampleFilterKind,
    /// Number of tile draw calls issued for this frame.
    pub tiles_drawn: usize,
    /// Mip level selected for the primary page (or `0` when no pages were drawn).
    pub mip_level: u32,
}

pub use crate::tile_source::{FlatRgbaTileSource, ProceduralTileSource, TilePixelSource};

/// Description of one image layer/page to draw into a target viewport rectangle.
pub struct PageLayer<'a> {
    /// Unique image/frame identifier used for tile cache keying and eviction.
    pub image_id: u64,
    /// Base image width in pixels.
    pub image_width: u32,
    /// Base image height in pixels.
    pub image_height: u32,
    /// Target sub-rectangle inside the viewport (in physical pixels).
    pub target_rect: ViewportRect,
    /// Display pixels per source image pixel (`1.0 = 1:1`).
    pub zoom: f32,
    /// Top-left X offset of the transformed image relative to `target_rect.x` (in physical pixels).
    pub offset_x: f32,
    /// Top-left Y offset of the transformed image relative to `target_rect.y` (in physical pixels).
    pub offset_y: f32,
    /// GPU-side D4 rotation/flip transform.
    pub transform: ImageTransform,
    /// Pixel provider for on-demand tile upload.
    pub source: &'a dyn TilePixelSource,
}

/// Complete scene parameters for rendering one or two pages into a single offscreen frame.
pub struct RenderScene<'a> {
    /// Target viewport width in physical pixels.
    pub viewport_width: u32,
    /// Target viewport height in physical pixels.
    pub viewport_height: u32,
    /// Desired resampling filter (degrades to `Bilinear` during 4K+ interaction).
    pub filter: ResampleFilterKind,
    /// Whether the user is actively panning/zooming.
    pub is_interacting: bool,
    /// Whether to render a checkerboard backing behind transparent image regions.
    pub checkerboard: bool,
    /// Checkerboard square size in physical pixels.
    pub checkerboard_size_px: f32,
    /// Background clear color (`[r, g, b, a]` in `0.0..=1.0`).
    pub clear_color: [f32; 4],
    /// Pages to draw (`0`, `1`, or `2` pages for empty/single/dual-page modes).
    pub pages: &'a [PageLayer<'a>],
}

/// Convenience single-page parameters matching the prototype render signature.
#[derive(Debug, Clone, Copy)]
pub struct DrawSceneParams {
    /// Unique image/frame identifier.
    pub image_id: u64,
    /// Base image width in pixels.
    pub image_width: u32,
    /// Base image height in pixels.
    pub image_height: u32,
    /// Viewport width in physical pixels.
    pub viewport_width: u32,
    /// Viewport height in physical pixels.
    pub viewport_height: u32,
    /// Display pixels per source pixel.
    pub zoom: f32,
    /// Image X offset in physical pixels.
    pub offset_x: f32,
    /// Image Y offset in physical pixels.
    pub offset_y: f32,
    /// GPU-side D4 transform.
    pub transform: ImageTransform,
    /// Target resampling filter.
    pub filter: ResampleFilterKind,
    /// Whether the user is actively interacting.
    pub is_interacting: bool,
    /// Whether to enable the transparent checkerboard backing.
    pub checkerboard: bool,
}

pub use crate::presenter::{OffscreenViewportPresenter, ViewportPresenter};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TileUniforms {
    ndc_rect: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
}

struct GpuTile {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

struct OffscreenTarget {
    width: u32,
    height: u32,
    bytes_per_row: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
}

struct TileDrawCall {
    bind_group: wgpu::BindGroup,
    scissor: [u32; 4],
}

/// Thread-safe shared `wgpu 31` GPU context constructed once (typically on a background thread)
/// and shared via `Arc<WgpuGpuContext>` across all open viewer windows.
pub struct WgpuGpuContext {
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: GpuAdapterInfo,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl WgpuGpuContext {
    /// Initialize a cross-platform `wgpu 31` device, queue, bind group layout, and render pipeline.
    pub fn new() -> Result<Self, ImageError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .map_err(|e| ImageError::Decode(format!("no suitable GPU adapter: {e}")))?;

        let raw_info = adapter.get_info();
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("rv-render-device"),
            ..Default::default()
        }))
        .map_err(|e| ImageError::Decode(format!("failed to create GPU device: {e}")))?;

        let adapter_info = GpuAdapterInfo {
            name: raw_info.name,
            backend: format!("{:?}", raw_info.backend),
            device_type: format!("{:?}", raw_info.device_type),
            max_texture_dimension_2d: device.limits().max_texture_dimension_2d,
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rv-tile-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let bind_group_layout = Self::create_bind_group_layout(&device);
        let pipeline = Self::create_pipeline(&device, &shader, &bind_group_layout);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rv-tile-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Ok(Self {
            _instance: instance,
            device,
            queue,
            adapter_info,
            pipeline,
            bind_group_layout,
            sampler,
        })
    }

    /// Return metadata about the active GPU adapter and backend.
    #[must_use]
    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.adapter_info
    }

    /// Borrow the underlying `wgpu::Device`.
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Borrow the underlying `wgpu::Queue`.
    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rv-tile-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
    }

    fn create_pipeline(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        bind_group_layout: &wgpu::BindGroupLayout,
    ) -> wgpu::RenderPipeline {
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rv-tile-pipeline-layout"),
            bind_group_layouts: &[Some(bind_group_layout)],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rv-tile-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: offscreen_texture_format(),
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// Per-window lightweight rendering session sharing an `Arc<WgpuGpuContext>`.
pub struct ViewportRenderSession {
    gpu: Arc<WgpuGpuContext>,
    tile_size_px: u32,
    tile_cache: LruTileCache<GpuTile>,
    target: Option<OffscreenTarget>,
    scratch_tile_rgba: Vec<u8>,
}

impl ViewportRenderSession {
    /// Create a new per-window session using `budget` for tile sizing and GPU LRU capacity.
    #[must_use]
    pub fn new(gpu: Arc<WgpuGpuContext>, budget: RenderBudget) -> Self {
        let max_dim = gpu.adapter_info.max_texture_dimension_2d.max(1);
        let tile_size_px = if budget.tile_size_px == 0 {
            TILE_SIZE
        } else {
            budget.tile_size_px
        }
        .min(max_dim);
        let cache_bytes = if budget.gpu_cache_bytes == 0 {
            DEFAULT_TILE_BUDGET_BYTES
        } else {
            budget.gpu_cache_bytes
        };
        Self {
            gpu,
            tile_size_px,
            tile_cache: LruTileCache::new(cache_bytes),
            target: None,
            scratch_tile_rgba: Vec::new(),
        }
    }

    /// Create a session with the default 256 MiB / 512px [`RenderBudget`].
    #[must_use]
    pub fn with_default_budget(gpu: Arc<WgpuGpuContext>) -> Self {
        Self::new(gpu, RenderBudget::default())
    }

    /// Borrow the shared GPU context.
    #[must_use]
    pub fn gpu(&self) -> &Arc<WgpuGpuContext> {
        &self.gpu
    }

    /// Inspect tile cache hit/miss/eviction/memory statistics.
    #[must_use]
    pub fn cache_stats(&self) -> TileCacheStats {
        self.tile_cache.stats()
    }

    /// Evict all GPU tile textures for a closed or replaced image/animation frame.
    pub fn evict_image(&mut self, image_id: u64) -> usize {
        self.tile_cache.evict_image(image_id)
    }

    /// Adjust the GPU tile cache capacity at runtime.
    pub fn set_cache_budget_bytes(&mut self, budget_bytes: usize) {
        let _ = self.tile_cache.set_budget_bytes(budget_bytes);
    }

    /// Render a single-page scene convenience wrapper.
    pub fn render_viewport(
        &mut self,
        params: DrawSceneParams,
        source: &dyn TilePixelSource,
    ) -> Result<RenderedFrame, ImageError> {
        let page = PageLayer {
            image_id: params.image_id,
            image_width: params.image_width,
            image_height: params.image_height,
            target_rect: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: params.viewport_width as f32,
                height: params.viewport_height as f32,
            },
            zoom: params.zoom,
            offset_x: params.offset_x,
            offset_y: params.offset_y,
            transform: params.transform,
            source,
        };
        self.render_frame(&RenderScene {
            viewport_width: params.viewport_width,
            viewport_height: params.viewport_height,
            filter: params.filter,
            is_interacting: params.is_interacting,
            checkerboard: params.checkerboard,
            checkerboard_size_px: 8.0,
            clear_color: [0.125, 0.125, 0.125, 1.0],
            pages: &[page],
        })
    }

    /// Render one or more pages into a viewport-sized `Bgra8Unorm` frame buffer.
    pub fn render_frame(&mut self, scene: &RenderScene<'_>) -> Result<RenderedFrame, ImageError> {
        validate_target_dimensions(scene.viewport_width, scene.viewport_height)?;
        self.ensure_target(scene.viewport_width, scene.viewport_height)?;

        let filter_used = effective_filter(
            scene.filter,
            scene.viewport_width,
            scene.viewport_height,
            scene.is_interacting,
        );

        let mut draw_calls = Vec::new();
        let mut primary_mip_level = 0;
        for (idx, page) in scene.pages.iter().enumerate() {
            let page_mip = self.prepare_page_draws(scene, page, filter_used, &mut draw_calls)?;
            if idx == 0 {
                primary_mip_level = page_mip;
            }
        }

        let target = self
            .target
            .as_ref()
            .ok_or_else(|| ImageError::Decode("offscreen target not initialized".to_owned()))?;

        let tiles_drawn = draw_calls.len();
        let bgra8 = self.submit_and_readback(target, scene.clear_color, &draw_calls)?;

        Ok(RenderedFrame {
            width: target.width,
            height: target.height,
            bgra8,
            filter_used,
            tiles_drawn,
            mip_level: primary_mip_level,
        })
    }

    fn prepare_page_draws(
        &mut self,
        scene: &RenderScene<'_>,
        page: &PageLayer<'_>,
        filter_used: ResampleFilterKind,
        draw_calls: &mut Vec<TileDrawCall>,
    ) -> Result<u32, ImageError> {
        validate_page_layer(page)?;

        let max_lvl = max_mip_level(page.image_width, page.image_height, self.tile_size_px);
        let mip_level = select_mip_level(page.zoom, max_lvl);

        let Some(vis) = compute_page_visibility(
            scene.viewport_width,
            scene.viewport_height,
            page,
            mip_level,
            filter_used,
        ) else {
            return Ok(mip_level);
        };

        let tiles = visible_tiles(
            page.image_id,
            page.image_width,
            page.image_height,
            mip_level,
            self.tile_size_px,
            vis.src_rect,
        );

        for rect in &tiles {
            if let Some(gpu_tile) = self.tile_cache.get(rect.key) {
                draw_calls.push(build_tile_draw_call(
                    &self.gpu, scene, page, &vis, *rect, gpu_tile,
                ));
            } else if let Some(gpu_tile) = self.create_gpu_tile(*rect, page.source)? {
                draw_calls.push(build_tile_draw_call(
                    &self.gpu, scene, page, &vis, *rect, &gpu_tile,
                ));
                let _evicted = self.tile_cache.insert(rect.key, gpu_tile, rect.byte_len());
            }
        }

        Ok(mip_level)
    }

    fn submit_and_readback(
        &self,
        target: &OffscreenTarget,
        clear_color: [f32; 4],
        draw_calls: &[TileDrawCall],
    ) -> Result<Vec<u8>, ImageError> {
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rv-frame-encoder"),
            });

        record_render_pass(
            &self.gpu.pipeline,
            target,
            clear_color,
            draw_calls,
            &mut encoder,
        );
        record_target_copy(target, &mut encoder);

        let sub_idx = self.gpu.queue.submit(std::iter::once(encoder.finish()));
        readback_staging_buffer(&self.gpu.device, target, sub_idx)
    }

    fn ensure_target(&mut self, width: u32, height: u32) -> Result<(), ImageError> {
        if let Some(existing) = &self.target
            && existing.width == width
            && existing.height == height
        {
            return Ok(());
        }

        let max_dim = self.gpu.adapter_info.max_texture_dimension_2d;
        if width > max_dim || height > max_dim {
            return Err(ImageError::TooLarge(format!(
                "render target {width}x{height} exceeds device max_texture_dimension_2d ({max_dim})"
            )));
        }

        let unaligned = width
            .checked_mul(4)
            .ok_or_else(|| ImageError::TooLarge("render target row stride overflow".to_owned()))?;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let bytes_per_row = unaligned
            .checked_add(align - 1)
            .map(|v| (v / align) * align)
            .ok_or_else(|| {
                ImageError::TooLarge("render target aligned stride overflow".to_owned())
            })?;
        let buffer_size = u64::from(bytes_per_row)
            .checked_mul(u64::from(height))
            .ok_or_else(|| {
                ImageError::TooLarge("render target staging size overflow".to_owned())
            })?;

        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rv-offscreen-bgra"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: offscreen_texture_format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let staging = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rv-offscreen-staging"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        self.target = Some(OffscreenTarget {
            width,
            height,
            bytes_per_row,
            texture,
            view,
            staging,
        });
        Ok(())
    }

    fn create_gpu_tile(
        &mut self,
        rect: TileRect,
        source: &dyn TilePixelSource,
    ) -> Result<Option<GpuTile>, ImageError> {
        if rect.width == 0 || rect.height == 0 {
            return Ok(None);
        }
        let max_dim = self.gpu.adapter_info.max_texture_dimension_2d;
        if rect.width > max_dim || rect.height > max_dim {
            return Err(ImageError::TooLarge(format!(
                "tile {}x{} exceeds device max_texture_dimension_2d ({max_dim})",
                rect.width, rect.height
            )));
        }

        self.scratch_tile_rgba.clear();
        source.read_tile_rgba8(rect, &mut self.scratch_tile_rgba);
        let expected = rect.byte_len();
        if self.scratch_tile_rgba.len() != expected {
            self.scratch_tile_rgba.resize(expected, 0);
        }

        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rv-tile-tex"),
            size: wgpu::Extent3d {
                width: rect.width,
                height: rect.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.scratch_tile_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(rect.width * 4),
                rows_per_image: Some(rect.height),
            },
            wgpu::Extent3d {
                width: rect.width,
                height: rect.height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Some(GpuTile {
            _texture: texture,
            view,
            width: rect.width,
            height: rect.height,
        }))
    }
}

struct PageVisibility {
    img_x0: f32,
    img_y0: f32,
    img_w_px: f32,
    img_h_px: f32,
    lvl_dims: (u32, u32),
    filter_used: ResampleFilterKind,
    scissor: [u32; 4],
    src_rect: (f32, f32, f32, f32),
}

fn validate_page_layer(page: &PageLayer<'_>) -> Result<(), ImageError> {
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

fn compute_page_visibility(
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

fn build_tile_draw_call(
    gpu: &WgpuGpuContext,
    scene: &RenderScene<'_>,
    page: &PageLayer<'_>,
    vis: &PageVisibility,
    rect: TileRect,
    gpu_tile: &GpuTile,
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
            if scene.checkerboard { 1.0 } else { 0.0 },
            if scene.checkerboard_size_px.is_finite() {
                scene.checkerboard_size_px.max(2.0)
            } else {
                8.0
            },
            0.0,
            0.0,
        ],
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
        ],
    });
    TileDrawCall {
        bind_group,
        scissor: vis.scissor,
    }
}

fn record_render_pass(
    pipeline: &wgpu::RenderPipeline,
    target: &OffscreenTarget,
    clear_color: [f32; 4],
    draw_calls: &[TileDrawCall],
    encoder: &mut wgpu::CommandEncoder,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("rv-tile-pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &target.view,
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

fn record_target_copy(target: &OffscreenTarget, encoder: &mut wgpu::CommandEncoder) {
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

fn readback_staging_buffer(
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
    let row_bytes = (target.width as usize).saturating_mul(4);
    let stride = target.bytes_per_row as usize;
    let total_bytes = row_bytes.saturating_mul(target.height as usize);
    let mut bgra8 = Vec::with_capacity(total_bytes);
    if stride == row_bytes {
        bgra8.extend_from_slice(&mapped[..total_bytes]);
    } else {
        for row in 0..target.height as usize {
            let start = row * stride;
            bgra8.extend_from_slice(&mapped[start..start + row_bytes]);
        }
    }
    // Read back tightly packed BGRA8 rows without padding.
    drop(mapped);
    target.staging.unmap();
    Ok(bgra8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_source::ProceduralTileSource;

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
}
