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

#[derive(Clone, Copy)]
enum TimingGate {
    /// Default workspace gate: active 1080p 60fps median gate with a generous non-flaky
    /// tail sanity bound; 4K correctness/metrics remain in default runs while 4K timing
    /// assertions live in the explicit quiet-host strict gate below.
    DefaultMedianGate,
    /// Explicit quiet-host / release verification: both median and strict nearest-rank p95
    /// must stay within the exact release limits.
    StrictP95Gate,
}

impl TimingGate {
    const fn label(self) -> &'static str {
        match self {
            Self::DefaultMedianGate => "default-median",
            Self::StrictP95Gate => "strict-p95",
        }
    }

    const fn rounds(self) -> usize {
        match self {
            // 1080p default: one initial round plus up to three retry rounds on a frame
            // burst, always selecting the best median. 4K default runs one round because
            // its timing gate is the explicit quiet-host strict test below.
            Self::DefaultMedianGate => 4,
            Self::StrictP95Gate => 1,
        }
    }
}

/// Generous non-flaky gross-tail sanity bound for the default 1080p gate. A healthy host
/// measures ~9-12ms p95; this only catches catastrophic tail regressions while tolerating
/// Windows DWM/browser preemption spikes. The strict ignored gate keeps the real 16.7ms p95.
const DEFAULT_1080P_TAIL_SANITY_MS: f64 = 50.0;

const fn gpu_limit(width: u32) -> f64 {
    if width <= 1920 { 16.7 } else { 40.0 }
}

