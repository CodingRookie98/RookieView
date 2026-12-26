// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 round-2 release performance gate: rest-state 1080p and 4K frames with the
//! default Lanczos3 resampler and SoftenAndSharpen spatial filter (cached GPU tiles).

use std::sync::Arc;
use std::time::Instant;

use rv_core::{ImageFilterKind, ImageTransform, ResampleFilterKind};
use rv_render::{
    FlatRgbaTileSource, PageLayer, RenderBudget, RenderEffects, RenderScene, TilePixelSource,
    ViewportRect, ViewportRenderSession, WgpuGpuContext,
};

fn sample_frame(source: &dyn TilePixelSource, width: u32, height: u32) {
    let Ok(gpu) = WgpuGpuContext::new() else {
        eprintln!("[v030_perf_gate] skipping: no local wgpu adapter");
        return;
    };
    let gpu = Arc::new(gpu);
    {
        let info = gpu.adapter_info();
        let lower_name = info.name.to_ascii_lowercase();
        let software_name = [
            "warp",
            "llvmpipe",
            "lavapipe",
            "swiftshader",
            "software",
            "basic render",
            "microsoft basic",
        ]
        .iter()
        .any(|needle| lower_name.contains(needle));
        if info.device_type.eq_ignore_ascii_case("Cpu") || software_name {
            eprintln!(
                "[v030_perf_gate] skipping timing assertions on software adapter: {} ({}, device_type={})",
                info.name, info.backend, info.device_type
            );
            return;
        }
    }
    let mut session = ViewportRenderSession::new(
        gpu,
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 128 * 1024 * 1024,
        },
    );
    let effects = RenderEffects {
        image_filter: ImageFilterKind::SoftenAndSharpen,
        ..RenderEffects::default()
    };
    let scene = RenderScene {
        viewport_width: width,
        viewport_height: height,
        filter: ResampleFilterKind::Lanczos3,
        is_interacting: false,
        checkerboard: false,
        checkerboard_size_px: 8.0,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        pages: &[PageLayer {
            image_id: 77,
            image_width: width,
            image_height: height,
            target_rect: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: width as f32,
                height: height as f32,
            },
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            transform: ImageTransform::new(),
            source,
        }],
    };
    let warm_started = Instant::now();
    for _ in 0..2 {
        let warm = session
            .render_frame_with_effects(&scene, &effects)
            .unwrap_or_else(|error| panic!("{width}x{height} warmup render failed: {error}"));
        assert_eq!(warm.width, width);
        assert_eq!(warm.height, height);
        assert_eq!(warm.filter_used, ResampleFilterKind::Lanczos3);
        assert!(!warm.bgra8.is_empty());
    }
    let warm_ms = warm_started.elapsed().as_secs_f64() * 1000.0;

    let mut samples_ms = Vec::with_capacity(20);
    for _ in 0..20 {
        let started = Instant::now();
        let frame = session
            .render_frame_with_effects(&scene, &effects)
            .unwrap_or_else(|error| panic!("{width}x{height} rest-state render failed: {error}"));
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(frame.width, width);
        assert_eq!(frame.height, height);
        assert_eq!(frame.filter_used, ResampleFilterKind::Lanczos3);
        samples_ms.push(elapsed_ms);
    }
    samples_ms.sort_by(|a, b| a.total_cmp(b));
    // True nearest-rank p95 over 20 samples: index 18 (19 of 20 frames must pass).
    let p95_index = (samples_ms.len() * 95).div_ceil(100).saturating_sub(1);
    let p95_ms = samples_ms[p95_index];
    let median_mid = samples_ms.len() / 2;
    let median_ms = (samples_ms[median_mid - 1] + samples_ms[median_mid]) / 2.0;
    let max_ms = samples_ms[samples_ms.len() - 1];
    // 1080p must sustain 60 fps; 4K rest-state gate allows 25 fps on entry GPUs.
    let gpu_limit_ms = if width <= 1920 { 16.7 } else { 40.0 };
    eprintln!(
        "[v030_perf_gate] {width}x{height} Lanczos3+SoftenAndSharpen warm={warm_ms:.2}ms median={median_ms:.2}ms p95={p95_ms:.2}ms max={max_ms:.2}ms p95_index={p95_index} limit={gpu_limit_ms:.1}ms samples={samples_ms:.2?} stats={:?}",
        session.cache_stats()
    );
    assert!(
        median_ms <= gpu_limit_ms,
        "{width}x{height} rest-state median {median_ms:.2}ms exceeds release gate {gpu_limit_ms:.1}ms (samples {samples_ms:?}, warm {warm_ms:.2}ms)"
    );
    assert!(
        p95_ms <= gpu_limit_ms,
        "{width}x{height} rest-state p95 {p95_ms:.2}ms (index {p95_index}) exceeds release gate {gpu_limit_ms:.1}ms (samples {samples_ms:?}, warm {warm_ms:.2}ms)"
    );
    assert!(p95_ms > 0.0 && p95_ms.is_finite());
}

#[test]
fn rest_state_1080p_and_4k_frames_pass_lanczos3_soften_and_sharpen_gate() {
    let width = 1920u32;
    let height = 1080u32;
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|index| {
            let x = (index % width) as u8;
            let y = ((index / width) % 256) as u8;
            [x, y, x.wrapping_add(y), 255]
        })
        .collect();
    let source = FlatRgbaTileSource {
        width,
        height,
        rgba8: pixels,
    };
    sample_frame(&source, width, height);
    drop(source);

    let width = 3840u32;
    let height = 2160u32;
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|index| {
            let x = (index % width) as u8;
            let y = ((index / width) % 256) as u8;
            [x, y, x.wrapping_add(y), 255]
        })
        .collect();
    let source = FlatRgbaTileSource {
        width,
        height,
        rgba8: pixels,
    };
    sample_frame(&source, width, height);
}
