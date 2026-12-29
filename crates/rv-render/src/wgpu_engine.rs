// SPDX-License-Identifier: GPL-3.0-only

//! Cross-platform `wgpu 31` shared GPU context and per-window offscreen tile render sessions.

use std::sync::Arc;

use rv_core::{ImageError, ImageTransform, ResampleFilterKind};

use crate::d4::block_on;
use crate::effects::RenderEffects;
use crate::lut::{ColorLut3D, GpuLut3D};
use crate::tile_cache::{
    DEFAULT_TILE_BUDGET_BYTES, LruTileCache, TILE_SIZE, TileCacheStats, TileRect, ViewportRect,
    effective_filter, max_mip_level, select_mip_level, visible_tiles,
};
use crate::tile_source::TilePixelFormat;
use crate::wgpu_pass::{
    GpuTile, OffscreenTarget, TileDrawCall, build_tile_draw_call, compute_page_visibility,
    encode_clear_color_for_output, readback_staging_buffer, record_render_pass,
    record_render_pass_to_view, record_target_copy, texture_format_bytes_per_pixel,
    validate_page_layer,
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

/// Tightly packed frame rendered to a caller-selected `wgpu::TextureFormat`
/// (`Bgra8Unorm`, `Rgba8Unorm`, `Rgb10a2Unorm`, or `Rgba16Float`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRenderedFrame {
    /// Frame width in physical pixels.
    pub width: u32,
    /// Frame height in physical pixels.
    pub height: u32,
    /// Render target texture format used for this frame.
    pub format: wgpu::TextureFormat,
    /// Exact bytes per pixel of `format` (`4` for BGRA8/RGBA8/RGB10A2, `8` for RGBA16F).
    pub bytes_per_pixel: u32,
    /// Tightly packed pixel bytes (`width * height * bytes_per_pixel`).
    pub bytes: Vec<u8>,
    /// Actual resampling filter used for this frame (accounts for 4K draft degradation).
    pub filter_used: ResampleFilterKind,
    /// Number of tile draw calls issued for this frame.
    pub tiles_drawn: usize,
    /// Mip level selected for the primary page (or `0` when no pages were drawn).
    pub mip_level: u32,
}

pub use crate::tile_source::{
    FlatRgba16FTileSource, FlatRgbaTileSource, ProceduralTileSource, TilePixelSource,
};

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

/// Thread-safe shared `wgpu 31` GPU context constructed once (typically on a background thread)
/// and shared via `Arc<WgpuGpuContext>` across all open viewer windows.
pub struct WgpuGpuContext {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    adapter_info: GpuAdapterInfo,
    shader: wgpu::ShaderModule,
    pipeline: wgpu::RenderPipeline,
    pub(crate) bind_group_layout: wgpu::BindGroupLayout,
    pub(crate) sampler: wgpu::Sampler,
    max_texture_dimension_3d: u32,
    default_lut_3d: GpuLut3D,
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

        let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rv-tile-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        if let Some(error) = block_on(error_scope.pop()) {
            let info = block_on(shader.get_compilation_info());
            return Err(ImageError::Decode(format!(
                "rv shader validation failed: {error}; info: {info:?}"
            )));
        }

