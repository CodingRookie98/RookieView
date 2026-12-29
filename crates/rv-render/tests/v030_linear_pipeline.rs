// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 T-3 offscreen GPU contracts for the linear-light pipeline:
//! Rgba8Unorm/Rgba16Float tiles + exact cache accounting, identity SDR fast path,
//! spatial filters, linear adjustments, HDR tone mapping and OutputColorSpace seam.

use std::sync::{Arc, OnceLock};

use rv_core::{
    ColorEffect, ColorInfo, ImageAdjustments, ImageFilterKind, ImageTransform, ResampleFilterKind,
    ToneMapOperator,
};
use rv_render::{
    FlatRgba16FTileSource, FlatRgbaTileSource, OutputColorSpace, PageLayer, RenderBudget,
    RenderEffects, RenderScene, RenderedFrame, TileCacheStats, TileKey, TilePixelFormat,
    TilePixelSource, TileRect, ViewportRect, ViewportRenderSession, WgpuGpuContext,
};

fn gpu() -> Option<Arc<WgpuGpuContext>> {
    static GPU: OnceLock<Option<Arc<WgpuGpuContext>>> = OnceLock::new();
    GPU.get_or_init(|| match WgpuGpuContext::new() {
        Ok(context) => {
            let info = context.adapter_info();
            eprintln!(
                "[v030_linear_pipeline] offscreen GPU adapter: {} ({})",
                info.name, info.backend
            );
            Some(Arc::new(context))
        }
        Err(error) => {
            eprintln!(
                "[v030_linear_pipeline] skipping GPU assertions: no local wgpu adapter ({error})"
            );
            None
        }
    })
    .clone()
}

