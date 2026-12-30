// SPDX-License-Identifier: GPL-3.0-only
//! DX12/wgpu swapchain bound to the Route A `WS_POPUP` underlay HWND.

use std::num::NonZeroIsize;

use rv_core::ActiveHdrPipeline;
use rv_render::effects::RenderEffects;
use rv_render::wgpu_engine::{RenderScene, ViewportRenderSession, WgpuGpuContext};
use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};

use super::choose_hdr_pipeline;
use super::win32_underlay::UnderlayWindow;

/// Owns the `wgpu::Surface` targeting the Route A underlay HWND.
///
/// Field drop order invariant: `surface` is declared BEFORE `underlay`, so Rust always drops
/// the DXGI swapchain surface before `DestroyWindow(underlay_hwnd)`.
pub(super) struct WindowsHdrPresenter {
    surface: Option<wgpu::Surface<'static>>,
    underlay: UnderlayWindow,
    configured: Option<(u32, u32, ActiveHdrPipeline)>,
}

impl WindowsHdrPresenter {
    pub(super) fn new(main_hwnd: isize, gpu: &WgpuGpuContext) -> Result<Self, String> {
        let underlay = UnderlayWindow::new(main_hwnd)?;
        let surface = create_wgpu_surface(gpu.instance(), underlay.underlay_hwnd())?;
        if !gpu.adapter().is_surface_supported(&surface) {
            return Err("active wgpu adapter does not support the HDR underlay surface".to_owned());
        }
        Ok(Self {
            surface: Some(surface),
            underlay,
            configured: None,
        })
    }

    pub(super) fn display_change_seq(&self) -> u64 {
        self.underlay.display_change_seq()
    }

    pub(super) fn set_visible(&mut self, visible: bool) {
        self.underlay.set_visible(visible);
    }

    pub(super) fn is_visible(&self) -> bool {
        self.underlay.is_visible()
    }

    pub(super) fn sync_geometry_for_probe(&self) {
        self.underlay.sync_geometry_for_probe();
    }

    pub(super) fn surface_max_nits(&self, adapter: &wgpu::Adapter) -> Option<f32> {
        let surface = self.surface.as_ref()?;
        surface.display_hdr_info(adapter).luminance?.max_nits
    }

    pub(super) fn preferred_pipeline(&self, adapter: &wgpu::Adapter) -> ActiveHdrPipeline {
        let Some(surface) = self.surface.as_ref() else {
            return ActiveHdrPipeline::SdrSrgb;
        };
        let caps = surface.get_capabilities(adapter);
        let scrgb_flag = wgpu::SurfaceColorSpace::ExtendedSrgbLinear
            .to_color_spaces()
            .unwrap_or(wgpu::SurfaceColorSpaces::empty());
        let pq_flag = wgpu::SurfaceColorSpace::Bt2100Pq
            .to_color_spaces()
            .unwrap_or(wgpu::SurfaceColorSpaces::empty());
        let supports_scrgb = !scrgb_flag.is_empty()
            && caps
                .color_spaces(wgpu::TextureFormat::Rgba16Float)
                .contains(scrgb_flag);
        let supports_pq = !pq_flag.is_empty()
            && caps
                .color_spaces(wgpu::TextureFormat::Rgb10a2Unorm)
                .contains(pq_flag);
        choose_hdr_pipeline(supports_scrgb, supports_pq)
    }

    pub(super) fn present_scene(
        &mut self,
        session: &mut ViewportRenderSession,
        scene: &RenderScene<'_>,
        effects: &RenderEffects,
        pipeline: ActiveHdrPipeline,
    ) -> Result<bool, String> {
        if !self.underlay.is_main_presentable() {
            self.underlay.set_visible(false);
            return Ok(false);
        }
        let Some((width, height)) = self.underlay.sync_geometry(true) else {
            self.underlay.set_visible(false);
            return Ok(false);
        };
        let (format, color_space) = match pipeline {
            ActiveHdrPipeline::ScRgbLinear => (
                wgpu::TextureFormat::Rgba16Float,
                wgpu::SurfaceColorSpace::ExtendedSrgbLinear,
            ),
            ActiveHdrPipeline::Hdr10Pq => (
                wgpu::TextureFormat::Rgb10a2Unorm,
                wgpu::SurfaceColorSpace::Bt2100Pq,
            ),
            ActiveHdrPipeline::SdrSrgb => {
                self.underlay.set_visible(false);
                return Ok(false);
            }
        };
        self.ensure_configured(session.gpu(), width, height, pipeline, format, color_space)?;

        let Some(surface) = self.surface.as_ref() else {
            return Ok(false);
        };
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => tex,
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => {
                self.configured = None;
                tex
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.configured = None;
                return Ok(true);
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(true);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.configured = None;
                self.surface = None;
                self.surface = Some(create_wgpu_surface(
                    session.gpu().instance(),
                    self.underlay.underlay_hwnd(),
                )?);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("HDR swapchain validation error".to_owned());
            }
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        session
            .render_scene_to_view(scene, effects, &view, format)
            .map_err(|err| err.to_string())?;
        session.gpu().queue().present(frame);
        Ok(true)
    }

    fn ensure_configured(
        &mut self,
        gpu: &WgpuGpuContext,
        width: u32,
        height: u32,
        pipeline: ActiveHdrPipeline,
        format: wgpu::TextureFormat,
        color_space: wgpu::SurfaceColorSpace,
    ) -> Result<(), String> {
        let want = (width, height, pipeline);
        if self.configured == Some(want) {
            return Ok(());
        }
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| "HDR surface missing".to_owned())?;
        let caps = surface.get_capabilities(gpu.adapter());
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
        surface.configure(gpu.device(), &config);
        self.configured = Some(want);
        Ok(())
    }
}

impl Drop for WindowsHdrPresenter {
    fn drop(&mut self) {
        // Explicit early release ensures the swapchain is torn down before `UnderlayWindow::drop`.
        self.surface = None;
        self.configured = None;
    }
}

fn create_wgpu_surface(
    instance: &wgpu::Instance,
    hwnd: isize,
) -> Result<wgpu::Surface<'static>, String> {
    let nz = NonZeroIsize::new(hwnd).ok_or_else(|| "underlay HWND is null".to_owned())?;
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
        raw_window_handle: RawWindowHandle::Win32(Win32WindowHandle::new(nz)),
    };
    // SAFETY: `WindowsHdrPresenter` guarantees `surface` drops before `DestroyWindow(hwnd)`.
    unsafe { instance.create_surface_unsafe(target) }
        .map_err(|err| format!("create_surface_unsafe(underlay) failed: {err}"))
}
