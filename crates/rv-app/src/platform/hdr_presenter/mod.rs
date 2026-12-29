// SPDX-License-Identifier: GPL-3.0-only
//! Route A native HDR underlay presenter (`WS_POPUP` behind GPUI `Transparent` window).
//!
//! Windows binds a `wgpu::Surface` (`scRGB Rgba16Float` preferred, `HDR10/PQ Rgb10a2Unorm`
//! fallback) to an unowned `WS_POPUP` underlay HWND synchronized via `SetWindowSubclass`.
//! Non-Windows targets compile cleanly as a zero-cost no-op keeping `ActiveHdrPipeline::SdrSrgb`.

#[cfg(windows)]
mod surface;
#[cfg(windows)]
mod win32_underlay;

use rv_core::{
    ActiveHdrPipeline, HdrDisplayCapabilities, HdrOutputMode, normalize_hdr_peak_nits_override,
    normalize_hdr_sdr_white_nits_override,
};
use rv_render::effects::{OutputColorSpace, RenderEffects, SCRGB_REFERENCE_WHITE_NITS};
use rv_render::wgpu_engine::{RenderScene, ViewportRenderSession};

/// Inputs evaluated by [`should_activate_native_hdr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeHdrActivationInput {
    pub window_visible: bool,
    pub has_ready_image: bool,
    pub hdr_enabled: bool,
    pub image_is_hdr: bool,
    pub hdr_output_mode: HdrOutputMode,
}

/// Pure activation decision matrix for the Route A native HDR underlay.
///
/// - `Off`: never activates.
/// - `Auto`: activates only when the active monitor enables HDR and the image is HDR.
/// - `On`: activates whenever the active monitor enables HDR and a ready image is displayed.
/// - Hidden/minimized windows or empty/error screens always stay in `SdrSrgb`.
#[must_use]
pub const fn should_activate_native_hdr(input: NativeHdrActivationInput) -> bool {
    if !input.window_visible || !input.has_ready_image || !input.hdr_enabled {
        return false;
    }
    match input.hdr_output_mode {
        HdrOutputMode::Off => false,
        HdrOutputMode::Auto => input.image_is_hdr,
        HdrOutputMode::On => true,
    }
}

/// Resolve effective SDR white reference luminance (nits), honoring validated manual override.
#[must_use]
pub fn effective_hdr_white_nits(override_nits: Option<f32>, detected_nits: Option<f32>) -> f32 {
    if let Some(manual) = normalize_hdr_sdr_white_nits_override(override_nits) {
        return manual;
    }
    if let Some(detected) = detected_nits
        && detected.is_finite()
        && detected > 1.0
    {
        return detected.clamp(80.0, 1_000.0);
    }
    SCRGB_REFERENCE_WHITE_NITS
}

/// Resolve effective display peak luminance (nits), honoring validated manual override.
#[must_use]
pub const fn effective_hdr_peak_nits(
    override_nits: Option<u32>,
    detected_nits: Option<u32>,
) -> Option<u32> {
    if let Some(manual) = normalize_hdr_peak_nits_override(override_nits) {
        return Some(manual);
    }
    match detected_nits {
        Some(nits) if nits > 0 => Some(nits),
        _ => None,
    }
}

/// Pick the active HDR presentation pipeline from surface capability flags.
/// Prefers `scRGB (Rgba16Float)` over `HDR10/PQ (Rgb10a2Unorm)`, falling back to `SdrSrgb`.
#[must_use]
pub const fn choose_hdr_pipeline(supports_scrgb: bool, supports_pq: bool) -> ActiveHdrPipeline {
    if supports_scrgb {
        ActiveHdrPipeline::ScRgbLinear
    } else if supports_pq {
        ActiveHdrPipeline::Hdr10Pq
    } else {
        ActiveHdrPipeline::SdrSrgb
    }
}

/// Apply the chosen native HDR pipeline parameters onto `effects`.
pub fn apply_pipeline_to_effects(
    effects: &mut RenderEffects,
    pipeline: ActiveHdrPipeline,
    sdr_white_nits: f32,
    peak_nits: Option<u32>,
) {
    let safe_white = if sdr_white_nits.is_finite() && sdr_white_nits > 1.0 {
        sdr_white_nits
    } else {
        SCRGB_REFERENCE_WHITE_NITS
    };
    let headroom = match peak_nits {
        Some(peak) if peak > 0 => (peak as f32 / safe_white).max(1.0),
        _ => 1.0,
    };
    match pipeline {
        ActiveHdrPipeline::SdrSrgb => {
            effects.output_color_space = OutputColorSpace::SdrSrgb;
            effects.display_headroom = 1.0;
            effects.sdr_white_scale = 1.0;
        }
        ActiveHdrPipeline::ScRgbLinear => {
            effects.output_color_space = OutputColorSpace::ScRgbLinear;
            effects.sdr_white_scale = safe_white / SCRGB_REFERENCE_WHITE_NITS;
            effects.display_headroom = headroom;
            effects.apply_monitor_lut = false;
        }
        ActiveHdrPipeline::Hdr10Pq => {
            effects.output_color_space = OutputColorSpace::Hdr10Pq;
            effects.sdr_white_scale = safe_white / SCRGB_REFERENCE_WHITE_NITS;
            effects.display_headroom = headroom;
            effects.apply_monitor_lut = false;
        }
    }
}