#[expect(
    clippy::too_many_arguments,
    reason = "test render helper forwards viewport, source, filter and budget settings"
)]
fn render_frame_with(
    gpu: &Arc<WgpuGpuContext>,
    source: &dyn TilePixelSource,
    width: u32,
    height: u32,
    image_id: u64,
    filter: ResampleFilterKind,
    effects: &RenderEffects,
    tile_size: u32,
    cache_bytes: usize,
) -> (RenderedFrame, TileCacheStats) {
    let mut session = ViewportRenderSession::new(
        Arc::clone(gpu),
        RenderBudget {
            tile_size_px: tile_size,
            gpu_cache_bytes: cache_bytes,
        },
    );
    let scene = RenderScene {
        viewport_width: width,
        viewport_height: height,
        filter,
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
    let frame = session
        .render_frame_with_effects(&scene, effects)
        .unwrap_or_else(|error| panic!("offscreen frame render failed: {error}"));
    (frame, session.cache_stats())
}

fn render_effect(
    gpu: &Arc<WgpuGpuContext>,
    source: &dyn TilePixelSource,
    width: u32,
    height: u32,
    image_id: u64,
    effects: &RenderEffects,
) -> RenderedFrame {
    render_frame_with(
        gpu,
        source,
        width,
        height,
        image_id,
        ResampleFilterKind::Bilinear,
        effects,
        512,
        8 * 1024 * 1024,
    )
    .0
}

fn rgb_at(frame: &RenderedFrame, x: u32, y: u32) -> [u8; 4] {
    let index = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
    let px = &frame.bgra8[index..index + 4];
    [px[2], px[1], px[0], px[3]]
}

fn assert_rgb_close(
    frame: &RenderedFrame,
    x: u32,
    y: u32,
    expected: [u8; 3],
    tolerance: u8,
    label: &str,
) {
    let got = rgb_at(frame, x, y);
    for channel in 0..3 {
        assert!(
            got[channel].abs_diff(expected[channel]) <= tolerance,
            "{label}: pixel ({x},{y}) got RGB {:?}, expected {expected:?} +/-{tolerance} (BGRA {:?})",
            [got[0], got[1], got[2]],
            &frame.bgra8[..4.min(frame.bgra8.len())]
        );
    }
    assert_eq!(got[3], 255, "{label}: alpha must stay opaque");
}

fn linear_rgba_source(pixels: &[[f32; 4]], is_hdr: bool) -> FlatRgba16FTileSource {
    let color = ColorInfo {
        is_hdr,
        ..ColorInfo::srgb()
    };
    FlatRgba16FTileSource::from_f32_pixels(pixels.len() as u32, 1, pixels, color)
}

fn adjust_effects(adjustments: ImageAdjustments) -> RenderEffects {
    RenderEffects {
        adjustments,
        ..RenderEffects::default()
    }
}

fn tone_effects(operator: ToneMapOperator, exposure_ev: f32) -> RenderEffects {
    RenderEffects {
        tone_map_operator: operator,
        adjustments: ImageAdjustments {
            exposure_ev,
            ..ImageAdjustments::default()
        },
        ..RenderEffects::default()
    }
}

#[test]
fn rgba8_and_rgba16f_tile_formats_use_exact_four_and_eight_byte_cache_accounting() {
    let rect = TileRect {
        key: TileKey {
            image_id: 1,
            level: 0,
            col: 0,
            row: 0,
        },
        x: 0,
        y: 0,
        width: 64,
        height: 32,
    };
    assert_eq!(TilePixelFormat::Rgba8Unorm.bytes_per_pixel(), 4);
    assert_eq!(TilePixelFormat::Rgba16Float.bytes_per_pixel(), 8);
    assert_eq!(
        rect.byte_len_for_format(TilePixelFormat::Rgba8Unorm),
        64 * 32 * 4
    );
    assert_eq!(
        rect.byte_len_for_format(TilePixelFormat::Rgba16Float),
        64 * 32 * 8
    );

    let Some(gpu) = gpu() else {
        return;
    };
    // Two 8x8 tiles cover the 16x8 image at tile_size=8.
    let rgba8_source = FlatRgbaTileSource {
        width: 16,
        height: 8,
        rgba8: [255u8, 0, 0, 255].repeat(16 * 8),
    };
    let (frame8, stats8) = render_frame_with(
        &gpu,
        &rgba8_source,
        16,
        8,
        10,
        ResampleFilterKind::Bilinear,
        &RenderEffects::default(),
        8,
        8 * 1024 * 1024,
    );
    assert_eq!(frame8.tiles_drawn, 2);
    assert_eq!(stats8.resident_tiles, 2);
    assert_eq!(
        stats8.resident_bytes,
        16 * 8 * 4,
        "Rgba8Unorm tiles account 4 B/px"
    );
    assert_eq!(rgb_at(&frame8, 0, 0), [255, 0, 0, 255]);

    let hdr_pixels: Vec<[f32; 4]> = vec![[0.5, 0.5, 0.5, 1.0]; 16 * 8];
    let rgba16f_source =
        FlatRgba16FTileSource::from_f32_pixels(16, 8, &hdr_pixels, ColorInfo::srgb());
    let (frame16, stats16) = render_frame_with(
        &gpu,
        &rgba16f_source,
        16,
        8,
        11,
        ResampleFilterKind::Bilinear,
        &RenderEffects::default(),
        8,
        8 * 1024 * 1024,
    );
    assert_eq!(frame16.tiles_drawn, 2);
    assert_eq!(stats16.resident_tiles, 2);
    assert_eq!(
        stats16.resident_bytes,
        16 * 8 * 8,
        "Rgba16Float tiles account 8 B/px"
    );
    // Linear 0.5 through exact sRGB OETF is ~188, proving the float tile was uploaded/sampled.
    assert_rgb_close(
        &frame16,
        3,
        3,
        [188, 188, 188],
        2,
        "Rgba16Float linear->sRGB output",
    );

    // Budget = 512 bytes = exactly two RGBA8 tiles but only one RGBA16F tile.
    let (_, tight8) = render_frame_with(
        &gpu,
        &rgba8_source,
        16,
        8,
        12,
        ResampleFilterKind::Bilinear,
        &RenderEffects::default(),
        8,
        512,
    );
    assert_eq!(tight8.resident_tiles, 2);
    assert_eq!(tight8.resident_bytes, 512);
    assert_eq!(tight8.evictions, 0);

    let (_, tight16) = render_frame_with(
        &gpu,
        &rgba16f_source,
        16,
        8,
        13,
        ResampleFilterKind::Bilinear,
        &RenderEffects::default(),
        8,
        512,
    );
    assert_eq!(
        tight16.resident_tiles, 1,
        "second 512-byte RGBA16F tile must evict the first"
    );
    assert_eq!(tight16.resident_bytes, 512);
    assert_eq!(tight16.evictions, 1);
}

#[test]
fn identity_sdr_fast_path_matches_legacy_rgba8_output_byte_for_byte() {
    let Some(gpu) = gpu() else {
        return;
    };
    let source = FlatRgbaTileSource {
        width: 2,
        height: 1,
        rgba8: vec![10, 128, 240, 255, 255, 128, 0, 255],
    };
    let mut session = ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    );
    let scene = RenderScene {
        viewport_width: 2,
        viewport_height: 1,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: false,
        checkerboard_size_px: 8.0,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        pages: &[PageLayer {
            image_id: 1,
            image_width: 2,
            image_height: 1,
            target_rect: ViewportRect {
                x: 0.0,
                y: 0.0,
                width: 2.0,
                height: 1.0,
            },
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            transform: ImageTransform::new(),
            source: &source,
        }],
    };
    let baseline = session.render_frame(&scene).expect("default render_frame");
    let explicit = session
        .render_frame_with_effects(&scene, &RenderEffects::default())
        .expect("explicit default effects");
    assert_eq!(baseline, explicit);
    // Legacy v0.2.3 raw path: RGBA8 [10,128,240,255] read back as BGRA8 [240,128,10,255].
    assert_eq!(
        &baseline.bgra8[0..8],
        &[240, 128, 10, 255, 0, 128, 255, 255]
    );
    assert_eq!(rgb_at(&baseline, 0, 0), [10, 128, 240, 255]);
    assert_eq!(rgb_at(&baseline, 1, 0), [255, 128, 0, 255]);
}

