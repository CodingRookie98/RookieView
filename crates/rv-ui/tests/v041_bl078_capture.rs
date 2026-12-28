// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.1 BL-078 contracts: streaming row-strip CPU capture, bit-exact equivalence,
//! explicit memory-budget guard, multi-megapixel streaming regression, and async offload.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rv_core::{
    ColorEffect, ColorInfo, ColorManagementMode, DecodedImage, FormatKind, ImageAdjustments,
    ImageError, ImageErrorKind, ImageFilterKind, ImageTransform, LoadId, PixelBuffer, ReadingMode,
    ResampleFilterKind, ToneMapOperator, half_to_f32,
};
use rv_ui::capture::{
    CapturedRgba8, MAX_CAPTURE_PIXELS, MAX_CAPTURE_RGBA8_BYTES, MAX_FILTER_RING_BYTES,
    MAX_FILTER_RING_ROWS, bgra_frame_to_rgba8, capture_filter_ring_rows, capture_primary_frame,
    capture_primary_gpu_surface_frame, compose_visible_cpu, process_decoded_to_rgba8,
    render_primary_cpu_rgba8, validate_capture_budget, validate_filter_ring_budget,
};
use rv_ui::presenter::{
    GpuiFramePresenter, SurfaceFrame, SurfaceRenderEffects, SurfaceRenderRequest,
    ViewportSurfaceProvider,
};

fn no_color(
    _pixels: &mut [u8],
    _color: &ColorInfo,
    _mode: ColorManagementMode,
    _monitor: Option<&[u8]>,
) {
}

fn identity_transform(
    _t: ImageTransform,
    w: u32,
    h: u32,
    rgba: &[u8],
) -> Result<(u32, u32, Vec<u8>), ImageError> {
    Ok((w, h, rgba.to_vec()))
}

fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = bits & 0x007f_ffff;
    if exp <= 0 {
        sign
    } else if exp >= 31 {
        sign | 0x7c00
    } else {
        sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
    }
}

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

fn make_pattern_rgba8(width: u32, height: u32) -> DecodedImage {
    let mut bytes = Vec::with_capacity((width as usize) * (height as usize) * 4);
    for y in 0..height {
        for x in 0..width {
            let h = hash_u32(x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263));
            bytes.push((h & 0xff) as u8);
            bytes.push(((h >> 8) & 0xff) as u8);
            bytes.push(((h >> 16) & 0xff) as u8);
            bytes.push(((h >> 24) & 0xff) as u8);
        }
    }
    DecodedImage {
        width,
        height,
        pixels: PixelBuffer::Rgba8(bytes),
        format: FormatKind::Png,
        color: ColorInfo::srgb(),
    }
}

fn make_pattern_rgba16f(width: u32, height: u32, is_hdr: bool) -> DecodedImage {
    let mut words = Vec::with_capacity((width as usize) * (height as usize) * 4);
    for y in 0..height {
        for x in 0..width {
            let h = hash_u32(x.wrapping_mul(2_246_822_519) ^ y.wrapping_mul(3_266_489_917));
            let scale = if is_hdr { 3.5_f32 } else { 1.0_f32 };
            let r = ((h & 0xff) as f32 / 255.0) * scale;
            let g = (((h >> 8) & 0xff) as f32 / 255.0) * scale;
            let b = (((h >> 16) & 0xff) as f32 / 255.0) * scale;
            let a = ((h >> 24) & 0xff) as f32 / 255.0;
            words.push(f32_to_f16_bits(r));
            words.push(f32_to_f16_bits(g));
            words.push(f32_to_f16_bits(b));
            words.push(f32_to_f16_bits(a));
        }
    }
    let mut color = ColorInfo::srgb();
    color.is_hdr = is_hdr;
    DecodedImage {
        width,
        height,
        pixels: PixelBuffer::Rgba16F(words),
        format: FormatKind::Exr,
        color,
    }
}

