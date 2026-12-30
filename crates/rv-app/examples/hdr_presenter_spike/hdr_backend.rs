// SPDX-License-Identifier: GPL-3.0-only
//! Windows DX12 `wgpu 31` HDR swapchain backend for the `hdr_presenter_spike` example.

use std::future::Future;
use std::num::NonZeroIsize;
use std::pin::pin;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::task::{Context, Poll, Wake, Waker};
use std::thread;

use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, IsIconic, IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow,
};

use super::win32_probe::{
    DisplayHdrProbe, SubclassShared, create_overlay_hwnd, install_subclass,
    query_display_config_hdr, register_overlay_class, remove_subclass, sync_overlay_geometry,
};

/// Presentation route being evaluated by the spike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenterRoute {
    /// Unowned `WS_POPUP` underlay behind GPUI's `Transparent` main window.
    Underlay,
    /// `WS_CHILD` window inside the main window; hidden when GPUI overlays are visible.
    Child,
}

impl PresenterRoute {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Underlay => 0,
            Self::Child => 1,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        if v == 1 { Self::Child } else { Self::Underlay }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Underlay => "Route A: Underlay WS_POPUP (Transparent main)",
            Self::Child => "Route B: Child HWND (Auto-hide on overlay)",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Underlay => Self::Child,
            Self::Child => Self::Underlay,
        }
    }
}

/// Output swapchain format and color space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HdrOutputMode {
    /// `Rgba16Float` + `SurfaceColorSpace::ExtendedSrgbLinear` (`1.0 = 80 nits`).
    ScRgbLinear,
    /// `Rgb10a2Unorm` + `SurfaceColorSpace::Bt2100Pq` (BT.2020 + ST.2084 `/ 10000 nits`).
    Hdr10Pq,
}

impl HdrOutputMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::ScRgbLinear => "scRGB (Rgba16Float, G10_P709)",
            Self::Hdr10Pq => "HDR10/PQ (Rgb10a2Unorm, G2084_P2020)",
        }
    }

    pub fn code(self) -> f32 {
        match self {
            Self::ScRgbLinear => 0.0,
            Self::Hdr10Pq => 1.0,
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::ScRgbLinear => Self::Hdr10Pq,
            Self::Hdr10Pq => Self::ScRgbLinear,
        }
    }
}

/// View transform parameters forwarded from GPUI pointer events to prove input penetration.
#[derive(Debug, Clone, Copy)]
pub struct PatternViewParams {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl Default for PatternViewParams {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }
}

/// Owns the Win32 overlay/underlay HWND, subclass hook, and `wgpu 31` DX12 HDR swapchain.
pub struct SpikeHdrBackend {
    main_hwnd: HWND,
    overlay_hwnd: HWND,
    route: PresenterRoute,
    output_mode: HdrOutputMode,
    subclass_shared: Arc<SubclassShared>,
    subclass_installed: bool,
    instance: wgpu::Instance,
    // Drop order invariant: `surface` MUST drop before `DestroyWindow(overlay_hwnd)`.
    surface: Option<wgpu::Surface<'static>>,
    adapter: Option<wgpu::Adapter>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    bgl: Option<wgpu::BindGroupLayout>,
    uniform_buf: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
    pipeline_scrgb: Option<wgpu::RenderPipeline>,
    pipeline_pq: Option<wgpu::RenderPipeline>,
    configured_state: Option<(u32, u32, HdrOutputMode)>,
    overlay_visible: bool,
    last_size: (u32, u32),
    last_probe: DisplayHdrProbe,
}

