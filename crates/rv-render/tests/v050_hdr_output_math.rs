// SPDX-License-Identifier: GPL-3.0-only
//! v0.5.0 Wave 1A-Math offscreen GPU regression tests for HDR10/PQ, scRGB linear,
//! and SDR sRGB output paths on real `Rgba16Float`, `Rgb10a2Unorm`, and `Bgra8Unorm` targets.

use std::sync::{Arc, OnceLock};

use rv_core::{ColorInfo, ImageTransform, ResampleFilterKind, ToneMapOperator, half_to_f32};
use rv_render::effects::{F16_MAX_FINITE, PQ_MAX_LUMINANCE_NITS};
use rv_render::wgpu_engine::RawRenderedFrame;
use rv_render::{
    FlatRgba16FTileSource, OutputColorSpace, PageLayer, RenderBudget, RenderEffects, RenderScene,
    TilePixelSource, ViewportRect, ViewportRenderSession, WgpuGpuContext,
};

fn gpu() -> Option<Arc<WgpuGpuContext>> {
    static GPU: OnceLock<Option<Arc<WgpuGpuContext>>> = OnceLock::new();
    GPU.get_or_init(|| match WgpuGpuContext::new() {
        Ok(context) => {
            let info = context.adapter_info();
            eprintln!(
                "[v050_hdr_output_math] GPU adapter: {} ({})",
                info.name, info.backend
            );
            Some(Arc::new(context))
        }
        Err(error) => {
            eprintln!("[v050_hdr_output_math] skipping GPU assertions: {error}");
            None
        }
    })
    .clone()
}

fn bt709_to_bt2020_ref(rgb: [f64; 3]) -> [f64; 3] {
    [
        0.6274039 * rgb[0] + 0.3292830 * rgb[1] + 0.0433131 * rgb[2],
        0.0690973 * rgb[0] + 0.9195404 * rgb[1] + 0.0113623 * rgb[2],
        0.0163914 * rgb[0] + 0.0880133 * rgb[1] + 0.8955953 * rgb[2],
    ]
}

fn pq_oetf_ref(nits: f64) -> f64 {
    let x = (nits / f64::from(PQ_MAX_LUMINANCE_NITS)).clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    let m1 = 2610.0 / 16384.0;
    let m2 = (2523.0 / 4096.0) * 128.0;
    let c1 = 3424.0 / 4096.0;
    let c2 = (2413.0 / 4096.0) * 32.0;
    let c3 = (2392.0 / 4096.0) * 32.0;
    let xm1 = x.powf(m1);
    ((c1 + c2 * xm1) / (1.0 + c3 * xm1)).powf(m2)
}