// Independent full-buffer reference implementation matching pre-BL-078 math.
fn ref_srgb_to_linear(channel: f32) -> f32 {
    let x = channel.max(0.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn ref_srgb_oetf(channel: f32) -> f32 {
    let x = channel.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn ref_bt2408(channel: f32) -> f32 {
    let value = channel.max(0.0);
    if value <= 0.75 {
        value
    } else {
        0.75 + 0.25 * (1.0 - (-(value - 0.75) / 0.75).exp())
    }
}

fn ref_tone_map(rgb: [f32; 3], operator: ToneMapOperator) -> [f32; 3] {
    match operator {
        ToneMapOperator::Reinhard => rgb.map(|c| {
            let v = c.max(0.0);
            v / (1.0 + v)
        }),
        ToneMapOperator::Clip => rgb.map(|c| c.clamp(0.0, 1.0)),
        ToneMapOperator::Bt2408 => rgb.map(ref_bt2408),
    }
}

fn ref_adjustments(rgb: [f32; 3], adjustments: ImageAdjustments) -> [f32; 3] {
    let brightness = adjustments.brightness / 100.0;
    let contrast = adjustments.contrast / 100.0;
    let saturation = adjustments.saturation / 100.0;
    let gamma = adjustments.gamma.max(0.2);
    let mut out = rgb.map(|v| v.max(0.0) + brightness);
    out = out.map(|v| (v - 0.5) * (1.0 + contrast) + 0.5);
    let luma = 0.2126 * out[0].max(0.0) + 0.7152 * out[1].max(0.0) + 0.0722 * out[2].max(0.0);
    let sat_factor = 1.0 + saturation;
    out = out.map(|v| luma + (v - luma) * sat_factor);
    out = out.map(|v| v.max(0.0).powf(1.0 / gamma));
    if adjustments.invert {
        out = out.map(|v| 1.0 - v);
    }
    match adjustments.color_effect {
        ColorEffect::Normal => {}
        ColorEffect::Grayscale => {
            let y = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
            out = [y, y, y];
        }
        ColorEffect::Sepia => {
            let [r, g, b] = out;
            out = [
                0.393 * r + 0.769 * g + 0.189 * b,
                0.349 * r + 0.686 * g + 0.168 * b,
                0.272 * r + 0.534 * g + 0.131 * b,
            ];
        }
    }
    out
}

fn ref_quantize(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn reference_full_buffer_process(image: &DecodedImage, effects: &SurfaceRenderEffects) -> Vec<u8> {
    let identity = effects.image_filter == ImageFilterKind::None
        && effects.adjustments.is_identity()
        && !image.color.is_hdr;
    if identity && let Some(bytes) = image.as_rgba8() {
        return bytes.to_vec();
    }
    let width = image.width as usize;
    let height = image.height as usize;
    let (is_float, mut pixels): (bool, Vec<[f32; 4]>) = match &image.pixels {
        PixelBuffer::Rgba8(bytes) => (
            false,
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    [
                        f32::from(p[0]) / 255.0,
                        f32::from(p[1]) / 255.0,
                        f32::from(p[2]) / 255.0,
                        f32::from(p[3]) / 255.0,
                    ]
                })
                .collect(),
        ),
        PixelBuffer::Rgba16F(words) => (
            true,
            words
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    [
                        half_to_f32(p[0]),
                        half_to_f32(p[1]),
                        half_to_f32(p[2]),
                        half_to_f32(p[3]),
                    ]
                })
                .collect(),
        ),
    };
    if effects.image_filter != ImageFilterKind::None {
        let max_x = width as i32 - 1;
        let max_y = height as i32 - 1;
        let sample = |x: i32, y: i32| -> [f32; 4] {
            pixels[y.clamp(0, max_y) as usize * width + x.clamp(0, max_x) as usize]
        };
        let binomial = [1.0_f32, 4.0, 6.0, 4.0, 1.0];
        let mut filtered = vec![[0.0_f32; 4]; pixels.len()];
        for y in 0..height {
            for x in 0..width {
                let center = pixels[y * width + x];
                let mut soft = [0.0_f32; 3];
                for dy in -1_i32..=1 {
                    for dx in -1_i32..=1 {
                        let w = match (dx.abs(), dy.abs()) {
                            (0, 0) => 4.0,
                            (1, 0) | (0, 1) => 2.0,
                            _ => 1.0,
                        };
                        let n = sample(x as i32 + dx, y as i32 + dy);
                        for c in 0..3 {
                            soft[c] += n[c] * w;
                        }
                    }
                }
                for c in &mut soft {
                    *c = (*c / 16.0).max(0.0);
                }
                if effects.image_filter == ImageFilterKind::Soften {
                    filtered[y * width + x] = [soft[0], soft[1], soft[2], center[3]];
                    continue;
                }
                let mut wide = [0.0_f32; 3];
                for dy in -2_i32..=2 {
                    for dx in -2_i32..=2 {
                        let w = binomial[(dx + 2) as usize] * binomial[(dy + 2) as usize];
                        let n = sample(x as i32 + dx, y as i32 + dy);
                        for c in 0..3 {
                            wide[c] += n[c] * w;
                        }
                    }
                }
                let mut sharp = [0.0_f32; 3];
                for c in 0..3 {
                    let blurred = (wide[c] / 256.0).max(0.0);
                    sharp[c] = (soft[c] + 0.5 * (soft[c] - blurred)).max(0.0);
                }
                filtered[y * width + x] = [sharp[0], sharp[1], sharp[2], center[3]];
            }
        }
        pixels = filtered;
    }
    let adjustments = effects.adjustments.clamped();
    let exposure = 2.0_f32.powf(adjustments.exposure_ev);
    let mut out = vec![0_u8; width * height * 4];
    for (index, pixel) in pixels.iter().enumerate() {
        let mut rgb = [pixel[0], pixel[1], pixel[2]];
        if !is_float {
            rgb = rgb.map(ref_srgb_to_linear);
        }
        rgb = ref_adjustments(rgb, adjustments);
        rgb = rgb.map(|v| v * exposure);
        if image.color.is_hdr {
            rgb = ref_tone_map(rgb, effects.tone_map_operator);
        }
        let offset = index * 4;
        out[offset] = ref_quantize(ref_srgb_oetf(rgb[0]));
        out[offset + 1] = ref_quantize(ref_srgb_oetf(rgb[1]));
        out[offset + 2] = ref_quantize(ref_srgb_oetf(rgb[2]));
        out[offset + 3] = ref_quantize(pixel[3]);
    }
    out
}