impl SpikeHdrBackend {
    /// Initialize the Win32 subclass hook, overlay/underlay HWND, and DX12 `wgpu` surface.
    pub fn new(
        main_hwnd: isize,
        route: PresenterRoute,
        output_mode: HdrOutputMode,
    ) -> Result<Self, String> {
        let main_hwnd = main_hwnd as HWND;
        if main_hwnd.is_null() {
            return Err("main HWND is null".to_owned());
        }
        register_overlay_class();
        let subclass_shared = Arc::new(SubclassShared::new(route));
        let subclass_installed = install_subclass(main_hwnd, &subclass_shared);
        let overlay_hwnd = create_overlay_hwnd(main_hwnd, route)?;
        subclass_shared
            .overlay_hwnd
            .store(overlay_hwnd as isize, Ordering::Release);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let mut backend = Self {
            main_hwnd,
            overlay_hwnd,
            route,
            output_mode,
            subclass_shared,
            subclass_installed,
            instance,
            surface: None,
            adapter: None,
            device: None,
            queue: None,
            bgl: None,
            uniform_buf: None,
            bind_group: None,
            pipeline_scrgb: None,
            pipeline_pq: None,
            configured_state: None,
            overlay_visible: false,
            last_size: (0, 0),
            last_probe: DisplayHdrProbe::default(),
        };
        backend.init_wgpu_for_current_hwnd()?;
        let _ = backend.refresh_probe();
        Ok(backend)
    }

    pub fn last_probe(&self) -> &DisplayHdrProbe {
        &self.last_probe
    }

    pub fn subclass_seq(&self) -> u64 {
        self.subclass_shared.event_seq()
    }

