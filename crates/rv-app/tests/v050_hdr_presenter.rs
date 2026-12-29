// SPDX-License-Identifier: GPL-3.0-only
//! Integration tests for v0.5.0 Wave 3A: Route A native HDR activation matrix, luminance
//! overrides, pipeline preference, and `rv-render` direct `TextureView` rendering.

use std::sync::Arc;

use rv_app::platform::hdr_presenter::{
    NativeHdrActivationInput, apply_pipeline_to_effects, choose_hdr_pipeline,
    effective_hdr_peak_nits, effective_hdr_white_nits, should_activate_native_hdr,
};
use rv_core::{ActiveHdrPipeline, HdrOutputMode, ImageTransform, ResampleFilterKind};
use rv_render::RenderBudget;
use rv_render::effects::{OutputColorSpace, RenderEffects, SCRGB_REFERENCE_WHITE_NITS};
use rv_render::tile_cache::ViewportRect;
use rv_render::wgpu_engine::{
    FlatRgbaTileSource, PageLayer, RenderScene, ViewportRenderSession, WgpuGpuContext,
};

#[test]
fn native_hdr_activation_matrix_respects_mode_display_image_and_visibility() {
    let base = NativeHdrActivationInput {
        window_visible: true,
        has_ready_image: true,
        hdr_enabled: true,
        image_is_hdr: true,
        hdr_output_mode: HdrOutputMode::Auto,
    };

    assert!(should_activate_native_hdr(base));
    assert!(
        !should_activate_native_hdr(NativeHdrActivationInput {
            hdr_output_mode: HdrOutputMode::Off,
            ..base
        }),
        "Off never activates"
    );
    assert!(
        !should_activate_native_hdr(NativeHdrActivationInput {
            image_is_hdr: false,
            hdr_output_mode: HdrOutputMode::Auto,
            ..base
        }),
        "Auto stays SDR for SDR images"
    );
    assert!(
        should_activate_native_hdr(NativeHdrActivationInput {
            image_is_hdr: false,
            hdr_output_mode: HdrOutputMode::On,
            ..base
        }),
        "On activates for ready SDR images when display HDR is enabled"
    );
    assert!(
        !should_activate_native_hdr(NativeHdrActivationInput {
            hdr_enabled: false,
            hdr_output_mode: HdrOutputMode::On,
            ..base
        }),
        "display without HDR enabled always falls back to SDR"
    );
    assert!(
        !should_activate_native_hdr(NativeHdrActivationInput {
            has_ready_image: false,
            hdr_output_mode: HdrOutputMode::On,
            ..base
        }),
        "empty/error screen hides underlay"
    );
    assert!(
        !should_activate_native_hdr(NativeHdrActivationInput {
            window_visible: false,
            hdr_output_mode: HdrOutputMode::On,
            ..base
        }),
        "hidden/minimized window hides underlay"
    );
}

#[test]
fn hdr_white_peak_overrides_and_pipeline_selection_follow_priority() {
    assert_eq!(
        effective_hdr_white_nits(None, None),
        SCRGB_REFERENCE_WHITE_NITS
    );
    assert_eq!(effective_hdr_white_nits(None, Some(200.0)), 200.0);
    assert_eq!(effective_hdr_white_nits(Some(240.0), Some(200.0)), 240.0);
    // Out-of-range / non-finite overrides fall back cleanly to detected/default.
    assert_eq!(effective_hdr_white_nits(Some(10.0), Some(180.0)), 180.0);
    assert_eq!(effective_hdr_white_nits(Some(f32::NAN), None), 80.0);
    assert_eq!(effective_hdr_white_nits(None, Some(5_000.0)), 1_000.0);

    assert_eq!(effective_hdr_peak_nits(None, None), None);
    assert_eq!(effective_hdr_peak_nits(None, Some(400)), Some(400));
    assert_eq!(effective_hdr_peak_nits(Some(600), Some(400)), Some(600));
    assert_eq!(effective_hdr_peak_nits(Some(50), Some(400)), Some(400));

    assert_eq!(
        choose_hdr_pipeline(true, true),
        ActiveHdrPipeline::ScRgbLinear
    );
    assert_eq!(choose_hdr_pipeline(false, true), ActiveHdrPipeline::Hdr10Pq);
    assert_eq!(
        choose_hdr_pipeline(false, false),
        ActiveHdrPipeline::SdrSrgb
    );

    let mut fx = RenderEffects {
        apply_monitor_lut: true,
        ..RenderEffects::default()
    };
    apply_pipeline_to_effects(&mut fx, ActiveHdrPipeline::ScRgbLinear, 200.0, Some(400));
    assert_eq!(fx.output_color_space, OutputColorSpace::ScRgbLinear);
    assert!((fx.sdr_white_scale - 2.5).abs() < 1e-4);
    assert!((fx.display_headroom - 2.0).abs() < 1e-4);
    assert!(!fx.apply_monitor_lut, "native HDR bypasses SDR monitor LUT");

    apply_pipeline_to_effects(&mut fx, ActiveHdrPipeline::Hdr10Pq, 160.0, Some(640));
    assert_eq!(fx.output_color_space, OutputColorSpace::Hdr10Pq);
    assert!((fx.sdr_white_scale - 2.0).abs() < 1e-4);
    assert!((fx.display_headroom - 4.0).abs() < 1e-4);
}