#[test]
fn streaming_matches_reference_bit_exact_across_filters_formats_and_edge_dimensions() {
    let dimensions = [
        (1_u32, 1_u32),
        (1, 2),
        (2, 1),
        (1, 7),
        (7, 1),
        (2, 2),
        (3, 3),
        (4, 4),
        (5, 5),
        (6, 7),
        (7, 6),
        (13, 11),
        (16, 14),
    ];
    let filters = [
        ImageFilterKind::None,
        ImageFilterKind::Soften,
        ImageFilterKind::SoftenAndSharpen,
    ];
    let adjustment_cases = [
        ImageAdjustments::default(),
        ImageAdjustments {
            brightness: 12.0,
            contrast: 18.0,
            saturation: -25.0,
            gamma: 1.15,
            exposure_ev: 0.35,
            invert: false,
            color_effect: ColorEffect::Normal,
        },
        ImageAdjustments {
            invert: true,
            color_effect: ColorEffect::Grayscale,
            ..ImageAdjustments::default()
        },
        ImageAdjustments {
            color_effect: ColorEffect::Sepia,
            ..ImageAdjustments::default()
        },
    ];

    for (width, height) in dimensions {
        let rgba8 = make_pattern_rgba8(width, height);
        let rgba16f_sdr = make_pattern_rgba16f(width, height, false);
        let rgba16f_hdr = make_pattern_rgba16f(width, height, true);

        for filter in filters {
            for adjustments in adjustment_cases {
                let effects = SurfaceRenderEffects {
                    image_filter: filter,
                    adjustments,
                    color_management_mode: ColorManagementMode::Off,
                    ..SurfaceRenderEffects::default()
                };
                let actual8 = process_decoded_to_rgba8(&rgba8, &effects, &no_color)
                    .expect("rgba8 streaming capture");
                let expected8 = reference_full_buffer_process(&rgba8, &effects);
                assert_eq!(
                    actual8.rgba8, expected8,
                    "Rgba8 mismatch for {width}x{height} filter={filter:?} adj={adjustments:?}"
                );

                let actual16 = process_decoded_to_rgba8(&rgba16f_sdr, &effects, &no_color)
                    .expect("rgba16f sdr streaming capture");
                let expected16 = reference_full_buffer_process(&rgba16f_sdr, &effects);
                assert_eq!(
                    actual16.rgba8, expected16,
                    "Rgba16F SDR mismatch for {width}x{height} filter={filter:?} adj={adjustments:?}"
                );
            }

            for op in [
                ToneMapOperator::Reinhard,
                ToneMapOperator::Clip,
                ToneMapOperator::Bt2408,
            ] {
                let hdr_effects = SurfaceRenderEffects {
                    image_filter: filter,
                    tone_map_operator: op,
                    color_management_mode: ColorManagementMode::Off,
                    ..SurfaceRenderEffects::default()
                };
                let actual_hdr = process_decoded_to_rgba8(&rgba16f_hdr, &hdr_effects, &no_color)
                    .expect("rgba16f hdr streaming capture");
                let expected_hdr = reference_full_buffer_process(&rgba16f_hdr, &hdr_effects);
                assert_eq!(
                    actual_hdr.rgba8, expected_hdr,
                    "Rgba16F HDR mismatch for {width}x{height} filter={filter:?} op={op:?}"
                );
            }
        }
    }
}