fn render_to_format(
    gpu: &Arc<WgpuGpuContext>,
    source: &dyn TilePixelSource,
    width: u32,
    height: u32,
    image_id: u64,
    effects: &RenderEffects,
    format: wgpu::TextureFormat,
) -> RawRenderedFrame {
    let mut session = ViewportRenderSession::new(
        Arc::clone(gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    );
    let scene = RenderScene {
        viewport_width: width,
        viewport_height: height,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: false,
        checkerboard_size_px: 8.0,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        pages: &[PageLayer {
            image_id,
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
    session
        .render_frame_to_format(&scene, effects, format)
        .unwrap_or_else(|error| panic!("render to {format:?} failed: {error}"))
}

fn decode_rgba16f(frame: &RawRenderedFrame, x: u32) -> [f32; 4] {
    assert_eq!(frame.format, wgpu::TextureFormat::Rgba16Float);
    assert_eq!(frame.bytes_per_pixel, 8);
    let start = (x as usize) * 8;
    let b = &frame.bytes[start..start + 8];
    [
        half_to_f32(u16::from_le_bytes([b[0], b[1]])),
        half_to_f32(u16::from_le_bytes([b[2], b[3]])),
        half_to_f32(u16::from_le_bytes([b[4], b[5]])),
        half_to_f32(u16::from_le_bytes([b[6], b[7]])),
    ]
}

fn decode_rgb10a2(frame: &RawRenderedFrame, x: u32) -> ([u16; 3], u8) {
    assert_eq!(frame.format, wgpu::TextureFormat::Rgb10a2Unorm);
    assert_eq!(frame.bytes_per_pixel, 4);
    let start = (x as usize) * 4;
    let word = u32::from_le_bytes([
        frame.bytes[start],
        frame.bytes[start + 1],
        frame.bytes[start + 2],
        frame.bytes[start + 3],
    ]);
    let r = (word & 0x3ff) as u16;
    let g = ((word >> 10) & 0x3ff) as u16;
    let b = ((word >> 20) & 0x3ff) as u16;
    let a = ((word >> 30) & 0x3) as u8;
    ([r, g, b], a)
}

fn decode_bgra8_as_rgb(frame: &RawRenderedFrame, x: u32) -> [u8; 4] {
    assert_eq!(frame.format, wgpu::TextureFormat::Bgra8Unorm);
    assert_eq!(frame.bytes_per_pixel, 4);
    let start = (x as usize) * 4;
    let px = &frame.bytes[start..start + 4];
    [px[2], px[1], px[0], px[3]]
}

fn hdr_source(pixels: &[[f32; 4]]) -> FlatRgba16FTileSource {
    let color = ColorInfo {
        is_hdr: true,
        ..ColorInfo::srgb()
    };
    FlatRgba16FTileSource::from_f32_pixels(pixels.len() as u32, 1, pixels, color)
}

#[test]
fn hdr10_pq_rgb10a2_maps_primaries_and_absolute_luminance_accurately() {
    let Some(gpu) = gpu() else {
        return;
    };
    let sdr_white_nits = 200.0_f32;
    let effects = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        display_headroom: 2.0,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits);

    let pixels = [
        [0.0, 0.0, 0.0, 1.0],       // 0 nits
        [1.0, 0.0, 0.0, 1.0],       // pure Rec.709 red @ 200 nits
        [0.0, 1.0, 0.0, 1.0],       // pure Rec.709 green @ 200 nits
        [0.0, 0.0, 1.0, 1.0],       // pure Rec.709 blue @ 200 nits
        [1.0, 1.0, 1.0, 1.0],       // equal-energy white @ 200 nits
        [1.015, 1.015, 1.015, 1.0], // BT.2408 diffuse white @ 203 nits
        [2.0, 2.0, 2.0, 1.0],       // 400 nits
        [5.0, 5.0, 5.0, 1.0],       // 1000 nits
        [20.0, 20.0, 20.0, 1.0],    // 4000 nits
        [50.0, 50.0, 50.0, 1.0],    // 10000 nits
        [100.0, 100.0, 100.0, 1.0], // >10000 nits clamped to 1.0
    ];
    let labels = [
        "0 nits",
        "red 200n",
        "green 200n",
        "blue 200n",
        "white 200n",
        "white 203n",
        "white 400n",
        "white 1000n",
        "white 4000n",
        "white 10000n",
        "white 20000n",
    ];
    let source = hdr_source(&pixels);

    let frame_pq10 = render_to_format(
        &gpu,
        &source,
        pixels.len() as u32,
        1,
        500,
        &effects,
        wgpu::TextureFormat::Rgb10a2Unorm,
    );
    let frame_pq_f16 = render_to_format(
        &gpu,
        &source,
        pixels.len() as u32,
        1,
        501,
        &effects,
        wgpu::TextureFormat::Rgba16Float,
    );

    for (x, (px, label)) in pixels.iter().zip(labels.iter()).enumerate() {
        let bt2020 = bt709_to_bt2020_ref([f64::from(px[0]), f64::from(px[1]), f64::from(px[2])]);
        let expected_pq = bt2020.map(|c| pq_oetf_ref(c * f64::from(sdr_white_nits)));
        let expected_code = expected_pq.map(|v| (v * 1023.0).round() as u16);

        let (got_code, got_a) = decode_rgb10a2(&frame_pq10, x as u32);
        let got_f16 = decode_rgba16f(&frame_pq_f16, x as u32);

        eprintln!(
            "[HDR10/PQ] {label:12} got10={got_code:?} exp10={expected_code:?} got_f16=[{:.5}, {:.5}, {:.5}] exp=[{:.5}, {:.5}, {:.5}]",
            got_f16[0], got_f16[1], got_f16[2], expected_pq[0], expected_pq[1], expected_pq[2]
        );

        assert_eq!(got_a, 3, "{label}: Rgb10a2Unorm alpha must be 1.0 (3/3)");
        assert!(
            (got_f16[3] - 1.0).abs() <= 1e-3,
            "{label}: Rgba16Float alpha must be 1.0"
        );
        for c in 0..3 {
            assert!(
                got_code[c].abs_diff(expected_code[c]) <= 1,
                "{label} ch{c}: Rgb10a2Unorm got {}, expected {} +/-1",
                got_code[c],
                expected_code[c]
            );
            assert!(
                (f64::from(got_f16[c]) - expected_pq[c]).abs() <= 1.5e-3,
                "{label} ch{c}: Rgba16Float PQ got {}, expected {}",
                got_f16[c],
                expected_pq[c]
            );
        }
    }

    // Verify display_headroom does not alter absolute ST.2084 PQ encoding.
    let headroom_1 = RenderEffects {
        display_headroom: 1.0,
        ..effects
    };
    let headroom_4 = RenderEffects {
        display_headroom: 4.0,
        ..effects
    };
    let f1 = render_to_format(
        &gpu,
        &source,
        pixels.len() as u32,
        1,
        502,
        &headroom_1,
        wgpu::TextureFormat::Rgb10a2Unorm,
    );
    let f4 = render_to_format(
        &gpu,
        &source,
        pixels.len() as u32,
        1,
        503,
        &headroom_4,
        wgpu::TextureFormat::Rgb10a2Unorm,
    );
    assert_eq!(
        f1.bytes, f4.bytes,
        "ST.2084 PQ absolute encoding must be invariant to display_headroom"
    );

    // Verify 80 nits (sdr_white_scale = 1.0) maps linear 1.0 -> PQ(80/10000) ~= 0.4859 (497/1023).
    let fx_80 = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        ..RenderEffects::default()
    };
    let white_80 = hdr_source(&[[1.0, 1.0, 1.0, 1.0]]);
    let frame_80 = render_to_format(
        &gpu,
        &white_80,
        1,
        1,
        504,
        &fx_80,
        wgpu::TextureFormat::Rgb10a2Unorm,
    );
    let (code_80, _) = decode_rgb10a2(&frame_80, 0);
    let exp_80 = (pq_oetf_ref(80.0) * 1023.0).round() as u16;
    assert!(
        code_80[0].abs_diff(exp_80) <= 1,
        "80 nits white expected code {exp_80}, got {code_80:?}"
    );
}

#[test]
fn scrgb_linear_rgba16f_preserves_unclipped_hdr_highlights_and_scales_by_sdr_white() {
    let Some(gpu) = gpu() else {
        return;
    };
    let sdr_white_nits = 200.0_f32;
    let scale = sdr_white_nits / 80.0; // 2.5
    let effects = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits);

    let pixels = [
        [-0.25, 0.0, 0.0, 1.0],           // negative clamped to 0.0
        [1.0, 0.0, 0.0, 1.0],             // pure red -> (2.5, 0, 0)
        [0.0, 1.0, 0.0, 1.0],             // pure green -> (0, 2.5, 0)
        [0.0, 0.0, 1.0, 1.0],             // pure blue -> (0, 0, 2.5)
        [1.0, 1.0, 1.0, 1.0],             // 200 nits -> 2.5
        [2.0, 2.0, 2.0, 1.0],             // 400 nits -> 5.0
        [5.0, 5.0, 5.0, 1.0],             // 1000 nits -> 12.5
        [50.0, 50.0, 50.0, 1.0],          // 10000 nits -> 125.0
        [50000.0, 50000.0, 50000.0, 1.0], // overflows f16 after *2.5 -> clamped to 65504.0
    ];
    let source = hdr_source(&pixels);
    let frame = render_to_format(
        &gpu,
        &source,
        pixels.len() as u32,
        1,
        600,
        &effects,
        wgpu::TextureFormat::Rgba16Float,
    );

    let expected: [[f32; 3]; 9] = [
        [0.0, 0.0, 0.0],
        [scale, 0.0, 0.0],
        [0.0, scale, 0.0],
        [0.0, 0.0, scale],
        [2.5, 2.5, 2.5],
        [5.0, 5.0, 5.0],
        [12.5, 12.5, 12.5],
        [125.0, 125.0, 125.0],
        [F16_MAX_FINITE, F16_MAX_FINITE, F16_MAX_FINITE],
    ];
    for (x, exp) in expected.iter().enumerate() {
        let got = decode_rgba16f(&frame, x as u32);
        eprintln!(
            "[scRGB] x={x} got=[{:.4}, {:.4}, {:.4}, {:.2}] exp={exp:?}",
            got[0], got[1], got[2], got[3]
        );
        assert!((got[3] - 1.0).abs() <= 1e-3, "x={x}: alpha must be 1.0");
        for c in 0..3 {
            assert!(
                got[c].is_finite(),
                "x={x} ch{c}: scRGB output must stay finite (got {})",
                got[c]
            );
            let tol = (exp[c] * 2e-3).max(1e-3);
            assert!(
                (got[c] - exp[c]).abs() <= tol,
                "x={x} ch{c}: scRGB got {}, expected {} +/-{tol}",
                got[c],
                exp[c]
            );
        }
    }

    // Verify default 80 nits (sdr_white_scale = 1.0) maps linear 1.0 -> 1.0 exactly.
    let fx_80 = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        ..RenderEffects::default()
    };
    let white_80 = hdr_source(&[[1.0, 1.0, 1.0, 1.0]]);
    let frame_80 = render_to_format(
        &gpu,
        &white_80,
        1,
        1,
        601,
        &fx_80,
        wgpu::TextureFormat::Rgba16Float,
    );
    let got_80 = decode_rgba16f(&frame_80, 0);
    for (c, &val) in got_80.iter().take(3).enumerate() {
        assert!(
            (val - 1.0).abs() <= 1e-3,
            "80 nits scRGB ch{c}: expected 1.0, got {val}"
        );
    }
}