#[test]
fn linear_adjustments_produce_expected_pixel_values() {
    let Some(gpu) = gpu() else {
        return;
    };
    let base_pixel = [[0.25f32, 0.5, 0.75, 1.0]];
    let source = linear_rgba_source(&base_pixel, false);
    let cases = [
        (
            "Invert",
            ImageAdjustments {
                invert: true,
                ..ImageAdjustments::default()
            },
            [225u8, 188, 137],
        ),
        (
            "Grayscale",
            ImageAdjustments {
                color_effect: ColorEffect::Grayscale,
                ..ImageAdjustments::default()
            },
            [181, 181, 181],
        ),
        (
            "Sepia",
            ImageAdjustments {
                color_effect: ColorEffect::Sepia,
                ..ImageAdjustments::default()
            },
            [207, 197, 176],
        ),
        (
            "Brightness +25",
            ImageAdjustments {
                brightness: 25.0,
                ..ImageAdjustments::default()
            },
            [188, 225, 255],
        ),
        (
            "Contrast +50",
            ImageAdjustments {
                contrast: 50.0,
                ..ImageAdjustments::default()
            },
            [99, 188, 240],
        ),
        (
            "Gamma 2.2",
            ImageAdjustments {
                gamma: 2.2,
                ..ImageAdjustments::default()
            },
            [193, 222, 241],
        ),
        (
            "Exposure +1 EV",
            ImageAdjustments {
                exposure_ev: 1.0,
                ..ImageAdjustments::default()
            },
            [188, 255, 255],
        ),
    ];
    for (index, (label, adjustments, expected)) in cases.into_iter().enumerate() {
        let effects = adjust_effects(adjustments);
        let frame = render_effect(&gpu, &source, 1, 1, 100 + index as u64, &effects);
        assert_rgb_close(&frame, 0, 0, expected, 2, label);
    }

    let saturated_red = linear_rgba_source(&[[0.8f32, 0.2, 0.2, 1.0]], false);
    let plus50 = render_effect(
        &gpu,
        &saturated_red,
        1,
        1,
        150,
        &adjust_effects(ImageAdjustments {
            saturation: 50.0,
            ..ImageAdjustments::default()
        }),
    );
    assert_rgb_close(
        &plus50,
        0,
        0,
        [255, 103, 103],
        2,
        "Saturation +50 on linear red",
    );
    let minus100 = render_effect(
        &gpu,
        &saturated_red,
        1,
        1,
        151,
        &adjust_effects(ImageAdjustments {
            saturation: -100.0,
            ..ImageAdjustments::default()
        }),
    );
    assert_rgb_close(
        &minus100,
        0,
        0,
        [155, 155, 155],
        2,
        "Saturation -100 yields Rec.709 luma",
    );

    // Rgba8 input proves the exact sRGB EOTF runs before adjustments and OETF after.
    let rgba8_source = FlatRgbaTileSource {
        width: 1,
        height: 1,
        rgba8: vec![255, 128, 0, 255],
    };
    let inverted = render_effect(
        &gpu,
        &rgba8_source,
        1,
        1,
        160,
        &adjust_effects(ImageAdjustments {
            invert: true,
            ..ImageAdjustments::default()
        }),
    );
    assert_rgb_close(&inverted, 0, 0, [0, 229, 255], 2, "Rgba8 linear invert");
}