#[test]
fn filter_ring_buffer_bounds_and_o1_none_contract() {
    assert_eq!(MAX_FILTER_RING_ROWS, 5);
    assert_eq!(capture_filter_ring_rows(ImageFilterKind::None), 0);
    assert_eq!(capture_filter_ring_rows(ImageFilterKind::Soften), 3);
    assert_eq!(
        capture_filter_ring_rows(ImageFilterKind::SoftenAndSharpen),
        5
    );
    assert!(capture_filter_ring_rows(ImageFilterKind::Soften) <= MAX_FILTER_RING_ROWS);
    assert!(capture_filter_ring_rows(ImageFilterKind::SoftenAndSharpen) <= MAX_FILTER_RING_ROWS);

    let capture_src = include_str!("../src/capture.rs");
    assert!(
        capture_src.contains("struct RollingRowRing"),
        "capture.rs must use a bounded RollingRowRing for spatial convolution"
    );
    assert!(
        !capture_src.contains("fn filter_pixels("),
        "legacy full-buffer filter_pixels allocation must be removed"
    );
    assert!(
        !capture_src.contains("let mut pixels: Vec<[f32; 4]>"),
        "process_pixels must not allocate a full-image Vec<[f32; 4]>"
    );
}

struct PanicSurfaceProvider {
    calls: Arc<AtomicUsize>,
}

impl ViewportSurfaceProvider for PanicSurfaceProvider {
    fn render_surface(
        &mut self,
        _req: &SurfaceRenderRequest<'_>,
    ) -> Result<SurfaceFrame, ImageError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        panic!("GPU provider must not be invoked for oversized frames");
    }

    fn evict_image(&mut self, _id: LoadId) {}
}