#[test]
fn sdr_srgb_bgra8_stays_unchanged_and_switching_target_formats_rebuilds_cleanly() {
    let Some(gpu) = gpu() else {
        return;
    };
    let pixels = [
        [1.0, 0.0, 0.0, 1.0], // red
        [0.0, 1.0, 0.0, 1.0], // green
        [1.0, 1.0, 1.0, 1.0], // 200 nits ref (1.0)
        [2.0, 2.0, 2.0, 1.0], // 400 nits ref (2.0)
        [5.0, 5.0, 5.0, 1.0], // 1000 nits ref (5.0)
    ];
    let source = hdr_source(&pixels);

    let mut session = ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    );
    let scene = RenderScene {
        viewport_width: pixels.len() as u32,
        viewport_height: 1,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: false,
        checkerboard_size_px: 8.0,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        pages: &[PageLayer {
            image_id: 700,
            image_width: pixels.len() as u32,
            image_height: 1,
            target_rect: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: pixels.len() as f32,
                height: 1.0,
            },
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            transform: ImageTransform::new(),
            source: &source,
        }],
    };

    let sdr_fx = RenderEffects {
        tone_map_operator: ToneMapOperator::Bt2408,
        display_headroom: 4.0,
        sdr_white_scale: 2.5,
        ..RenderEffects::default()
    };
    let sdr_a = session
        .render_frame_to_format(&scene, &sdr_fx, wgpu::TextureFormat::Bgra8Unorm)
        .expect("initial Bgra8Unorm render");

    // Bounce through Rgba16Float and Rgb10a2Unorm on the same session.
    let scrgb_fx = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        ..sdr_fx
    };
    let _f16 = session
        .render_frame_to_format(&scene, &scrgb_fx, wgpu::TextureFormat::Rgba16Float)
        .expect("Rgba16Float render");
    let pq_fx = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        ..sdr_fx
    };
    let _pq = session
        .render_frame_to_format(&scene, &pq_fx, wgpu::TextureFormat::Rgb10a2Unorm)
        .expect("Rgb10a2Unorm render");

    // Switching back to standard render_frame_with_effects must match bit-for-bit.
    let sdr_b = session
        .render_frame_with_effects(&scene, &sdr_fx)
        .expect("rebuilt Bgra8Unorm render");
    assert_eq!(sdr_a.bytes, sdr_b.bgra8);

    let expected_bt2408 = [
        [234u8, 0, 0],
        [0, 234, 0],
        [234, 234, 234],
        [250, 250, 250],
        [255, 255, 255],
    ];
    for (x, exp) in expected_bt2408.iter().enumerate() {
        let got = decode_bgra8_as_rgb(&sdr_a, x as u32);
        eprintln!("[SdrSrgb BT.2408] x={x} got={got:?} exp={exp:?}");
        for c in 0..3 {
            assert!(
                got[c].abs_diff(exp[c]) <= 2,
                "SdrSrgb x={x} ch{c}: got {}, expected {} +/-2",
                got[c],
                exp[c]
            );
        }
        assert_eq!(got[3], 255);
    }
}