#[test]
fn render_scene_to_view_draws_rgba16f_scrgb_without_readback() {
    let Ok(gpu) = WgpuGpuContext::new() else {
        eprintln!("[v050 hdr presenter test] skipping GPU test: no local adapter");
        return;
    };
    let gpu = Arc::new(gpu);
    let tex = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("v050-direct-view-test"),
        size: wgpu::Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let src = FlatRgbaTileSource {
        width: 8,
        height: 8,
        rgba8: [255, 128, 64, 255].repeat(64),
    };
    let mut session = ViewportRenderSession::new(
        gpu,
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    );
    let effects = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        ..RenderEffects::default()
    };
    let tiles = session
        .render_scene_to_view(
            &RenderScene {
                viewport_width: 8,
                viewport_height: 8,
                filter: ResampleFilterKind::Bilinear,
                is_interacting: false,
                checkerboard: false,
                checkerboard_size_px: 8.0,
                clear_color: [0.0, 0.0, 0.0, 1.0],
                pages: &[PageLayer {
                    image_id: 1,
                    image_width: 8,
                    image_height: 8,
                    target_rect: ViewportRect {
                        x: 0.0,
                        y: 0.0,
                        width: 8.0,
                        height: 8.0,
                    },
                    zoom: 1.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    transform: ImageTransform::new(),
                    source: &src,
                }],
            },
            &effects,
            &view,
            wgpu::TextureFormat::Rgba16Float,
        )
        .expect("render_scene_to_view should succeed");
    assert_eq!(tiles, 1);
}

#[test]
fn underlay_geometry_is_aligned_before_probing_surface_max_nits() {
    let mod_src = include_str!("../src/platform/hdr_presenter/mod.rs");
    let underlay_src = include_str!("../src/platform/hdr_presenter/win32_underlay.rs");

    for fn_name in ["fn probe_surface_caps(", "fn sync_and_render("] {
        let start = mod_src
            .find(fn_name)
            .unwrap_or_else(|| panic!("missing {fn_name}"));
        let body = &mod_src[start..];
        let align_pos = body
            .find("inner.sync_geometry_for_probe()")
            .unwrap_or_else(|| panic!("{fn_name} missing sync_geometry_for_probe"));
        let probe_pos = body
            .find("inner.surface_max_nits(")
            .unwrap_or_else(|| panic!("{fn_name} missing surface_max_nits"));
        assert!(
            align_pos < probe_pos,
            "{fn_name} must align underlay geometry before reading surface_max_nits"
        );
    }

    let helper_start = underlay_src
        .find("fn sync_geometry_for_probe(")
        .expect("missing sync_geometry_for_probe");
    let helper_end = underlay_src[helper_start..]
        .find("fn sync_geometry(")
        .expect("missing sync_geometry");
    let helper_body = &underlay_src[helper_start..helper_start + helper_end];
    assert!(helper_body.contains("sync_underlay_pos("));
    assert!(helper_body.contains("false"));
    assert!(!helper_body.contains("ShowWindow"));
    assert!(!helper_body.contains("shared.visible.store"));
}