#[test]
fn capture_memory_budget_guard_rejects_oversized_frames_prior_to_allocation() {
    assert_eq!(MAX_CAPTURE_PIXELS, 50_000_000);
    assert_eq!(MAX_CAPTURE_RGBA8_BYTES, 200_000_000);

    // Exact budget boundaries succeed.
    assert_eq!(
        validate_capture_budget(10_000, 5_000).expect("10000x5000 fits budget"),
        200_000_000
    );
    assert_eq!(
        validate_capture_budget(50_000_000, 1).expect("50000000x1 fits budget"),
        200_000_000
    );
    assert_eq!(
        validate_capture_budget(1, 50_000_000).expect("1x50000000 fits budget"),
        200_000_000
    );

    // Zero dimensions remain ImageError::Decode.
    for (w, h) in [(0, 0), (0, 10), (10, 0)] {
        assert!(
            matches!(validate_capture_budget(w, h), Err(ImageError::Decode(_))),
            "zero dimension {w}x{h} should fail with ImageError::Decode"
        );
    }

    // Oversized frames fail with ImageError::TooLarge prior to buffer allocation.
    for (w, h) in [
        (10_000_u32, 5_001_u32),
        (50_000_001, 1),
        (1, 50_000_001),
        (8_192, 8_192),
        (u32::MAX, u32::MAX),
    ] {
        let err = validate_capture_budget(w, h).expect_err("oversized budget must fail");
        assert!(matches!(err, ImageError::TooLarge(_)), "got {err:?}");
        assert_eq!(err.kind(), ImageErrorKind::TooLargePixels);
    }

    // Every public capture entry point rejects oversized dimensions with empty dummy buffers
    // (proving rejection occurs before allocation or buffer-length checks).
    assert!(matches!(
        CapturedRgba8::from_parts(10_000, 5_001, Vec::new()),
        Err(ImageError::TooLarge(_))
    ));
    assert!(matches!(
        bgra_frame_to_rgba8(SurfaceFrame {
            width: 10_000,
            height: 5_001,
            bgra8: Vec::new(),
        }),
        Err(ImageError::TooLarge(_))
    ));

    let oversized_decoded = DecodedImage {
        width: 10_000,
        height: 5_001,
        pixels: PixelBuffer::Rgba8(Vec::new()),
        format: FormatKind::Png,
        color: ColorInfo::srgb(),
    };
    let soft_effects = SurfaceRenderEffects {
        image_filter: ImageFilterKind::SoftenAndSharpen,
        color_management_mode: ColorManagementMode::Off,
        ..SurfaceRenderEffects::default()
    };
    assert!(matches!(
        process_decoded_to_rgba8(&oversized_decoded, &soft_effects, &no_color),
        Err(ImageError::TooLarge(_))
    ));
    assert!(matches!(
        render_primary_cpu_rgba8(
            &oversized_decoded,
            ImageTransform::default(),
            &soft_effects,
            &no_color,
            identity_transform,
        ),
        Err(ImageError::TooLarge(_))
    ));

    let calls = Arc::new(AtomicUsize::new(0));
    let mut presenter = GpuiFramePresenter::new(Some(Box::new(PanicSurfaceProvider {
        calls: Arc::clone(&calls),
    })));
    assert!(matches!(
        capture_primary_gpu_surface_frame(
            LoadId::new(1),
            &oversized_decoded,
            ImageTransform::default(),
            ResampleFilterKind::Bilinear,
            &soft_effects,
            &mut presenter,
        ),
        Err(ImageError::TooLarge(_))
    ));
    assert!(matches!(
        capture_primary_frame(
            LoadId::new(1),
            &oversized_decoded,
            ImageTransform::default(),
            ResampleFilterKind::Bilinear,
            &soft_effects,
            &mut presenter,
            &no_color,
            identity_transform,
        ),
        Err(ImageError::TooLarge(_))
    ));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "oversized frame must reject before GPU call"
    );

    let tiny = CapturedRgba8::from_parts(1, 1, vec![10, 20, 30, 255]).expect("tiny");
    assert!(matches!(
        compose_visible_cpu(
            &tiny,
            None,
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            10_000,
            5_001,
            0,
        ),
        Err(ImageError::TooLarge(_))
    ));
    let oversized_page = CapturedRgba8 {
        width: 10_000,
        height: 5_001,
        rgba8: Vec::new(),
    };
    assert!(matches!(
        compose_visible_cpu(
            &oversized_page,
            None,
            ReadingMode::Single,
            1.0,
            0.0,
            0.0,
            16,
            16,
            0,
        ),
        Err(ImageError::TooLarge(_))
    ));
}