        let bind_group_layout = Self::create_bind_group_layout(&device);
        let pipeline = Self::create_pipeline(
            &device,
            &shader,
            &bind_group_layout,
            offscreen_texture_format(),
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rv-tile-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let default_lut_3d = GpuLut3D::upload_identity_default(&device, &queue);
        let max_texture_dimension_3d = device.limits().max_texture_dimension_3d;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            adapter_info,
            shader,
            pipeline,
            bind_group_layout,
            sampler,
            max_texture_dimension_3d,
            default_lut_3d,
        })
    }

    /// Return metadata about the active GPU adapter and backend.
    #[must_use]
    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.adapter_info
    }

    /// Borrow the underlying `wgpu::Instance` (used to bind native swapchain surfaces).
    #[must_use]
    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }

    /// Borrow the underlying `wgpu::Adapter` (used for surface capability/HDR queries).
    #[must_use]
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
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

    /// Build a tile render pipeline targeting `format` (`Bgra8Unorm`, `Rgba8Unorm`,
    /// `Rgb10a2Unorm`, or `Rgba16Float`). Reusable by both offscreen readback and native HDR
    /// swapchain presenters.
    pub fn create_pipeline_for_format(
        &self,
        format: wgpu::TextureFormat,
    ) -> Result<wgpu::RenderPipeline, ImageError> {
        let _ = texture_format_bytes_per_pixel(format)?;
        Ok(Self::create_pipeline(
            &self.device,
            &self.shader,
            &self.bind_group_layout,
            format,
        ))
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
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D3,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
            ],
        })
    }

    fn create_pipeline(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        bind_group_layout: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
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
                    format: target_format,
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
    monitor_lut_3d: Option<GpuLut3D>,
    alt_pipelines: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    scratch_tile_rgba: Vec<u8>,
    scratch_tile_rgba16f: Vec<u16>,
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
            monitor_lut_3d: None,
            alt_pipelines: Vec::new(),
            scratch_tile_rgba: Vec::new(),
            scratch_tile_rgba16f: Vec::new(),
        }
    }

    /// Install, replace, or clear the session's GPU 3D monitor LUT texture.
    ///
    /// Matching `(id, size)` skips GPU re-upload. Passing `None` releases the custom 3D texture
    /// and binds the shared identity fallback until a new LUT is uploaded.
    pub fn set_monitor_lut_3d(&mut self, lut: Option<ColorLut3D>) -> Result<(), ImageError> {
        let Some(lut) = lut else {
            self.monitor_lut_3d = None;
            return Ok(());
        };
        if let Some(existing) = &self.monitor_lut_3d
            && existing.id == lut.id
            && existing.size == lut.size
        {
            return Ok(());
        }
        let uploaded = GpuLut3D::upload(
            &self.gpu.device,
            &self.gpu.queue,
            self.gpu.max_texture_dimension_3d,
            &lut,
        )?;
        self.monitor_lut_3d = Some(uploaded);
        Ok(())
    }

    /// Return the cache identifier of the currently uploaded monitor 3D LUT, if any.
    #[must_use]
    pub fn monitor_lut_3d_id(&self) -> Option<u64> {
        self.monitor_lut_3d.as_ref().map(|lut| lut.id)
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

    /// Release the viewport-sized offscreen render texture and its `MAP_READ` staging buffer.
    /// The next [`Self::render_frame`] call recreates both on demand via `ensure_target`.
    pub fn release_offscreen_target(&mut self) {
        self.target = None;
    }

    /// Adjust the GPU tile cache capacity at runtime.
    pub fn set_cache_budget_bytes(&mut self, budget_bytes: usize) {
        let _ = self.tile_cache.set_budget_bytes(budget_bytes);
    }

    /// Render one or more pages into a viewport-sized `Bgra8Unorm` frame buffer.
    pub fn render_frame(&mut self, scene: &RenderScene<'_>) -> Result<RenderedFrame, ImageError> {
        self.render_frame_with_effects(scene, &RenderEffects::default())
    }

    /// Render one or more pages with explicit linear-light filters, adjustments, tone mapping
    /// and output color-space seam. [`Self::render_frame`] is equivalent to passing
    /// `RenderEffects::default()` (identity SDR fast path).
    pub fn render_frame_with_effects(
        &mut self,
        scene: &RenderScene<'_>,
        effects: &RenderEffects,
    ) -> Result<RenderedFrame, ImageError> {
        let raw = self.render_frame_to_format(scene, effects, offscreen_texture_format())?;
        Ok(RenderedFrame {
            width: raw.width,
            height: raw.height,
            bgra8: raw.bytes,
            filter_used: raw.filter_used,
            tiles_drawn: raw.tiles_drawn,
            mip_level: raw.mip_level,
        })
    }

    /// Render one or more pages into an offscreen target of `target_format`
    /// (`Bgra8Unorm`, `Rgba8Unorm`, `Rgb10a2Unorm`, or `Rgba16Float`) and read back raw pixels.
    pub fn render_frame_to_format(
        &mut self,
        scene: &RenderScene<'_>,
        effects: &RenderEffects,
        target_format: wgpu::TextureFormat,
    ) -> Result<RawRenderedFrame, ImageError> {
        validate_target_dimensions(scene.viewport_width, scene.viewport_height)?;
        self.ensure_target(scene.viewport_width, scene.viewport_height, target_format)?;
        if target_format != offscreen_texture_format()
            && !self
                .alt_pipelines
                .iter()
                .any(|(fmt, _)| *fmt == target_format)
        {
            let built = self.gpu.create_pipeline_for_format(target_format)?;
            self.alt_pipelines.push((target_format, built));
        }

        let filter_used = effective_filter(
            scene.filter,
            scene.viewport_width,
            scene.viewport_height,
            scene.is_interacting,
        );

        let mut draw_calls = Vec::new();
        let mut primary_mip_level = 0;
        for (idx, page) in scene.pages.iter().enumerate() {
            let page_mip =
                self.prepare_page_draws(scene, effects, page, filter_used, &mut draw_calls)?;
            if idx == 0 {
                primary_mip_level = page_mip;
            }
        }

        let target = self
            .target
            .as_ref()
            .ok_or_else(|| ImageError::Decode("offscreen target not initialized".to_owned()))?;
        let pipeline = if target_format == offscreen_texture_format() {
            &self.gpu.pipeline
        } else {
            self.alt_pipelines
                .iter()
                .find(|(fmt, _)| *fmt == target_format)
                .map(|(_, p)| p)
                .ok_or_else(|| ImageError::Decode("render pipeline not initialized".to_owned()))?
        };

        let tiles_drawn = draw_calls.len();
        let clear_color = encode_clear_color_for_output(scene.clear_color, effects);
        let bytes = self.submit_and_readback(pipeline, target, clear_color, &draw_calls)?;

        Ok(RawRenderedFrame {
            width: target.width,
            height: target.height,
            format: target.format,
            bytes_per_pixel: target.bytes_per_pixel,
            bytes,
            filter_used,
            tiles_drawn,
            mip_level: primary_mip_level,
        })
    }

    /// Render one or more pages directly into an external `wgpu::TextureView` (e.g. a native
    /// HDR10/PQ or scRGB swapchain surface) without CPU readback, reusing this session's tile
    /// cache, monitor 3D LUT, and WGSL pipelines.
    pub fn render_scene_to_view(
        &mut self,
        scene: &RenderScene<'_>,
        effects: &RenderEffects,
        view: &wgpu::TextureView,
        target_format: wgpu::TextureFormat,
    ) -> Result<usize, ImageError> {
        validate_target_dimensions(scene.viewport_width, scene.viewport_height)?;
        if target_format != offscreen_texture_format()
            && !self
                .alt_pipelines
                .iter()
                .any(|(fmt, _)| *fmt == target_format)
        {
            let built = self.gpu.create_pipeline_for_format(target_format)?;
            self.alt_pipelines.push((target_format, built));
        }

        let filter_used = effective_filter(
            scene.filter,
            scene.viewport_width,
            scene.viewport_height,
            scene.is_interacting,
        );
        let mut draw_calls = Vec::new();
        for page in scene.pages {
            let _ = self.prepare_page_draws(scene, effects, page, filter_used, &mut draw_calls)?;
        }
        let pipeline = if target_format == offscreen_texture_format() {
            &self.gpu.pipeline
        } else {
            self.alt_pipelines
                .iter()
                .find(|(fmt, _)| *fmt == target_format)
                .map(|(_, p)| p)
                .ok_or_else(|| ImageError::Decode("render pipeline not initialized".to_owned()))?
        };
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rv-direct-view-encoder"),
            });
        let clear_color = encode_clear_color_for_output(scene.clear_color, effects);
        record_render_pass_to_view(pipeline, view, clear_color, &draw_calls, &mut encoder);
        let _ = self.gpu.queue.submit(std::iter::once(encoder.finish()));
        Ok(draw_calls.len())
    }

    fn prepare_page_draws(
        &mut self,
        scene: &RenderScene<'_>,
        effects: &RenderEffects,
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
                let (lut_view, lut_size, has_monitor_lut) =
                    active_lut_binding(self.monitor_lut_3d.as_ref(), &self.gpu.default_lut_3d);
                draw_calls.push(build_tile_draw_call(
                    &self.gpu,
                    scene,
                    effects,
                    page,
                    &vis,
                    *rect,
                    gpu_tile,
                    lut_view,
                    lut_size,
                    has_monitor_lut,
                ));
            } else if let Some(gpu_tile) = self.create_gpu_tile(*rect, page.source)? {
                let (lut_view, lut_size, has_monitor_lut) =
                    active_lut_binding(self.monitor_lut_3d.as_ref(), &self.gpu.default_lut_3d);
                let tile_format = gpu_tile.format;
                draw_calls.push(build_tile_draw_call(
                    &self.gpu,
                    scene,
                    effects,
                    page,
                    &vis,
                    *rect,
                    &gpu_tile,
                    lut_view,
                    lut_size,
                    has_monitor_lut,
                ));
                let _evicted = self.tile_cache.insert(
                    rect.key,
                    gpu_tile,
                    rect.byte_len_for_format(tile_format),
                );
            }
        }

        Ok(mip_level)
    }

    fn submit_and_readback(
        &self,
        pipeline: &wgpu::RenderPipeline,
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

        record_render_pass(pipeline, target, clear_color, draw_calls, &mut encoder);
        record_target_copy(target, &mut encoder);

        let sub_idx = self.gpu.queue.submit(std::iter::once(encoder.finish()));
        readback_staging_buffer(&self.gpu.device, target, sub_idx)
    }

    fn ensure_target(
        &mut self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Result<(), ImageError> {
        let bytes_per_pixel = texture_format_bytes_per_pixel(format)?;
        if let Some(existing) = &self.target
            && existing.width == width
            && existing.height == height
            && existing.format == format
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
            .checked_mul(bytes_per_pixel)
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
            label: Some("rv-offscreen-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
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
            format,
            bytes_per_pixel,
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

        let format = source.pixel_format();
        let texture_format = match format {
            TilePixelFormat::Rgba8Unorm => wgpu::TextureFormat::Rgba8Unorm,
            TilePixelFormat::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
        };
        let bytes_per_row = rect
            .width
            .saturating_mul(u32::try_from(format.bytes_per_pixel()).unwrap_or(8));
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
            format: texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        match format {
            TilePixelFormat::Rgba8Unorm => {
                self.scratch_tile_rgba.clear();
                source.read_tile_rgba8(rect, &mut self.scratch_tile_rgba);
                let expected = rect.byte_len();
                if self.scratch_tile_rgba.len() != expected {
                    self.scratch_tile_rgba.resize(expected, 0);
                }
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
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: Some(rect.height),
                    },
                    wgpu::Extent3d {
                        width: rect.width,
                        height: rect.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
            TilePixelFormat::Rgba16Float => {
                self.scratch_tile_rgba16f.clear();
                source.read_tile_rgba16f(rect, &mut self.scratch_tile_rgba16f);
                let expected_words = (rect.width as usize)
                    .saturating_mul(rect.height as usize)
                    .saturating_mul(4);
                if self.scratch_tile_rgba16f.len() != expected_words {
                    self.scratch_tile_rgba16f.resize(expected_words, 0);
                }
                let bytes: &[u8] = bytemuck::cast_slice(&self.scratch_tile_rgba16f);
                self.gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: Some(rect.height),
                    },
                    wgpu::Extent3d {
                        width: rect.width,
                        height: rect.height,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Some(GpuTile {
            _texture: texture,
            view,
            width: rect.width,
            height: rect.height,
            format,
        }))
    }
}

fn active_lut_binding<'a>(
    monitor_lut: Option<&'a GpuLut3D>,
    default_lut: &'a GpuLut3D,
) -> (&'a wgpu::TextureView, u32, bool) {
    match monitor_lut {
        Some(lut) => (&lut.view, lut.size, true),
        None => (&default_lut.view, default_lut.size, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires local GPU"]
    fn release_offscreen_target_rebuilds_identical_frame_on_demand() {
        let gpu = Arc::new(WgpuGpuContext::new().expect("initialize local wgpu context"));
        let mut session = ViewportRenderSession::with_default_budget(gpu);
        let mut rgba8 = Vec::with_capacity(64 * 48 * 4);
        for y in 0..48u32 {
            for x in 0..64u32 {
                rgba8.extend_from_slice(&[(x * 4) as u8, (y * 5) as u8, ((x ^ y) * 3) as u8, 255]);
            }
        }
        let source = FlatRgbaTileSource {
            width: 64,
            height: 48,
            rgba8,
        };
        let scene = RenderScene {
            viewport_width: 64,
            viewport_height: 48,
            filter: ResampleFilterKind::Bilinear,
            is_interacting: false,
            checkerboard: false,
            checkerboard_size_px: 8.0,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            pages: &[PageLayer {
                image_id: 7,
                image_width: 64,
                image_height: 48,
                target_rect: ViewportRect {
                    x: 0.0,
                    y: 0.0,
                    width: 64.0,
                    height: 48.0,
                },
                zoom: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
                transform: ImageTransform::new(),
                source: &source,
            }],
        };
        let first = session.render_frame(&scene).expect("render initial frame");
        assert!(
            session.target.is_some(),
            "render_frame allocates offscreen texture and staging buffer"
        );
        let (target_w, target_h, target_bpr) = {
            let target = session.target.as_ref().expect("target present");
            (target.width, target.height, target.bytes_per_row)
        };
        assert_eq!((target_w, target_h), (64, 48));
        assert!(target_bpr >= 64 * 4);
        assert_eq!(first.tiles_drawn, 1);

        session.release_offscreen_target();
        assert!(
            session.target.is_none(),
            "offscreen texture and MAP_READ staging buffer are released"
        );
        let rebuilt = session
            .render_frame(&scene)
            .expect("rebuild offscreen target on demand");
        assert!(session.target.is_some(), "next render recreates the target");
        assert_eq!(
            rebuilt, first,
            "rebuilt target must produce identical pixels and stats"
        );
    }
}