    pub fn last_subclass_event(&self) -> &'static str {
        self.subclass_shared.last_event_label()
    }

    pub fn set_output_mode(&mut self, mode: HdrOutputMode) {
        if self.output_mode != mode {
            self.output_mode = mode;
            self.configured_state = None;
        }
    }

    /// Recreate the overlay/underlay HWND for the requested presentation route.
    pub fn set_route(&mut self, next: PresenterRoute) -> Result<(), String> {
        if self.route == next {
            return Ok(());
        }
        self.set_visible(false);
        self.drop_surface_and_hwnd();
        let new_hwnd = create_overlay_hwnd(self.main_hwnd, next)?;
        self.route = next;
        self.overlay_hwnd = new_hwnd;
        self.subclass_shared
            .route
            .store(next.as_u8(), Ordering::Release);
        self.subclass_shared
            .overlay_hwnd
            .store(new_hwnd as isize, Ordering::Release);
        self.configured_state = None;
        self.last_size = (0, 0);
        self.init_wgpu_for_current_hwnd()?;
        let _ = self.refresh_probe();
        Ok(())
    }

    /// Re-query `DisplayConfig` and `wgpu::Surface::display_hdr_info` for the current monitor.
    pub fn refresh_probe(&mut self) -> &DisplayHdrProbe {
        let mut probe = query_display_config_hdr(self.main_hwnd);
        if let (Some(surface), Some(adapter)) = (self.surface.as_ref(), self.adapter.as_ref()) {
            let info = surface.display_hdr_info(adapter);
            probe.wgpu_hdr = info.coarse.and_then(|c| c.high_dynamic_range);
            probe.wgpu_bits_per_color = info.bits_per_color;
            if let Some(lum) = info.luminance {
                probe.wgpu_max_nits = lum.max_nits;
                probe.wgpu_max_full_nits = lum.max_full_frame_nits;
                probe.wgpu_min_nits = lum.min_nits;
                probe.wgpu_sdr_white_nits = lum.sdr_white_nits;
            }
        }
        self.last_probe = probe;
        &self.last_probe
    }

    /// Synchronize geometry/visibility and render one HDR test-pattern frame when active.
    pub fn sync_and_render(
        &mut self,
        should_show: bool,
        params: PatternViewParams,
    ) -> Result<bool, String> {
        // SAFETY: `main_hwnd` belongs to the live GPUI window hosting this backend.
        let main_presentable =
            unsafe { IsWindowVisible(self.main_hwnd) != 0 && IsIconic(self.main_hwnd) == 0 };
        if !should_show || !main_presentable || !self.last_probe.is_hdr_active() {
            self.set_visible(false);
            return Ok(false);
        }

        let Some((_x, _y, width, height)) =
            sync_overlay_geometry(self.main_hwnd, self.overlay_hwnd, self.route, true)
        else {
            self.set_visible(false);
            return Ok(false);
        };
        self.overlay_visible = true;
        self.subclass_shared
            .overlay_visible
            .store(true, Ordering::Release);

        let w = width.max(1) as u32;
        let h = height.max(1) as u32;
        self.ensure_surface_configured(w, h)?;
        self.render_frame(w, h, params)?;
        Ok(true)
    }

    fn set_visible(&mut self, visible: bool) {
        if self.overlay_visible == visible {
            return;
        }
        self.overlay_visible = visible;
        self.subclass_shared
            .overlay_visible
            .store(visible, Ordering::Release);
        if !self.overlay_hwnd.is_null() {
            // SAFETY: `overlay_hwnd` is live until `drop_surface_and_hwnd`.
            unsafe {
                let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
                let _ = ShowWindow(self.overlay_hwnd, cmd);
            }
        }
    }

    fn init_wgpu_for_current_hwnd(&mut self) -> Result<(), String> {
        let surface = create_wgpu_surface(&self.instance, self.overlay_hwnd)?;
        let adapter = match &self.adapter {
            Some(existing) if existing.is_surface_supported(&surface) => existing.clone(),
            _ => block_on(self.instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            }))
            .map_err(|e| format!("no DX12 HDR adapter: {e}"))?,
        };

        if self.device.is_none() {
            let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("rv-hdr-spike-device"),
                ..Default::default()
            }))
            .map_err(|e| format!("request_device failed: {e}"))?;

            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("rv-hdr-spike-shader"),
                source: wgpu::ShaderSource::Wgsl(TEST_PATTERN_WGSL.into()),
            });
            let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("rv-hdr-spike-bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rv-hdr-spike-uniform"),
                size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rv-hdr-spike-bg"),
                layout: &bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                }],
            });
            let pipeline_scrgb =
                create_hdr_pipeline(&device, &shader, &bgl, wgpu::TextureFormat::Rgba16Float);
            let pipeline_pq =
                create_hdr_pipeline(&device, &shader, &bgl, wgpu::TextureFormat::Rgb10a2Unorm);

            self.device = Some(device);
            self.queue = Some(queue);
            self.bgl = Some(bgl);
            self.uniform_buf = Some(uniform_buf);
            self.bind_group = Some(bind_group);
            self.pipeline_scrgb = Some(pipeline_scrgb);
            self.pipeline_pq = Some(pipeline_pq);
        }

        self.adapter = Some(adapter);
        self.surface = Some(surface);
        Ok(())
    }

    fn ensure_surface_configured(&mut self, width: u32, height: u32) -> Result<(), String> {
        let want = (width, height, self.output_mode);
        if self.configured_state == Some(want) && self.last_size == (width, height) {
            return Ok(());
        }
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| "wgpu surface missing".to_owned())?;
        let adapter = self
            .adapter
            .as_ref()
            .ok_or_else(|| "wgpu adapter missing".to_owned())?;
        let device = self
            .device
            .as_ref()
            .ok_or_else(|| "wgpu device missing".to_owned())?;

        let caps = surface.get_capabilities(adapter);
        let (format, color_space) = match self.output_mode {
            HdrOutputMode::ScRgbLinear => (
                wgpu::TextureFormat::Rgba16Float,
                wgpu::SurfaceColorSpace::ExtendedSrgbLinear,
            ),
            HdrOutputMode::Hdr10Pq => (
                wgpu::TextureFormat::Rgb10a2Unorm,
                wgpu::SurfaceColorSpace::Bt2100Pq,
            ),
        };
        let want_flag = color_space
            .to_color_spaces()
            .unwrap_or(wgpu::SurfaceColorSpaces::empty());
        if !caps.color_spaces(format).contains(want_flag) {
            return Err(format!(
                "surface does not advertise {format:?} + {color_space:?}"
            ));
        }
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space,
            width,
            height,
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
        };
        surface.configure(device, &config);
        self.configured_state = Some(want);
        self.last_size = (width, height);
        Ok(())
    }

    fn render_frame(
        &mut self,
        width: u32,
        height: u32,
        params: PatternViewParams,
    ) -> Result<(), String> {
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| "wgpu surface missing".to_owned())?;
        let device = self
            .device
            .as_ref()
            .ok_or_else(|| "wgpu device missing".to_owned())?;
        let queue = self
            .queue
            .as_ref()
            .ok_or_else(|| "wgpu queue missing".to_owned())?;
        let uniform_buf = self
            .uniform_buf
            .as_ref()
            .ok_or_else(|| "uniform buffer missing".to_owned())?;
        let bind_group = self
            .bind_group
            .as_ref()
            .ok_or_else(|| "bind group missing".to_owned())?;
        let pipeline = match self.output_mode {
            HdrOutputMode::ScRgbLinear => self.pipeline_scrgb.as_ref(),
            HdrOutputMode::Hdr10Pq => self.pipeline_pq.as_ref(),
        }
        .ok_or_else(|| "HDR render pipeline missing".to_owned())?;

        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => tex,
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => {
                self.configured_state = None;
                tex
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.configured_state = None;
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.configured_state = None;
                self.drop_surface_only();
                self.init_wgpu_for_current_hwnd()?;
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("surface validation error".to_owned());
            }
        };

        let sdr_white_nits = self.last_probe.effective_sdr_white_nits();
        let viewport = [
            width as f32,
            height as f32,
            sdr_white_nits,
            self.output_mode.code(),
        ];
        let payload = encode_uniforms(viewport, params);
        queue.write_buffer(uniform_buf, 0, &payload);

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("rv-hdr-spike-encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rv-hdr-spike-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(std::iter::once(encoder.finish()));
        queue.present(frame);
        Ok(())
    }

    fn drop_surface_only(&mut self) {
        self.surface = None;
        self.configured_state = None;
    }

    fn drop_surface_and_hwnd(&mut self) {
        // Release the DXGI swapchain surface BEFORE destroying the HWND it targets.
        self.surface = None;
        self.configured_state = None;
        self.subclass_shared
            .overlay_hwnd
            .store(0, Ordering::Release);
        if !self.overlay_hwnd.is_null() {
            // SAFETY: `overlay_hwnd` was created by `create_overlay_hwnd` and is destroyed once.
            unsafe {
                let _ = DestroyWindow(self.overlay_hwnd);
            }
            self.overlay_hwnd = ptr::null_mut();
        }
        self.overlay_visible = false;
        self.subclass_shared
            .overlay_visible
            .store(false, Ordering::Release);
    }
}