#[test]
fn multi_megapixel_streaming_capture_regression() {
    // 2048 x 1536 = 3.15 MP (12.6 MB RGBA8) exercises >300 full 5-row ring wrap cycles.
    let width = 2048_u32;
    let height = 1536_u32;
    let image = make_pattern_rgba8(width, height);
    let adjustments = ImageAdjustments {
        contrast: 10.0,
        exposure_ev: 0.25,
        ..ImageAdjustments::default()
    };

    for filter in [
        ImageFilterKind::None,
        ImageFilterKind::Soften,
        ImageFilterKind::SoftenAndSharpen,
    ] {
        let effects = SurfaceRenderEffects {
            image_filter: filter,
            adjustments,
            color_management_mode: ColorManagementMode::Off,
            ..SurfaceRenderEffects::default()
        };
        let captured = process_decoded_to_rgba8(&image, &effects, &no_color)
            .expect("multi-megapixel streaming capture");
        assert_eq!(captured.width, width);
        assert_eq!(captured.height, height);
        assert_eq!(
            captured.rgba8.len(),
            (width as usize) * (height as usize) * 4
        );

        // Spot-check corners and deep interior pixels against exact 5x5 neighborhood patch.
        let src_bytes = image.as_rgba8().expect("rgba8");
        for (px, py) in [
            (0_u32, 0_u32),
            (1, 0),
            (width - 1, 0),
            (0, height - 1),
            (width / 2, height / 2),
            (width - 1, height - 1),
        ] {
            // Build an exact clamped 5x5 neighborhood around (px, py) and run reference math.
            let mut patch_bytes = Vec::with_capacity(5 * 5 * 4);
            for dy in -2_i32..=2 {
                let sy = (py as i32 + dy).clamp(0, height as i32 - 1) as usize;
                for dx in -2_i32..=2 {
                    let sx = (px as i32 + dx).clamp(0, width as i32 - 1) as usize;
                    let off = (sy * width as usize + sx) * 4;
                    patch_bytes.extend_from_slice(&src_bytes[off..off + 4]);
                }
            }
            let patch_img = DecodedImage {
                width: 5,
                height: 5,
                pixels: PixelBuffer::Rgba8(patch_bytes),
                format: FormatKind::Png,
                color: ColorInfo::srgb(),
            };
            let ref_patch = reference_full_buffer_process(&patch_img, &effects);
            let center_off = (2 * 5 + 2) * 4;
            let actual_off = (py as usize * width as usize + px as usize) * 4;
            assert_eq!(
                &captured.rgba8[actual_off..actual_off + 4],
                &ref_patch[center_off..center_off + 4],
                "3.15MP spot-check mismatch at ({px},{py}) for filter={filter:?}"
            );
        }
    }
}

#[test]
fn async_capture_offload_and_shell_line_budget_contracts() {
    let shell_capture = include_str!("../src/shell_capture.rs");
    let shell_daily_ops = include_str!("../src/shell_daily_ops.rs");

    assert!(
        shell_capture.lines().count() <= 700,
        "shell_capture.rs exceeded 700 lines: {}",
        shell_capture.lines().count()
    );
    assert!(
        shell_daily_ops.lines().count() <= 700,
        "shell_daily_ops.rs exceeded 700 lines: {}",
        shell_daily_ops.lines().count()
    );

    // Trigger-time snapshot freezing + budget guard in shell_capture.rs.
    for needle in [
        "struct PrimaryCapturePlan",
        "struct VisibleCpuCapturePlan",
        "enum VisibleCaptureSource",
        "fn prepare_primary_capture(&self) -> Result<PrimaryCapturePlan, String>",
        "fn capture_primary_gpu_surface(",
        "fn prepare_visible_capture(",
        "validate_capture_budget(",
        "pub(super) fn render_cpu(&self) -> Result<CapturedRgba8, String>",
        "pub(super) fn into_rgba8(self) -> Result<CapturedRgba8, String>",
    ] {
        assert!(
            shell_capture.contains(needle),
            "shell_capture.rs missing {needle:?}"
        );
    }

    // Heavy work (transparency scan, BGRA->RGBA8, CPU render, clipboard/save) runs on background_executor.
    for needle in [
        "self.prepare_primary_capture()",
        "capture::decoded_has_transparency(&probe_image)",
        "view.capture_primary_gpu_surface(&plan)",
        "capture::bgra_frame_to_rgba8(frame)",
        "plan.render_cpu()?",
        "self.prepare_visible_capture(window)",
        "let captured = source.into_rgba8()?;",
    ] {
        assert!(
            shell_daily_ops.contains(needle),
            "shell_daily_ops.rs missing {needle:?}"
        );
    }

    // Neither prepare_* method may block the UI thread on pixel-level CPU fallback or transparency scans.
    assert!(
        !shell_capture.contains("decoded_has_transparency"),
        "shell_capture.rs must not run decoded_has_transparency synchronously on UI thread"
    );
}