#[test]
fn soften_and_soften_sharpen_filters_produce_expected_pixel_values() {
    let Some(gpu) = gpu() else {
        return;
    };
    let mut pixels = vec![[0.0f32, 0.0, 0.0, 1.0]; 9];
    pixels[4] = [0.8, 0.8, 0.8, 1.0];
    let source = FlatRgba16FTileSource::from_f32_pixels(3, 3, &pixels, ColorInfo::srgb());

    let soften = render_effect(
        &gpu,
        &source,
        3,
        3,
        200,
        &RenderEffects {
            image_filter: ImageFilterKind::Soften,
            ..RenderEffects::default()
        },
    );
    assert_rgb_close(
        &soften,
        1,
        1,
        [124, 124, 124],
        2,
        "Soften center (4/16 impulse)",
    );
    assert_rgb_close(
        &soften,
        1,
        0,
        [89, 89, 89],
        2,
        "Soften edge neighbor (2/16 impulse)",
    );
    assert_rgb_close(
        &soften,
        0,
        0,
        [63, 63, 63],
        2,
        "Soften corner (1/16 impulse)",
    );

    let sharpen = render_effect(
        &gpu,
        &source,
        3,
        3,
        201,
        &RenderEffects {
            image_filter: ImageFilterKind::SoftenAndSharpen,
            ..RenderEffects::default()
        },
    );
    assert_rgb_close(
        &sharpen,
        1,
        1,
        [135, 135, 135],
        2,
        "SoftenAndSharpen center unsharp mask",
    );
    assert_rgb_close(
        &sharpen,
        1,
        0,
        [94, 94, 94],
        2,
        "SoftenAndSharpen edge neighbor",
    );
    assert_rgb_close(&sharpen, 0, 0, [63, 63, 63], 2, "SoftenAndSharpen corner");
    assert!(
        rgb_at(&sharpen, 1, 1)[0] > rgb_at(&soften, 1, 1)[0],
        "unsharp mask must increase peak contrast over Soften"
    );

    // A flat field is a fixed point of both soften and soften+sharpen.
    let flat = FlatRgba16FTileSource::from_f32_pixels(
        3,
        3,
        &[[0.5f32, 0.5, 0.5, 1.0]; 9],
        ColorInfo::srgb(),
    );
    let flat_sharp = render_effect(
        &gpu,
        &flat,
        3,
        3,
        202,
        &RenderEffects {
            image_filter: ImageFilterKind::SoftenAndSharpen,
            ..RenderEffects::default()
        },
    );
    assert_rgb_close(
        &flat_sharp,
        1,
        1,
        [188, 188, 188],
        2,
        "flat field unchanged by sharpen",
    );
}