/// Parameters for one [`NativeHdrController::sync_and_render`] call.
pub struct NativeHdrFrameParams<'a> {
    pub main_hwnd: isize,
    pub window_visible: bool,
    pub image_is_hdr: bool,
    pub hdr_output_mode: HdrOutputMode,
    pub hdr_peak_nits_override: Option<u32>,
    pub hdr_sdr_white_nits_override: Option<f32>,
    pub scene: &'a RenderScene<'a>,
    pub effects: RenderEffects,
}

/// Cross-platform native HDR underlay controller owned by `WgpuSurfaceProvider`.
#[cfg(windows)]
pub struct NativeHdrController {
    inner: Option<surface::WindowsHdrPresenter>,
    caps_cache: crate::platform::display_hdr::DisplayHdrCache,
    last_caps: HdrDisplayCapabilities,
    last_display_seq: u64,
    last_hwnd: isize,
    init_failed_for_hwnd: Option<isize>,
    last_present_fingerprint: Option<(u64, u64, ActiveHdrPipeline, u32, Option<u32>)>,
}

#[cfg(windows)]
impl Default for NativeHdrController {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl NativeHdrController {
    /// Create a lazily initialized native HDR underlay controller.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: None,
            caps_cache: crate::platform::display_hdr::DisplayHdrCache::default(),
            last_caps: HdrDisplayCapabilities::default(),
            last_display_seq: 0,
            last_hwnd: 0,
            init_failed_for_hwnd: None,
            last_present_fingerprint: None,
        }
    }

    /// Return the latest read-only HDR capabilities snapshot for the active monitor.
    #[must_use]
    pub fn hdr_display_capabilities(&self) -> HdrDisplayCapabilities {
        self.last_caps.clone()
    }

    /// Hide the underlay window immediately and report `SdrSrgb` as active.
    pub fn hide(&mut self) {
        if let Some(inner) = self.inner.as_mut() {
            inner.set_visible(false);
        }
        self.last_caps.active_pipeline = ActiveHdrPipeline::SdrSrgb;
        self.last_present_fingerprint = None;
    }

    /// Cheap pre-check using the TTL-cached display capabilities (no `DisplayConfig` syscall
    /// unless expired or invalidated by `WM_DISPLAYCHANGE`/`WM_DPICHANGED`/monitor change).
    pub fn should_attempt_native_hdr(
        &mut self,
        main_hwnd: isize,
        window_visible: bool,
        has_ready_image: bool,
        image_is_hdr: bool,
        hdr_output_mode: HdrOutputMode,
    ) -> bool {
        if main_hwnd == 0 {
            self.hide();
            return false;
        }
        if self.last_hwnd != main_hwnd {
            self.inner = None;
            self.last_hwnd = main_hwnd;
            self.init_failed_for_hwnd = None;
            self.last_display_seq = 0;
            self.last_present_fingerprint = None;
            self.caps_cache.invalidate();
        }
        if let Some(inner) = self.inner.as_ref() {
            let seq = inner.display_change_seq();
            if seq != self.last_display_seq {
                self.last_display_seq = seq;
                self.last_present_fingerprint = None;
                self.caps_cache.invalidate();
            }
        }
        let caps = self
            .caps_cache
            .for_hwnd(main_hwnd as *mut core::ffi::c_void);
        self.last_caps = caps.clone();
        let activate = should_activate_native_hdr(NativeHdrActivationInput {
            window_visible,
            has_ready_image,
            hdr_enabled: caps.hdr_enabled,
            image_is_hdr,
            hdr_output_mode,
        });
        if !activate {
            self.hide();
        }
        activate
    }

    /// Synchronize underlay geometry, display HDR capabilities, and render a native HDR frame
    /// when activation conditions hold. Returns `ActiveHdrPipeline::SdrSrgb` when callers should
    /// fall back to the offscreen SDR presentation path.
    pub fn sync_and_render(
        &mut self,
        session: &mut ViewportRenderSession,
        params: NativeHdrFrameParams<'_>,
        present_fingerprint: u64,
    ) -> ActiveHdrPipeline {
        if !self.should_attempt_native_hdr(
            params.main_hwnd,
            params.window_visible,
            !params.scene.pages.is_empty(),
            params.image_is_hdr,
            params.hdr_output_mode,
        ) {
            return ActiveHdrPipeline::SdrSrgb;
        }
        let mut caps = self.last_caps.clone();
        if let Some(inner) = self.inner.as_ref() {
            caps = crate::platform::display_hdr::merge_surface_hdr_info(
                caps,
                inner.surface_max_nits(session.gpu().adapter()),
                ActiveHdrPipeline::SdrSrgb,
            );
        }
        self.last_caps = caps.clone();

        if self.inner.is_none() {
            if self.init_failed_for_hwnd == Some(params.main_hwnd) {
                return ActiveHdrPipeline::SdrSrgb;
            }
            match surface::WindowsHdrPresenter::new(params.main_hwnd, session.gpu()) {
                Ok(presenter) => {
                    self.last_display_seq = presenter.display_change_seq();
                    self.inner = Some(presenter);
                }
                Err(err) => {
                    log::warn!("native HDR underlay init failed, falling back to SdrSrgb: {err}");
                    self.init_failed_for_hwnd = Some(params.main_hwnd);
                    return ActiveHdrPipeline::SdrSrgb;
                }
            }
        }

        let Some(inner) = self.inner.as_mut() else {
            return ActiveHdrPipeline::SdrSrgb;
        };
        let pipeline = inner.preferred_pipeline(session.gpu().adapter());
        if pipeline == ActiveHdrPipeline::SdrSrgb {
            inner.set_visible(false);
            self.last_present_fingerprint = None;
            self.last_caps.active_pipeline = ActiveHdrPipeline::SdrSrgb;
            return ActiveHdrPipeline::SdrSrgb;
        }

        let white_nits = effective_hdr_white_nits(
            params.hdr_sdr_white_nits_override,
            caps.detected_sdr_white_nits,
        );
        let peak_nits =
            effective_hdr_peak_nits(params.hdr_peak_nits_override, caps.detected_peak_nits);

        if inner.is_visible()
            && self.last_present_fingerprint
                == Some((
                    present_fingerprint,
                    self.last_display_seq,
                    pipeline,
                    white_nits.to_bits(),
                    peak_nits,
                ))
        {
            self.last_caps.active_pipeline = pipeline;
            return pipeline;
        }

        let mut effects = params.effects;
        apply_pipeline_to_effects(&mut effects, pipeline, white_nits, peak_nits);

        match inner.present_scene(session, params.scene, &effects, pipeline) {
            Ok(true) => {
                self.last_caps.active_pipeline = pipeline;
                self.last_present_fingerprint = Some((
                    present_fingerprint,
                    self.last_display_seq,
                    pipeline,
                    white_nits.to_bits(),
                    peak_nits,
                ));
                pipeline
            }
            Ok(false) => {
                self.last_present_fingerprint = None;
                self.last_caps.active_pipeline = ActiveHdrPipeline::SdrSrgb;
                ActiveHdrPipeline::SdrSrgb
            }
            Err(err) => {
                log::warn!("native HDR present failed, falling back to SdrSrgb: {err}");
                inner.set_visible(false);
                self.last_present_fingerprint = None;
                self.last_caps.active_pipeline = ActiveHdrPipeline::SdrSrgb;
                ActiveHdrPipeline::SdrSrgb
            }
        }
    }
}

