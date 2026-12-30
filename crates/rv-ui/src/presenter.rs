// SPDX-License-Identifier: GPL-3.0-only
//! GPUI frame presentation adapter decoupling `rv-ui` from `wgpu` / `rv-render`.

use std::sync::Arc;

use gpui::{RenderImage, Window};
use image::{Frame, RgbaImage};
use rv_core::{
    ActiveHdrPipeline, ColorChannelView, ColorInfo, ColorManagementMode, DecodedImage,
    HdrDisplayCapabilities, HdrOutputMode, ImageAdjustments, ImageError, ImageFilterKind,
    ImageTransform, LoadId, ReadingMode, ResampleFilterKind, ToneMapOperator, TransparencyBgMode,
};

use crate::viewport_lite::RenderImageCache;

/// CPU-readback BGRA8 frame produced by an offscreen [`ViewportSurfaceProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceFrame {
    pub width: u32,
    pub height: u32,
    pub bgra8: Vec<u8>,
}

/// Parameters describing a single viewport render pass requested by [`GpuiFramePresenter`].
#[derive(Debug, Clone, Copy)]
pub struct SurfaceRenderRequest<'a> {
    pub primary_id: LoadId,
    pub primary: &'a DecodedImage,
    pub secondary: Option<(LoadId, &'a DecodedImage)>,
    pub transform: ImageTransform,
    pub reading_mode: ReadingMode,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub phys_width: u32,
    pub phys_height: u32,
    pub filter: ResampleFilterKind,
    pub is_interacting: bool,
    pub checkerboard: bool,
    pub canvas_bg: u32,
}

/// Color/filter/tone-map parameters forwarded from the shell snapshot to the surface provider.
/// Kept separate from [`SurfaceRenderRequest`] so existing request literals stay source-compatible.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceRenderEffects {
    /// Persisted spatial pre-filter (`None`/`Soften`/`SoftenAndSharpen`).
    pub image_filter: ImageFilterKind,
    /// Session-only linear-light color adjustments (never persisted).
    pub adjustments: ImageAdjustments,
    /// Persisted HDR-to-SDR tone-map operator.
    pub tone_map_operator: ToneMapOperator,
    /// Persisted ICC color-management mode for the main presentation path and CPU fallback.
    pub color_management_mode: ColorManagementMode,
    /// Active monitor ICC profile bytes (only loaded for Monitor mode; identity participates
    /// in surface cache invalidation and is validated again by the color engine).
    pub monitor_icc: Option<Arc<[u8]>>,
    /// Persisted transparency backdrop mode (`Checkerboard` / `Black` / `White` / `ThemeBg`).
    pub transparency_bg_mode: TransparencyBgMode,
    /// Session-only isolated RGBA channel view mode (`Rgb` / `Red` / `Green` / `Blue` / `Alpha`).
    pub channel_view: ColorChannelView,
}

impl Default for SurfaceRenderEffects {
    fn default() -> Self {
        Self {
            image_filter: ImageFilterKind::None,
            adjustments: ImageAdjustments::default(),
            tone_map_operator: ToneMapOperator::Bt2408,
            color_management_mode: ColorManagementMode::Srgb,
            monitor_icc: None,
            transparency_bg_mode: TransparencyBgMode::Checkerboard,
            channel_view: ColorChannelView::Rgb,
        }
    }
}

/// Request passed to [`ViewportSurfaceProvider::sync_native_hdr_state`] for Route A underlay sync.
#[derive(Debug, Clone, Copy)]
pub struct NativeHdrSyncRequest<'a> {
    /// Whether the host window currently has a presentable image and is not hidden/empty.
    pub window_visible: bool,
    /// Current viewport scene description (primary/secondary, geometry, filter, backdrop).
    pub scene: &'a SurfaceRenderRequest<'a>,
    /// Active effects, color management mode, transparency backdrop, and channel view.
    pub effects: &'a SurfaceRenderEffects,
    /// User's HDR presentation preference (`Off` / `Auto` / `On`).
    pub hdr_output_mode: HdrOutputMode,
    /// Optional manual peak luminance override in nits.
    pub hdr_peak_nits_override: Option<u32>,
    /// Optional manual SDR white reference override in nits.
    pub hdr_sdr_white_nits_override: Option<f32>,
}