#[test]
fn hdr_rgba16float_tone_mapping_retains_smooth_highlight_gradation() {
    let Some(gpu) = gpu() else {
        return;
    };
    let values = [1.0f32, 1.25, 1.5, 2.0, 4.0];
    let pixels: Vec<[f32; 4]> = values
        .iter()
        .map(|&value| [value, value, value, 1.0])
        .collect();
    let source = linear_rgba_source(&pixels, true);

    let bt2408 = render_effect(
        &gpu,
        &source,
        5,
        1,
        300,
        &tone_effects(ToneMapOperator::Bt2408, 0.0),
    );
    let bt_expected = [234u8, 240, 244, 250, 255];
    let mut previous = 0u8;
    for (x, expected) in bt_expected.into_iter().enumerate() {
        assert_rgb_close(
            &bt2408,
            x as u32,
            0,
            [expected; 3],
            2,
            "BT.2408 HDR gradation",
        );
        let current = rgb_at(&bt2408, x as u32, 0)[0];
        assert!(
            current > previous,
            "BT.2408 must keep >1.0 highlights monotonic, x={x}"
        );
        previous = current;
    }
    assert_eq!(previous, 255, "4.0 linear rolls smoothly to SDR peak");

    let reinhard = render_effect(
        &gpu,
        &source,
        5,
        1,
        301,
        &tone_effects(ToneMapOperator::Reinhard, 0.0),
    );
    let rh_expected = [188u8, 197, 203, 213, 231];
    let mut previous = 0u8;
    for (x, expected) in rh_expected.into_iter().enumerate() {
        assert_rgb_close(
            &reinhard,
            x as u32,
            0,
            [expected; 3],
            2,
            "Reinhard HDR gradation",
        );
        let current = rgb_at(&reinhard, x as u32, 0)[0];
        assert!(
            current > previous,
            "Reinhard must keep >1.0 highlights monotonic, x={x}"
        );
        previous = current;
    }
    assert!(previous < 255, "Reinhard compresses 4.0 below hard clip");

    let clip = render_effect(
        &gpu,
        &source,
        5,
        1,
        302,
        &tone_effects(ToneMapOperator::Clip, 0.0),
    );
    for x in 0..5 {
        assert_rgb_close(&clip, x as u32, 0, [255; 3], 1, "Clip clamps to 1.0");
    }

    let bt_underexposed = render_effect(
        &gpu,
        &source,
        5,
        1,
        303,
        &tone_effects(ToneMapOperator::Bt2408, -1.0),
    );
    for (x, expected) in [188u8, 207, 225, 234, 250].into_iter().enumerate() {
        assert_rgb_close(
            &bt_underexposed,
            x as u32,
            0,
            [expected; 3],
            2,
            "BT.2408 exposure -1 EV",
        );
    }
    let rh_overexposed = render_effect(
        &gpu,
        &source,
        5,
        1,
        304,
        &tone_effects(ToneMapOperator::Reinhard, 1.0),
    );
    for (x, expected) in [213u8, 220, 225, 231, 242].into_iter().enumerate() {
        assert_rgb_close(
            &rh_overexposed,
            x as u32,
            0,
            [expected; 3],
            2,
            "Reinhard exposure +1 EV",
        );
    }

    // Bicubic/Lanczos3 removed their 1.0 upper clamp: a 1x1 HDR tile of linear 2.0 keeps its
    // highlight through the kernel and tone-maps like 2.0 (250), not like clamped 1.0 (234).
    let single_hdr = linear_rgba_source(&[[2.0f32, 2.0, 2.0, 1.0]], true);
    for (index, filter) in [
        ResampleFilterKind::Bilinear,
        ResampleFilterKind::Bicubic,
        ResampleFilterKind::Lanczos3,
    ]
    .into_iter()
    .enumerate()
    {
        let (frame, _) = render_frame_with(
            &gpu,
            &single_hdr,
            1,
            1,
            310 + index as u64,
            filter,
            &tone_effects(ToneMapOperator::Bt2408, 0.0),
            512,
            8 * 1024 * 1024,
        );
        assert_rgb_close(
            &frame,
            0,
            0,
            [250, 250, 250],
            2,
            "HDR >1.0 highlight through resampler must not be clamped to 1.0",
        );
    }
}