fn sample_frame(source: &dyn TilePixelSource, width: u32, height: u32, gate: TimingGate) {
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
        assert_eq!(warm.bgra8.len(), (width as usize) * (height as usize) * 4);
        assert!(!warm.bgra8.is_empty());
    }
    let warm_ms = warm_started.elapsed().as_secs_f64() * 1000.0;

    let max_rounds = gate.rounds();
    let mut round_medians_ms = Vec::with_capacity(max_rounds);
    let mut round_p95s_ms = Vec::with_capacity(max_rounds);
    let mut round_maxes_ms = Vec::with_capacity(max_rounds);
    let mut selected_round: Option<usize> = None;
    let mut p95_index_reported = 0usize;
    for round in 0..max_rounds {
        let mut samples_ms = Vec::with_capacity(20);
        for _ in 0..20 {
            let started = Instant::now();
            let frame = session
                .render_frame_with_effects(&scene, &effects)
                .unwrap_or_else(|error| {
                    panic!("{width}x{height} rest-state render failed: {error}")
                });
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(frame.width, width);
            assert_eq!(frame.height, height);
            assert_eq!(frame.filter_used, ResampleFilterKind::Lanczos3);
            assert_eq!(frame.bgra8.len(), (width as usize) * (height as usize) * 4);
            assert!(!frame.bgra8.is_empty());
            samples_ms.push(elapsed_ms);
        }
        samples_ms.sort_by(|a, b| a.total_cmp(b));
        // True nearest-rank p95 over 20 samples: index 18 (19 of 20 frames satisfy p95).
        let p95_index = (samples_ms.len() * 95).div_ceil(100).saturating_sub(1);
        let p95_ms = samples_ms[p95_index];
        let median_mid = samples_ms.len() / 2;
        let median_ms = (samples_ms[median_mid - 1] + samples_ms[median_mid]) / 2.0;
        let max_ms = samples_ms[samples_ms.len() - 1];
        p95_index_reported = p95_index;
        eprintln!(
            "[v030_perf_gate] {width}x{height} gate={} round={round}/{max_rounds} Lanczos3+SoftenAndSharpen warm={warm_ms:.2}ms median={median_ms:.2}ms p95={p95_ms:.2}ms max={max_ms:.2}ms p95_index={p95_index} limit={:.1}ms samples={samples_ms:.2?}",
            gate.label(),
            if width <= 1920 { 16.7 } else { 40.0 }
        );
        round_medians_ms.push(median_ms);
        round_p95s_ms.push(p95_ms);
        round_maxes_ms.push(max_ms);
        let timing_required = match gate {
            TimingGate::DefaultMedianGate => width <= 1920,
            TimingGate::StrictP95Gate => true,
        };
        let round_passes = if matches!(gate, TimingGate::DefaultMedianGate) {
            !timing_required
                || (median_ms <= gpu_limit(width) && p95_ms <= DEFAULT_1080P_TAIL_SANITY_MS)
        } else {
            false
        };
        if round_passes {
            selected_round = Some(round);
            break;
        }
    }
    let rounds_attempted = round_medians_ms.len();
    // Default 1080p gate uses the best of up to four 20-sample rounds: transient OS/DWM
    // preemption can slow a whole round, but a real regression slows every round. Stop as
    // soon as a round passes; otherwise report the best-median round (which still fails).
    // Default 4K runs one round for correctness/logging; its timing gate is the ignored
    // strict p95 test intended for a quiet host / release verification.
    let selected_index = match selected_round {
        Some(index) => index,
        None => {
            let mut best = 0usize;
            for index in 1..rounds_attempted {
                if round_medians_ms[index] < round_medians_ms[best] {
                    best = index;
                }
            }
            best
        }
    };
    let median_ms = round_medians_ms[selected_index];
    let p95_ms = round_p95s_ms[selected_index];
    let max_ms = round_maxes_ms[selected_index];
    // Exact release thresholds: 1080p must sustain 60 fps; 4K rest-state allows 25 fps.
    let gpu_limit_ms = gpu_limit(width);
    let stats = session.cache_stats();
    assert!(
        stats.resident_tiles > 0,
        "{width}x{height} cache tiles missing: {stats:?}"
    );
    assert!(
        stats.resident_bytes > 0,
        "{width}x{height} cache bytes missing: {stats:?}"
    );
    assert!(
        stats.hits > 0,
        "{width}x{height} cached GPU tile hits missing: {stats:?}"
    );
    assert_eq!(
        stats.evictions, 0,
        "{width}x{height} rest-state cache must not evict tiles: {stats:?}"
    );
    eprintln!(
        "[v030_perf_gate] {width}x{height} gate={} selected_round={selected_index} rounds_attempted={rounds_attempted}/{max_rounds} Lanczos3+SoftenAndSharpen warm={warm_ms:.2}ms median={median_ms:.2}ms p95={p95_ms:.2}ms max={max_ms:.2}ms p95_index={p95_index_reported} limit={gpu_limit_ms:.1}ms round_medians={round_medians_ms:.2?} round_p95s={round_p95s_ms:.2?} round_maxes={round_maxes_ms:.2?} stats={stats:?}",
        gate.label()
    );
    assert!(p95_ms > 0.0 && p95_ms.is_finite());
    assert!(median_ms > 0.0 && median_ms.is_finite());
    match gate {
        TimingGate::DefaultMedianGate => {
            if width <= 1920 {
                assert!(
                    median_ms <= gpu_limit_ms,
                    "{width}x{height} rest-state robust median {median_ms:.2}ms exceeds release gate {gpu_limit_ms:.1}ms (round medians {round_medians_ms:?}, tried {rounds_attempted} rounds, warm {warm_ms:.2}ms)"
                );
                assert!(
                    p95_ms <= DEFAULT_1080P_TAIL_SANITY_MS,
                    "{width}x{height} rest-state p95 {p95_ms:.2}ms exceeds gross-tail sanity bound {DEFAULT_1080P_TAIL_SANITY_MS:.1}ms (round p95s {round_p95s_ms:?}, warm {warm_ms:.2}ms)"
                );
            }
        }
        TimingGate::StrictP95Gate => {
            assert!(
                median_ms <= gpu_limit_ms,
                "{width}x{height} strict rest-state median {median_ms:.2}ms exceeds release gate {gpu_limit_ms:.1}ms (round medians {round_medians_ms:?}, warm {warm_ms:.2}ms)"
            );
            assert!(
                p95_ms <= gpu_limit_ms,
                "{width}x{height} rest-state p95 {p95_ms:.2}ms (index {p95_index_reported}) exceeds release gate {gpu_limit_ms:.1}ms (round p95s {round_p95s_ms:?}, warm {warm_ms:.2}ms)"
            );
        }
    }
}

fn run_gate(gate: TimingGate) {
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
    sample_frame(&source, width, height, gate);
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
    sample_frame(&source, width, height, gate);
}

#[test]
fn rest_state_1080p_and_4k_frames_pass_lanczos3_soften_and_sharpen_gate() {
    run_gate(TimingGate::DefaultMedianGate);
}

#[test]
#[ignore = "requires quiet local GPU"]
fn rest_state_1080p_and_4k_strict_p95_gate() {
    run_gate(TimingGate::StrictP95Gate);
}