/// Port implemented by `rv-render` (via `rv-app`) to render viewports without leaking `wgpu` into
/// `rv-ui`.
pub trait ViewportSurfaceProvider: Send {
    /// Render the viewport described by `req` into a tightly-packed BGRA8 [`SurfaceFrame`].
    fn render_surface(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
    ) -> Result<SurfaceFrame, ImageError>;

    /// Render with explicit linear-light filter/color/tone-map effects.
    /// Providers that do not implement effects fall back to [`Self::render_surface`].
    fn render_surface_with_effects(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        effects: SurfaceRenderEffects,
    ) -> Result<SurfaceFrame, ImageError> {
        let _ = effects;
        self.render_surface(req)
    }

    /// Evict cached GPU resources associated with `id`.
    fn evict_image(&mut self, id: LoadId);

    /// Release the offscreen render target and staging buffer; recreated on the next render.
    fn release_offscreen_target(&mut self) {}

    /// Read-only HDR capability snapshot of the active monitor and effective pipeline.
    fn hdr_display_capabilities(&self) -> HdrDisplayCapabilities {
        HdrDisplayCapabilities::default()
    }

    /// Synchronize the optional native HDR underlay surface (Route A) and return the active
    /// presentation pipeline. Providers without native HDR support keep `SdrSrgb`.
    fn sync_native_hdr_state(&mut self, _req: NativeHdrSyncRequest<'_>) -> ActiveHdrPipeline {
        ActiveHdrPipeline::SdrSrgb
    }

    /// Immediately hide any native HDR underlay window (e.g. empty/error screen).
    fn hide_native_hdr_underlay(&mut self) {}
}

/// Compute non-zero physical pixel dimensions from logical viewport size and HiDPI scale factor.
pub fn physical_viewport_size(logical_w: f32, logical_h: f32, scale_factor: f32) -> (u32, u32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let to_phys = |logical: f32| -> u32 {
        if !logical.is_finite() || logical <= 0.0 {
            return 1;
        }
        // 4_294_967_040.0 is the largest f32 strictly representable <= u32::MAX.
        let scaled = (logical * scale).round().clamp(1.0, 4_294_967_040.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "scaled is finite and clamped to [1.0, 4_294_967_040.0] <= u32::MAX"
        )]
        let px = scaled as u32;
        px
    };
    (to_phys(logical_w), to_phys(logical_h))
}

/// Wrap a tightly-packed BGRA8 buffer in a GPUI [`RenderImage`].
///
/// # Errors
///
/// Returns [`ImageError::TooLarge`] on dimension overflow or [`ImageError::Decode`] when
/// dimensions are zero or `bgra8.len()` does not match `width * height * 4`.
pub fn bgra8_to_render_image(
    width: u32,
    height: u32,
    bgra8: Vec<u8>,
) -> Result<Arc<RenderImage>, ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Decode(format!(
            "invalid RenderImage dimensions: {width}x{height}"
        )));
    }
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| {
            ImageError::TooLarge(format!("BGRA dimensions overflow: {width}x{height}"))
        })?;
    if bgra8.len() != expected {
        return Err(ImageError::Decode(format!(
            "invalid BGRA buffer length for {width}x{height}: expected {expected} bytes, got {}",
            bgra8.len()
        )));
    }
    let buffer = RgbaImage::from_raw(width, height, bgra8)
        .ok_or_else(|| ImageError::Decode("invalid BGRA buffer length for RenderImage".into()))?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