impl Drop for SpikeHdrBackend {
    fn drop(&mut self) {
        self.drop_surface_and_hwnd();
        if self.subclass_installed && !self.main_hwnd.is_null() {
            remove_subclass(self.main_hwnd);
            self.subclass_installed = false;
        }
    }
}

fn encode_uniforms(viewport: [f32; 4], params: PatternViewParams) -> [u8; 32] {
    let values = [
        viewport[0],
        viewport[1],
        viewport[2],
        viewport[3],
        params.pan_x,
        params.pan_y,
        params.zoom,
        0.0,
    ];
    let mut bytes = [0u8; 32];
    for (idx, value) in values.into_iter().enumerate() {
        let start = idx * 4;
        bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn create_hdr_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("rv-hdr-spike-pipeline-layout"),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("rv-hdr-spike-pipeline"),
        layout: Some(&layout),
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
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_wgpu_surface(
    instance: &wgpu::Instance,
    hwnd: HWND,
) -> Result<wgpu::Surface<'static>, String> {
    let nz = NonZeroIsize::new(hwnd as isize).ok_or_else(|| "overlay HWND is null".to_owned())?;
    let win32_handle = Win32WindowHandle::new(nz);
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::Win32(win32_handle),
    };
    // SAFETY: `overlay_hwnd` stays alive until `drop_surface_and_hwnd` drops `self.surface`.
    unsafe { instance.create_surface_unsafe(target) }
        .map_err(|e| format!("create_surface_unsafe failed: {e}"))
}

struct ThreadWaker(thread::Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => thread::park(),
        }
    }
}