#[test]
fn r1_f3_f4_f10_generation_guard_fallible_ring_budget_and_nan_alpha() {
    // F3: monotonic clipboard-copy generation guard prevents stale Ctrl+C overwrites/toasts.
    let shell_src = include_str!("../src/shell.rs");
    let shell_daily_ops = include_str!("../src/shell_daily_ops.rs");
    assert!(shell_src.lines().count() <= 700);
    assert!(shell_src.contains("clipboard_copy_gen: Arc<AtomicU64>"));
    assert!(shell_daily_ops.contains("fetch_add(1, Ordering::AcqRel)"));
    let gen_before_gpu = shell_daily_ops
        .find("view.clipboard_copy_gen.load(Ordering::Acquire) != copy_gen")
        .expect("generation guard before GPU capture");
    let gpu_call = shell_daily_ops
        .find("view.capture_primary_gpu_surface(&plan)")
        .expect("GPU capture call");
    assert!(gen_before_gpu < gpu_call);
    let copy_call = shell_daily_ops
        .find("host.copy_image_to_clipboard(")
        .expect("clipboard copy call");
    assert!(
        shell_daily_ops[..copy_call]
            .contains("active_copy_gen.load(Ordering::Acquire) != copy_gen"),
        "generation guard must precede host.copy_image_to_clipboard"
    );
    let toast_call = shell_daily_ops[copy_call..]
        .find("view.show_ui_toast(msg, cx)")
        .map(|off| copy_call + off)
        .expect("clipboard toast call");
    assert!(
        shell_daily_ops[copy_call..toast_call]
            .contains("view.clipboard_copy_gen.load(Ordering::Acquire) != copy_gen"),
        "generation guard must precede final clipboard toast"
    );

    // F4: bounded ring byte budget rejects extreme-aspect-ratio panoramas before allocation.
    assert_eq!(MAX_FILTER_RING_BYTES, 64 * 1024 * 1024);
    assert_eq!(
        validate_filter_ring_budget(10_000_000, ImageFilterKind::None).expect("None needs 0 bytes"),
        0
    );
    assert_eq!(
        validate_filter_ring_budget(10_000, ImageFilterKind::Soften).expect("10k Soften fits"),
        10_000 * 3 * 16
    );
    assert_eq!(
        validate_filter_ring_budget(10_000, ImageFilterKind::SoftenAndSharpen)
            .expect("10k SoftenAndSharpen fits"),
        10_000 * 5 * 16
    );
    for (width, filter) in [
        (10_000_000_u32, ImageFilterKind::Soften),
        (10_000_000, ImageFilterKind::SoftenAndSharpen),
        (50_000_000, ImageFilterKind::SoftenAndSharpen),
        (u32::MAX, ImageFilterKind::SoftenAndSharpen),
    ] {
        let err = validate_filter_ring_budget(width, filter)
            .expect_err("extreme panorama ring must fail");
        assert!(
            matches!(err, ImageError::TooLarge(_)),
            "expected TooLarge for width={width} filter={filter:?}, got {err:?}"
        );
    }
    let capture_src = include_str!("../src/capture.rs");
    let capture_filter_src = include_str!("../src/capture_filter.rs");
    assert!(capture_src.contains("try_reserve_exact"));
    assert!(capture_src.contains("try_alloc_zeroed"));
    assert!(capture_filter_src.contains("try_alloc_zeroed"));
    assert!(!capture_src.contains("slots: vec!["));
    assert!(!capture_src.contains("let mut canvas = vec!["));
    assert!(!capture_filter_src.contains("let mut out = vec!["));

    // F10: NaN alpha in Rgba16F takes safe CPU straight-alpha path, and source budgets run before GPU.
    let nan_rgba16f = DecodedImage {
        width: 1,
        height: 1,
        format: FormatKind::Png,
        color: ColorInfo::default(),
        pixels: PixelBuffer::Rgba16F(vec![0x3c00, 0x3c00, 0x3c00, 0x7e00]),
    };
    assert!(rv_ui::capture::decoded_has_transparency(&nan_rgba16f));
    let shell_capture = include_str!("../src/shell_capture.rs");
    let src_budget_pos = shell_capture
        .find("validate_capture_budget(primary_image.width, primary_image.height)")
        .expect("primary image budget validation");
    let gpu_vis_pos = shell_capture
        .find(".capture_surface_frame(")
        .expect("GPU visible capture call");
    assert!(
        src_budget_pos < gpu_vis_pos,
        "primary_image budget check must precede capture_surface_frame"
    );
}