/// Manages the currently presented GPUI [`RenderImage`], optional offscreen GPU provider, and
/// CPU fallback cache while recycling replaced images from GPUI's atlas.
#[derive(Default)]
pub struct GpuiFramePresenter {
    active: Option<Arc<RenderImage>>,
    provider: Option<Box<dyn ViewportSurfaceProvider>>,
    fallback_cache: RenderImageCache,
    active_hdr_pipeline: ActiveHdrPipeline,
}

impl GpuiFramePresenter {
    /// Create a new presenter with an optional [`ViewportSurfaceProvider`].
    pub fn new(provider: Option<Box<dyn ViewportSurfaceProvider>>) -> Self {
        Self {
            active: None,
            provider,
            fallback_cache: RenderImageCache::default(),
            active_hdr_pipeline: ActiveHdrPipeline::SdrSrgb,
        }
    }

    /// Current effective HDR presentation pipeline driving main-window transparency.
    pub fn active_hdr_pipeline(&self) -> ActiveHdrPipeline {
        self.active_hdr_pipeline
    }

    /// Read-only HDR capability snapshot from the attached provider, or SDR default.
    pub fn hdr_display_capabilities(&self) -> HdrDisplayCapabilities {
        self.provider
            .as_ref()
            .map_or_else(HdrDisplayCapabilities::default, |p| {
                p.hdr_display_capabilities()
            })
    }

    /// Synchronize the attached provider's native HDR underlay and record the active pipeline.
    pub fn sync_native_hdr_state(&mut self, req: NativeHdrSyncRequest<'_>) -> ActiveHdrPipeline {
        let next = self
            .provider
            .as_mut()
            .map_or(ActiveHdrPipeline::SdrSrgb, |p| p.sync_native_hdr_state(req));
        self.active_hdr_pipeline = next;
        next
    }

    /// Hide any native HDR underlay window and reset the effective pipeline to `SdrSrgb`.
    pub fn hide_native_hdr_underlay(&mut self) {
        if let Some(provider) = &mut self.provider {
            provider.hide_native_hdr_underlay();
        }
        self.active_hdr_pipeline = ActiveHdrPipeline::SdrSrgb;
    }

    /// Install or replace the offscreen [`ViewportSurfaceProvider`] (e.g. after async GPU init).
    pub fn set_provider(&mut self, provider: Option<Box<dyn ViewportSurfaceProvider>>) {
        self.provider = provider;
    }

    /// Return `true` when an offscreen [`ViewportSurfaceProvider`] is currently attached.
    pub fn has_provider(&self) -> bool {
        self.provider.is_some()
    }

    /// Borrow the currently presented [`RenderImage`], if any.
    pub fn active_image(&self) -> Option<&Arc<RenderImage>> {
        self.active.as_ref()
    }

    /// Notify the attached [`ViewportSurfaceProvider`] to evict cached textures for `id`.
    pub fn evict_image(&mut self, id: LoadId) {
        if let Some(provider) = &mut self.provider {
            provider.evict_image(id);
        }
    }

    /// Ask the attached provider to release its offscreen GPU target and staging buffer.
    pub fn release_offscreen_target(&mut self) {
        if let Some(provider) = &mut self.provider {
            provider.release_offscreen_target();
        }
    }

    /// Replace the active [`RenderImage`], invoking `drop_fn` with the previous image when replaced.
    pub fn replace_active_with<F>(
        &mut self,
        next: Arc<RenderImage>,
        mut drop_fn: F,
    ) -> Arc<RenderImage>
    where
        F: FnMut(Arc<RenderImage>),
    {
        if let Some(old) = self.active.as_ref()
            && Arc::ptr_eq(old, &next)
        {
            return next;
        }
        let previous = self.active.replace(Arc::clone(&next));
        if let Some(old) = previous {
            drop_fn(old);
        }
        next
    }

    /// Clear the active [`RenderImage`] and fallback cache, passing any dropped image to `drop_fn`.
    pub fn clear_with<F>(&mut self, mut drop_fn: F)
    where
        F: FnMut(Arc<RenderImage>),
    {
        self.fallback_cache.clear();
        if let Some(old) = self.active.take() {
            drop_fn(old);
        }
    }