const TEST_PATTERN_WGSL: &str = r#"
struct Params {
    // (viewport_w, viewport_h, sdr_white_nits, mode_code)
    // mode_code: 0 = scRGB (G10_P709, 1.0 = 80 nits), 1 = HDR10/PQ (G2084_P2020, 1.0 = 10000 nits)
    viewport: vec4<f32>,
    // (pan_x, pan_y, zoom, reserved)
    view: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Params;

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return vec4<f32>(pos[vid], 0.0, 1.0);
}

fn bt709_to_bt2020(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        0.6274040 * c.r + 0.3292820 * c.g + 0.0433136 * c.b,
        0.0690970 * c.r + 0.9195400 * c.g + 0.0113612 * c.b,
        0.0163916 * c.r + 0.0880132 * c.g + 0.8955950 * c.b,
    );
}

fn pq_oetf(linear_norm: vec3<f32>) -> vec3<f32> {
    let x = clamp(linear_norm, vec3<f32>(0.0), vec3<f32>(1.0));
    let m1 = 2610.0 / 16384.0;
    let m2 = (2523.0 / 4096.0) * 128.0;
    let c1 = 3424.0 / 4096.0;
    let c2 = (2413.0 / 4096.0) * 32.0;
    let c3 = (2392.0 / 4096.0) * 32.0;
    let xm1 = pow(x, vec3<f32>(m1));
    let num = c1 + c2 * xm1;
    let den = 1.0 + c3 * xm1;
    return pow(clamp(num / den, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(m2));
}

fn encode_nits(nits_bt709: vec3<f32>, mode_code: f32) -> vec3<f32> {
    let safe = max(nits_bt709, vec3<f32>(0.0));
    if mode_code > 0.5 {
        let nits_2020 = max(bt709_to_bt2020(safe), vec3<f32>(0.0));
        return pq_oetf(nits_2020 / 10000.0);
    }
    // Windows scRGB (DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709): 1.0 == 80 nits, unclipped > 1.0.
    return safe / 80.0;
}

@fragment
fn fs_main(@builtin(position) frag_pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = max(u.viewport.xy, vec2<f32>(1.0));
    let sdr_white = max(u.viewport.z, 80.0);
    let zoom = max(u.view.z, 0.25);
    let centered = (frag_pos.xy - dims * 0.5 - u.view.xy) / (dims * zoom) + vec2<f32>(0.5);

    var nits = vec3<f32>(10.0);
    let checker = ((u32(floor(frag_pos.x / 24.0)) + u32(floor(frag_pos.y / 24.0))) & 1u) == 0u;
    if checker {
        nits = vec3<f32>(16.0);
    }

    if centered.x >= 0.08 && centered.x <= 0.92 && centered.y >= 0.14 && centered.y <= 0.86 {
        let px = (centered.x - 0.08) / 0.84;
        let py = (centered.y - 0.14) / 0.72;
        nits = vec3<f32>(8.0);

        if py < 0.28 {
            // Band 1: 50% SDR gray (left) vs SDR reference white patch (right).
            if px < 0.48 {
                nits = vec3<f32>(sdr_white * 0.5);
            } else if px > 0.52 {
                nits = vec3<f32>(sdr_white);
            }
        } else if py > 0.34 && py < 0.64 {
            // Band 2: HDR highlight step wedges: 200 / 300 / 400 / 600 nits.
            if px < 0.235 {
                nits = vec3<f32>(200.0);
            } else if px > 0.255 && px < 0.49 {
                nits = vec3<f32>(300.0);
            } else if px > 0.51 && px < 0.745 {
                nits = vec3<f32>(400.0);
            } else if px > 0.765 {
                nits = vec3<f32>(600.0);
            }
        } else if py > 0.70 && py < 0.85 {
            // Band 3a: Smooth 10-bit monochrome luminance ramp (0 -> 600 nits).
            nits = vec3<f32>(px * 600.0);
        } else if py >= 0.85 {
            // Band 3b: Wide saturated RGB ramp (0 -> 400 nits) to inspect banding/gamut.
            let ramp = px * 400.0;
            nits = vec3<f32>(ramp, ramp * 0.45, (1.0 - px) * 280.0);
        }
    }

    return vec4<f32>(encode_nits(nits, u.viewport.w), 1.0);
}
"#;