#[test]
fn output_color_space_seam_reserves_modes_and_wires_linear_and_hdr_fields() {
    assert_eq!(
        OutputColorSpace::ALL,
        [
            OutputColorSpace::SdrSrgb,
            OutputColorSpace::Hdr10Pq,
            OutputColorSpace::ScRgbLinear
        ]
    );
    assert_eq!(OutputColorSpace::SdrSrgb.code(), 0);
    assert_eq!(OutputColorSpace::Hdr10Pq.code(), 1);
    assert_eq!(OutputColorSpace::ScRgbLinear.code(), 2);

    let Some(gpu) = gpu() else {
        return;
    };
    let source = linear_rgba_source(&[[0.25f32, 0.5, 0.75, 1.0]], false);
    let sdr = render_effect(&gpu, &source, 1, 1, 400, &RenderEffects::default());
    assert_rgb_close(&sdr, 0, 0, [137, 188, 225], 2, "SdrSrgb default output");

    let scrgb = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        sdr_white_scale: 2.0,
        ..RenderEffects::default()
    };
    let linear_frame = render_effect(&gpu, &source, 1, 1, 401, &scrgb);
    assert_rgb_close(
        &linear_frame,
        0,
        0,
        [128, 255, 255],
        2,
        "ScRgbLinear seam outputs scaled linear values (sdr_white_scale=2.0)",
    );
    assert_ne!(linear_frame.bgra8, sdr.bgra8);

    let pq_headroom_1 = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        display_headroom: 1.0,
        sdr_white_scale: 1.0, // 80 nits (scRGB reference white)
        ..RenderEffects::default()
    };
    let pq_headroom_4 = RenderEffects {
        display_headroom: 4.0,
        ..pq_headroom_1
    };
    let frame_a = render_effect(&gpu, &source, 1, 1, 402, &pq_headroom_1);
    let frame_b = render_effect(&gpu, &source, 1, 1, 403, &pq_headroom_4);
    assert_eq!(
        frame_a.bgra8, frame_b.bgra8,
        "ST.2084 Hdr10Pq encodes absolute luminance and must not divide by display_headroom"
    );
    let pq_200_nits = RenderEffects {
        sdr_white_scale: 2.5, // 200 nits / 80 nits
        ..pq_headroom_4
    };
    let frame_c = render_effect(&gpu, &source, 1, 1, 404, &pq_200_nits);
    assert_ne!(
        frame_c.bgra8, frame_b.bgra8,
        "sdr_white_scale must scale absolute luminance in the Hdr10Pq uniform path"
    );
    // White 1.0 at sdr_white_nits = 200.0 -> BT.2020 (1,1,1) -> PQ(200/10000) = 0.579133 -> ~148/255.
    let white_src = linear_rgba_source(&[[1.0f32, 1.0, 1.0, 1.0]], true);
    let white_pq_200 = render_effect(&gpu, &white_src, 1, 1, 406, &pq_200_nits);
    assert_rgb_close(
        &white_pq_200,
        0,
        0,
        [148, 148, 148],
        1,
        "Hdr10Pq white 1.0 at 200 nits (PQ(200/10000) ~= 0.5791)",
    );

    // The active SdrSrgb path must ignore the reserved v0.3.1 HDR fields (fast path intact).
    let ignored = RenderEffects {
        display_headroom: 4.0,
        sdr_white_scale: 2.0,
        ..RenderEffects::default()
    };
    let same_sdr = render_effect(&gpu, &source, 1, 1, 405, &ignored);
    assert_eq!(same_sdr.bgra8, sdr.bgra8);
}