    /// Clear the active [`RenderImage`] and fallback cache, recycling the old image from `window`.
    pub fn clear_and_drop(&mut self, window: &mut Window) {
        self.clear_with(|old| {
            let _ = window.drop_image(old);
        });
    }

    /// Render a frame via the attached [`ViewportSurfaceProvider`] and recycle any old image via
    /// `drop_fn`.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Unsupported`] if no provider is attached, or propagates provider /
    /// frame conversion errors.
    pub fn present_surface_with<F>(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        drop_fn: F,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        F: FnMut(Arc<RenderImage>),
    {
        self.present_surface_with_effects(req, SurfaceRenderEffects::default(), drop_fn)
    }

    /// Render an offscreen capture frame through the attached provider without touching the
    /// active presented image or fallback cache.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Unsupported`] when no provider is attached, or propagates the
    /// provider render failure.
    pub fn capture_surface_frame(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        effects: &SurfaceRenderEffects,
    ) -> Result<SurfaceFrame, ImageError> {
        let provider = self.provider.as_mut().ok_or_else(|| {
            ImageError::Unsupported("no viewport surface provider attached".into())
        })?;
        provider.render_surface_with_effects(req, effects.clone())
    }

    /// Render with explicit filter/color/tone-map effects and recycle any old image via `drop_fn`.
    pub fn present_surface_with_effects<F>(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        effects: SurfaceRenderEffects,
        drop_fn: F,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        F: FnMut(Arc<RenderImage>),
    {
        let provider = self.provider.as_mut().ok_or_else(|| {
            ImageError::Unsupported("no viewport surface provider attached".into())
        })?;
        let frame = provider.render_surface_with_effects(req, effects)?;
        let render_image = bgra8_to_render_image(frame.width, frame.height, frame.bgra8)?;
        self.fallback_cache.clear();
        Ok(self.replace_active_with(render_image, drop_fn))
    }

    /// Render a frame via the attached [`ViewportSurfaceProvider`] and recycle any replaced
    /// [`RenderImage`] on `window`.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::present_surface_with`].
    pub fn present_surface(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        window: &mut Window,
    ) -> Result<Arc<RenderImage>, ImageError> {
        self.present_surface_effects(req, SurfaceRenderEffects::default(), window)
    }

    /// Render with explicit effects and recycle the replaced [`RenderImage`] on `window`.
    pub fn present_surface_effects(
        &mut self,
        req: &SurfaceRenderRequest<'_>,
        effects: SurfaceRenderEffects,
        window: &mut Window,
    ) -> Result<Arc<RenderImage>, ImageError> {
        self.present_surface_with_effects(req, effects, |old| {
            let _ = window.drop_image(old);
        })
    }

    /// Present a CPU fallback [`RenderImage`] through [`RenderImageCache`] and recycle any old
    /// image via `drop_fn` when the image identity/transform changes.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`RenderImageCache::get_or_build`].
    pub fn present_fallback_with<T, F>(
        &mut self,
        id: LoadId,
        image: &DecodedImage,
        transform: ImageTransform,
        transformer: T,
        drop_fn: F,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        T: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
        F: FnMut(Arc<RenderImage>),
    {
        self.present_fallback_with_effects(
            id,
            image,
            transform,
            &SurfaceRenderEffects::default(),
            |_, _, _, _| {},
            transformer,
            drop_fn,
        )
    }

    /// Present the CPU fallback with the same color-management mode, monitor ICC identity and
    /// color-manager callback as the GPU path (cache invalidates when mode/monitor change).
    #[expect(
        clippy::too_many_arguments,
        reason = "CPU fallback forwards image, transform, color effects, color manager, transformer and recycle callback"
    )]
    pub fn present_fallback_with_effects<T, C, F>(
        &mut self,
        id: LoadId,
        image: &DecodedImage,
        transform: ImageTransform,
        effects: &SurfaceRenderEffects,
        color_manager: C,
        transformer: T,
        drop_fn: F,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        T: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
        C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
        F: FnMut(Arc<RenderImage>),
    {
        let render_image = self.fallback_cache.get_or_build_with_color(
            id,
            image,
            transform,
            effects.color_management_mode,
            effects.monitor_icc.clone(),
            color_manager,
            transformer,
        )?;
        Ok(self.replace_active_with(render_image, drop_fn))
    }

    /// Present a CPU fallback [`RenderImage`] through [`RenderImageCache`] and recycle any
    /// replaced [`RenderImage`] on `window`.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::present_fallback_with`].
    pub fn present_fallback<T>(
        &mut self,
        id: LoadId,
        image: &DecodedImage,
        transform: ImageTransform,
        transformer: T,
        window: &mut Window,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        T: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
    {
        self.present_fallback_with(id, image, transform, transformer, |old| {
            let _ = window.drop_image(old);
        })
    }

    /// CPU fallback that recycles the replaced image on `window` with explicit color effects.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`Self::present_fallback_with_effects`].
    #[expect(
        clippy::too_many_arguments,
        reason = "CPU fallback convenience method forwards image, transform, color effects, color manager, transformer and window"
    )]
    pub fn present_fallback_effects<T, C>(
        &mut self,
        id: LoadId,
        image: &DecodedImage,
        transform: ImageTransform,
        effects: &SurfaceRenderEffects,
        color_manager: C,
        transformer: T,
        window: &mut Window,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        T: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
        C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
    {
        self.present_fallback_with_effects(
            id,
            image,
            transform,
            effects,
            color_manager,
            transformer,
            |old| {
                let _ = window.drop_image(old);
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::FormatKind;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockProvider {
        calls: usize,
        evicted: Vec<LoadId>,
        fail: bool,
        releases: Arc<AtomicUsize>,
    }

    impl MockProvider {
        fn new() -> Self {
            Self {
                calls: 0,
                evicted: Vec::new(),
                fail: false,
                releases: Arc::new(AtomicUsize::new(0)),
            }
        }

        fn with_release_counter(releases: Arc<AtomicUsize>) -> Self {
            Self {
                releases,
                ..Self::new()
            }
        }
    }

    impl ViewportSurfaceProvider for MockProvider {
        fn render_surface(
            &mut self,
            req: &SurfaceRenderRequest<'_>,
        ) -> Result<SurfaceFrame, ImageError> {
            self.calls += 1;
            if self.fail {
                return Err(ImageError::Decode("mock render failure".into()));
            }
            let len = (req.phys_width as usize) * (req.phys_height as usize) * 4;
            Ok(SurfaceFrame {
                width: req.phys_width,
                height: req.phys_height,
                bgra8: vec![42; len],
            })
        }

        fn evict_image(&mut self, id: LoadId) {
            self.evicted.push(id);
        }

        fn release_offscreen_target(&mut self) {
            self.releases.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn sample_decoded() -> DecodedImage {
        DecodedImage::from_rgba8(2, 2, vec![255; 16], FormatKind::Png)
    }

    #[test]
    fn physical_viewport_size_scales_rounds_and_clamps_non_positive_inputs() {
        assert_eq!(physical_viewport_size(1200.0, 800.0, 1.0), (1200, 800));
        assert_eq!(physical_viewport_size(1200.0, 800.0, 1.5), (1800, 1200));
        assert_eq!(physical_viewport_size(100.0, 100.0, 1.254), (125, 125));
        assert_eq!(physical_viewport_size(0.0, -10.0, 2.0), (1, 1));
        assert_eq!(physical_viewport_size(f32::NAN, 50.0, 0.0), (1, 50));
        assert_eq!(physical_viewport_size(100.0, 200.0, f32::NAN), (100, 200));
    }

    #[test]
    fn bgra8_to_render_image_validates_dimensions_and_length() {
        let ok = bgra8_to_render_image(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255])
            .expect("valid bgra8 should construct RenderImage");
        assert_eq!(
            ok.size(0),
            gpui::size(gpui::DevicePixels(2), gpui::DevicePixels(1))
        );

        assert!(matches!(
            bgra8_to_render_image(0, 1, vec![]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            bgra8_to_render_image(2, 2, vec![0; 8]),
            Err(ImageError::Decode(_))
        ));
        assert!(matches!(
            bgra8_to_render_image(u32::MAX, u32::MAX, vec![]),
            Err(ImageError::TooLarge(_))
        ));
    }

    #[test]
    fn presenter_recycles_old_images_across_surface_fallback_and_clear() {
        let decoded = sample_decoded();
        let id1 = LoadId::new(1);
        let id2 = LoadId::new(2);
        let mut presenter = GpuiFramePresenter::default();
        let mut dropped: Vec<Arc<RenderImage>> = Vec::new();

        let no_provider_req = SurfaceRenderRequest {
            primary_id: id1,
            primary: &decoded,
            secondary: None,
            transform: ImageTransform::new(),
            reading_mode: ReadingMode::Single,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            phys_width: 4,
            phys_height: 4,
            filter: ResampleFilterKind::Lanczos3,
            is_interacting: false,
            checkerboard: false,
            canvas_bg: 0x202020,
        };
        assert!(matches!(
            presenter.present_surface_with(&no_provider_req, |old| dropped.push(old)),
            Err(ImageError::Unsupported(_))
        ));
        assert!(presenter.active_image().is_none());

        // Fallback builds once and reuses cache hit without dropping active image.
        let fb1 = presenter
            .present_fallback_with(
                id1,
                &decoded,
                ImageTransform::new(),
                |_, w, h, b| Ok((w, h, b.to_vec())),
                |old| dropped.push(old),
            )
            .expect("fallback 1");
        let fb1_hit = presenter
            .present_fallback_with(
                id1,
                &decoded,
                ImageTransform::new(),
                |_, _, _, _| panic!("fallback cache hit should not rebuild"),
                |old| dropped.push(old),
            )
            .expect("fallback hit");
        assert!(Arc::ptr_eq(&fb1, &fb1_hit));
        assert!(dropped.is_empty());

        // Attach GPU surface provider and replace fallback image -> drops fb1.
        presenter.set_provider(Some(Box::new(MockProvider::new())));
        assert!(presenter.has_provider());
        let surf1 = presenter
            .present_surface_with(&no_provider_req, |old| dropped.push(old))
            .expect("surface 1");
        assert_eq!(dropped.len(), 1);
        assert!(Arc::ptr_eq(&dropped[0], &fb1));
        assert!(Arc::ptr_eq(
            presenter.active_image().expect("active surface"),
            &surf1
        ));

        // Next surface frame drops surf1.
        let surf2_req = SurfaceRenderRequest {
            primary_id: id2,
            ..no_provider_req
        };
        let surf2 = presenter
            .present_surface_with(&surf2_req, |old| dropped.push(old))
            .expect("surface 2");
        assert_eq!(dropped.len(), 2);
        assert!(Arc::ptr_eq(&dropped[1], &surf1));

        // Evict forwards to provider and clear_with drops surf2.
        presenter.evict_image(id1);
        presenter.clear_with(|old| dropped.push(old));
        assert!(presenter.active_image().is_none());
        assert_eq!(dropped.len(), 3);
        assert!(Arc::ptr_eq(&dropped[2], &surf2));
    }

    #[test]
    fn presenter_release_offscreen_target_forwards_only_when_provider_attached() {
        let releases = Arc::new(AtomicUsize::new(0));
        let mut presenter = GpuiFramePresenter::default();
        presenter.release_offscreen_target();
        assert_eq!(releases.load(Ordering::SeqCst), 0);

        presenter.set_provider(Some(Box::new(MockProvider::with_release_counter(
            Arc::clone(&releases),
        ))));
        presenter.release_offscreen_target();
        presenter.release_offscreen_target();
        assert_eq!(releases.load(Ordering::SeqCst), 2);
    }
}