/// Non-Windows no-op controller keeping `ActiveHdrPipeline::SdrSrgb`.
#[cfg(not(windows))]
#[derive(Default)]
pub struct NativeHdrController;

#[cfg(not(windows))]
impl NativeHdrController {
    /// Create a no-op HDR controller.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Always reports SDR fallback capabilities on non-Windows hosts.
    #[must_use]
    pub fn hdr_display_capabilities(&self) -> HdrDisplayCapabilities {
        HdrDisplayCapabilities::default()
    }

    /// No-op on non-Windows hosts.
    pub fn hide(&mut self) {}

    /// No-op on non-Windows hosts.
    pub fn should_attempt_native_hdr(
        &mut self,
        _main_hwnd: isize,
        _window_visible: bool,
        _has_ready_image: bool,
        _image_is_hdr: bool,
        _hdr_output_mode: HdrOutputMode,
    ) -> bool {
        false
    }

    /// Always returns `ActiveHdrPipeline::SdrSrgb` on non-Windows hosts.
    pub fn sync_and_render(
        &mut self,
        _session: &mut ViewportRenderSession,
        _params: NativeHdrFrameParams<'_>,
        _present_fingerprint: u64,
    ) -> ActiveHdrPipeline {
        ActiveHdrPipeline::SdrSrgb
    }
}
