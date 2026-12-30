// SPDX-License-Identifier: GPL-3.0-only
//! v0.5.0 Wave 2C offscreen GPU regression tests:
//! - GPU 3D LUT (33^3 Rgba16Float) accuracy, cache id updates, and checkerboard isolation
//! - Per-draw / per-page 3x3 linear gamut matrix (Display P3 -> Rec.709, dual-page heterogeneous)
//! - Transparency backdrop modes (Checkerboard / Black / White / ThemeBg, SDR & HDR white)
//! - Isolated channel views (Rgb / Red / Green / Blue / Alpha, exposure, alpha bypass)

use std::sync::{Arc, OnceLock};

use rv_core::{
    ColorChannelView, ColorInfo, ImageAdjustments, ImageTransform, ResampleFilterKind,
    ToneMapOperator, TransparencyBgMode, half_to_f32,
};
use rv_render::wgpu_engine::RawRenderedFrame;
use rv_render::{
    ColorLut3D, FlatRgba16FTileSource, FlatRgbaTileSource, MAX_LUT_3D_SIZE, OutputColorSpace,
    PageLayer, RenderBudget, RenderEffects, RenderScene, RenderedFrame, TilePixelFormat,
    TilePixelSource, TileRect, ViewportRect, ViewportRenderSession, WgpuGpuContext,
};

const DISPLAY_P3_TO_REC709: [[f32; 3]; 3] = [
    [1.224_940_1, -0.224_940_1, 0.0],
    [-0.042_056_9, 1.042_056_9, 0.0],
    [-0.019_637_6, -0.078_636_1, 1.098_273_7],
];

struct SingleDrawSpec<'a> {
    source: &'a dyn TilePixelSource,
    width: u32,
    height: u32,
    image_id: u64,
    checkerboard: bool,
    clear_color: [f32; 4],
}

impl<'a> SingleDrawSpec<'a> {
    fn new(source: &'a dyn TilePixelSource, width: u32, height: u32, image_id: u64) -> Self {
        Self {
            source,
            width,
            height,
            image_id,
            checkerboard: false,
            clear_color: [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn with_backdrop(mut self, checkerboard: bool, clear_color: [f32; 4]) -> Self {
        self.checkerboard = checkerboard;
        self.clear_color = clear_color;
        self
    }
}

fn gpu() -> Option<Arc<WgpuGpuContext>> {
    static GPU: OnceLock<Option<Arc<WgpuGpuContext>>> = OnceLock::new();
    GPU.get_or_init(|| match WgpuGpuContext::new() {
        Ok(context) => {
            let info = context.adapter_info();
            eprintln!(
                "[v050_lut_matrix_channels] GPU adapter: {} ({})",
                info.name, info.backend
            );
            Some(Arc::new(context))
        }
        Err(error) => {
            eprintln!("[v050_lut_matrix_channels] skipping GPU assertions: {error}");
            None
        }
    })
    .clone()
}

fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x007f_ffff;
    if exponent == 0xff {
        return sign | if mantissa == 0 { 0x7c00 } else { 0x7e00 };
    }
    if exponent == 0 {
        return sign;
    }
    let half_exp = exponent - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let shift = (14 - half_exp) as u32;
        let raw = mantissa | 0x0080_0000;
        let half = 1u32 << (shift - 1);
        let rem = raw & ((1u32 << shift) - 1);
        let mut base = raw >> shift;
        if rem > half || (rem == half && base & 1 == 1) {
            base += 1;
        }
        return sign | (base as u16 & 0x7fff);
    }
    let mut rounded = mantissa >> 13;
    let rem = mantissa & 0x1fff;
    if rem > 0x1000 || (rem == 0x1000 && rounded & 1 == 1) {
        rounded += 1;
    }
    let mut final_exp = half_exp;
    if rounded == 0x400 {
        final_exp += 1;
        rounded = 0;
    }
    if final_exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((final_exp as u16) << 10) | (rounded as u16)
}

fn srgb_oetf(linear: f32) -> f32 {
    let x = linear.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_eotf(encoded: f32) -> f32 {
    let x = encoded.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn pq_oetf(nits: f64) -> f64 {
    let x = (nits / 10_000.0).clamp(0.0, 1.0);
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

fn bake_lut(id: u64, size: u32, mut map: impl FnMut([f32; 3]) -> [f32; 3]) -> ColorLut3D {
    let n = size as usize;
    let denom = (size - 1).max(1) as f32;
    let mut data = Vec::with_capacity(n * n * n * 4);
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let mapped = map([r as f32 / denom, g as f32 / denom, b as f32 / denom]);
                data.extend_from_slice(&[
                    f32_to_f16(mapped[0]),
                    f32_to_f16(mapped[1]),
                    f32_to_f16(mapped[2]),
                    f32_to_f16(1.0),
                ]);
            }
        }
    }
    ColorLut3D::new(id, size, Arc::from(data))
        .unwrap_or_else(|err| panic!("valid baked LUT failed: {err}"))
}

fn new_session(gpu: &Arc<WgpuGpuContext>) -> ViewportRenderSession {
    ViewportRenderSession::new(
        Arc::clone(gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    )
}

fn page_layer<'a>(
    source: &'a dyn TilePixelSource,
    image_id: u64,
    x: f32,
    width: u32,
    height: u32,
) -> PageLayer<'a> {
    PageLayer {
        image_id,
        image_width: width,
        image_height: height,
        target_rect: ViewportRect {
            x,
            y: 0.0,
            width: width as f32,
            height: height as f32,
        },
        zoom: 1.0,
        offset_x: 0.0,
        offset_y: 0.0,
        transform: ImageTransform::new(),
        source,
    }
}

fn render_single(
    session: &mut ViewportRenderSession,
    spec: SingleDrawSpec<'_>,
    effects: &RenderEffects,
) -> RenderedFrame {
    let page = page_layer(spec.source, spec.image_id, 0.0, spec.width, spec.height);
    let scene = RenderScene {
        viewport_width: spec.width,
        viewport_height: spec.height,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: spec.checkerboard,
        checkerboard_size_px: 8.0,
        clear_color: spec.clear_color,
        pages: &[page],
    };
    session
        .render_frame_with_effects(&scene, effects)
        .unwrap_or_else(|err| panic!("render frame failed: {err}"))
}

fn render_single_format(
    session: &mut ViewportRenderSession,
    spec: SingleDrawSpec<'_>,
    effects: &RenderEffects,
    format: wgpu::TextureFormat,
) -> RawRenderedFrame {
    let page = page_layer(spec.source, spec.image_id, 0.0, spec.width, spec.height);
    let scene = RenderScene {
        viewport_width: spec.width,
        viewport_height: spec.height,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: spec.checkerboard,
        checkerboard_size_px: 8.0,
        clear_color: spec.clear_color,
        pages: &[page],
    };
    session
        .render_frame_to_format(&scene, effects, format)
        .unwrap_or_else(|err| panic!("render to {format:?} failed: {err}"))
}

fn rgba_at(frame: &RenderedFrame, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y as usize) * (frame.width as usize) + (x as usize)) * 4;
    let px = &frame.bgra8[idx..idx + 4];
    [px[2], px[1], px[0], px[3]]
}

fn assert_rgba_close(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for c in 0..4 {
        assert!(
            actual[c].abs_diff(expected[c]) <= tol,
            "{label}: ch{c} got {actual:?}, expected {expected:?} +/-{tol}"
        );
    }
}

struct GamutOverrideSource {
    inner: FlatRgba16FTileSource,
    matrix: Option<[[f32; 3]; 3]>,
}

impl TilePixelSource for GamutOverrideSource {
    fn read_tile_rgba8(&self, rect: TileRect, dst: &mut Vec<u8>) {
        self.inner.read_tile_rgba8(rect, dst);
    }
    fn pixel_format(&self) -> TilePixelFormat {
        self.inner.pixel_format()
    }
    fn read_tile_rgba16f(&self, rect: TileRect, dst: &mut Vec<u16>) {
        self.inner.read_tile_rgba16f(rect, dst);
    }
    fn color_info(&self) -> ColorInfo {
        self.inner.color_info()
    }
    fn gamut_matrix(&self) -> Option<[[f32; 3]; 3]> {
        self.matrix
    }
}

#[test]
fn lut3d_validation_and_identity_33_round_trip() {
    assert!(ColorLut3D::new(1, 0, Arc::from([])).is_err());
    assert!(ColorLut3D::new(1, MAX_LUT_3D_SIZE + 1, Arc::from([])).is_err());
    assert!(ColorLut3D::new(1, 2, Arc::from(vec![0u16; 8])).is_err());
    let id_lut = ColorLut3D::identity(33).expect("33^3 identity LUT");
    assert_eq!(id_lut.size(), 33);
    assert_eq!(id_lut.byte_len(), 33 * 33 * 33 * 4 * 2);

    let Some(gpu) = gpu() else { return };
    let mut session = new_session(&gpu);
    assert_eq!(session.monitor_lut_3d_id(), None);
    session
        .set_monitor_lut_3d(Some(id_lut))
        .expect("upload 33^3 identity LUT");
    assert_eq!(session.monitor_lut_3d_id(), Some(0));

    let source = FlatRgbaTileSource {
        width: 4,
        height: 1,
        rgba8: vec![
            10, 20, 30, 255, 128, 64, 240, 255, 255, 0, 127, 255, 0, 0, 0, 255,
        ],
    };
    let baseline = render_single(
        &mut session,
        SingleDrawSpec::new(&source, 4, 1, 1),
        &RenderEffects::default(),
    );
    let with_id_lut = render_single(
        &mut session,
        SingleDrawSpec::new(&source, 4, 1, 2),
        &RenderEffects {
            apply_monitor_lut: true,
            ..RenderEffects::default()
        },
    );
    for x in 0..4 {
        assert_rgba_close(
            rgba_at(&with_id_lut, x, 0),
            rgba_at(&baseline, x, 0),
            1,
            "33^3 identity LUT round-trip",
        );
    }
    session.set_monitor_lut_3d(None).expect("clear LUT");
    assert_eq!(session.monitor_lut_3d_id(), None);
}

#[test]
fn monitor_lut_3d_swaps_channels_applies_curve_and_preserves_checkerboard() {
    let Some(gpu) = gpu() else { return };
    let mut session = new_session(&gpu);

    // R<->B swap LUT proves exact (r fastest, g middle, b slowest) 3D layout.
    let swap_lut = bake_lut(42, 33, |[r, g, b]| [b, g, r]);
    session
        .set_monitor_lut_3d(Some(swap_lut))
        .expect("upload R<->B LUT");
    assert_eq!(session.monitor_lut_3d_id(), Some(42));

    let source = FlatRgbaTileSource {
        width: 3,
        height: 1,
        rgba8: vec![220, 80, 40, 255, 220, 80, 40, 0, 220, 80, 40, 128],
    };
    let lut_effects = RenderEffects {
        apply_monitor_lut: true,
        transparency_bg_mode: TransparencyBgMode::Checkerboard,
        ..RenderEffects::default()
    };
    let spec = SingleDrawSpec::new(&source, 3, 1, 10).with_backdrop(true, [0.0, 0.0, 0.0, 1.0]);
    let frame = render_single(&mut session, spec, &lut_effects);
    assert_rgba_close(
        rgba_at(&frame, 0, 0),
        [40, 80, 220, 255],
        1,
        "opaque swapped",
    );
    assert_rgba_close(
        rgba_at(&frame, 1, 0),
        [194, 194, 194, 255],
        1,
        "transparent checkerboard untouched by LUT",
    );
    let a = 128.0_f32 / 255.0;
    let checker = 0.76_f32;
    let exp_half = [
        ((checker * (1.0 - a) + (40.0 / 255.0) * a) * 255.0).round() as u8,
        ((checker * (1.0 - a) + (80.0 / 255.0) * a) * 255.0).round() as u8,
        ((checker * (1.0 - a) + (220.0 / 255.0) * a) * 255.0).round() as u8,
        255,
    ];
    assert_rgba_close(
        rgba_at(&frame, 2, 0),
        exp_half,
        2,
        "half-alpha composites LUT fg over un-LUT checkerboard",
    );

    // Hot-swap to a non-linear curve LUT (c -> sqrt(c)) with a new id.
    let curve_lut = bake_lut(99, 33, |[r, g, b]| [r.sqrt(), g.sqrt(), b.sqrt()]);
    session
        .set_monitor_lut_3d(Some(curve_lut))
        .expect("upload curve LUT");
    assert_eq!(session.monitor_lut_3d_id(), Some(99));

    let gray_src = FlatRgbaTileSource {
        width: 2,
        height: 1,
        rgba8: vec![64, 64, 64, 255, 64, 64, 64, 0],
    };
    let gray_spec =
        SingleDrawSpec::new(&gray_src, 2, 1, 11).with_backdrop(true, [0.0, 0.0, 0.0, 1.0]);
    let curved = render_single(&mut session, gray_spec, &lut_effects);
    assert_rgba_close(
        rgba_at(&curved, 0, 0),
        [128, 128, 128, 255],
        2,
        "sqrt curve LUT foreground",
    );
    assert_rgba_close(
        rgba_at(&curved, 1, 0),
        [194, 194, 194, 255],
        1,
        "sqrt curve LUT must not brighten checkerboard",
    );

    // Matching (id, size) reuses the cached GPU texture instead of re-uploading.
    let same_id_dummy = bake_lut(99, 33, |[r, g, b]| [1.0 - r, 1.0 - g, 1.0 - b]);
    session
        .set_monitor_lut_3d(Some(same_id_dummy))
        .expect("same-id reuse");
    let gray_spec =
        SingleDrawSpec::new(&gray_src, 2, 1, 11).with_backdrop(true, [0.0, 0.0, 0.0, 1.0]);
    let still_curved = render_single(&mut session, gray_spec, &lut_effects);
    assert_eq!(still_curved.bgra8, curved.bgra8);

    // apply_monitor_lut=false bypasses the uploaded LUT.
    let gray_spec =
        SingleDrawSpec::new(&gray_src, 2, 1, 11).with_backdrop(true, [0.0, 0.0, 0.0, 1.0]);
    let bypassed = render_single(
        &mut session,
        gray_spec,
        &RenderEffects {
            apply_monitor_lut: false,
            ..lut_effects
        },
    );
    assert_rgba_close(
        rgba_at(&bypassed, 0, 0),
        [64, 64, 64, 255],
        1,
        "LUT bypassed",
    );

    // Non-SdrSrgb outputs must ignore the SDR Monitor 3D LUT.
    let hdr_src = FlatRgba16FTileSource::from_f32_pixels(
        1,
        1,
        &[[1.0, 1.0, 1.0, 1.0]],
        ColorInfo {
            is_hdr: true,
            ..ColorInfo::srgb()
        },
    );
    let invert_lut = bake_lut(101, 33, |[r, g, b]| [1.0 - r, 1.0 - g, 1.0 - b]);
    session
        .set_monitor_lut_3d(Some(invert_lut))
        .expect("upload invert LUT");
    let scrgb = render_single_format(
        &mut session,
        SingleDrawSpec::new(&hdr_src, 1, 1, 12),
        &RenderEffects {
            output_color_space: OutputColorSpace::ScRgbLinear,
            apply_monitor_lut: true,
            ..RenderEffects::default()
        },
        wgpu::TextureFormat::Rgba16Float,
    );
    let r = half_to_f32(u16::from_le_bytes([scrgb.bytes[0], scrgb.bytes[1]]));
    assert!(
        (r - 1.0).abs() <= 1e-3,
        "scRGB must ignore SDR monitor LUT, got {r}"
    );
}

#[test]
fn gamut_matrix_transforms_display_p3_linear_and_supports_dual_page_override() {
    let Some(gpu) = gpu() else { return };
    let mut session = new_session(&gpu);
    let p3_pixel = [0.2_f32, 0.8, 0.1, 1.0];
    let p3_src = FlatRgba16FTileSource::from_f32_pixels(1, 1, &[p3_pixel], ColorInfo::srgb());
    let expected_linear = [
        DISPLAY_P3_TO_REC709[0][0] * p3_pixel[0]
            + DISPLAY_P3_TO_REC709[0][1] * p3_pixel[1]
            + DISPLAY_P3_TO_REC709[0][2] * p3_pixel[2],
        DISPLAY_P3_TO_REC709[1][0] * p3_pixel[0]
            + DISPLAY_P3_TO_REC709[1][1] * p3_pixel[1]
            + DISPLAY_P3_TO_REC709[1][2] * p3_pixel[2],
        DISPLAY_P3_TO_REC709[2][0] * p3_pixel[0]
            + DISPLAY_P3_TO_REC709[2][1] * p3_pixel[1]
            + DISPLAY_P3_TO_REC709[2][2] * p3_pixel[2],
    ];
    let expected_srgb = [
        (srgb_oetf(expected_linear[0]) * 255.0).round() as u8,
        (srgb_oetf(expected_linear[1]) * 255.0).round() as u8,
        (srgb_oetf(expected_linear[2]) * 255.0).round() as u8,
        255,
    ];
    let raw_srgb = [
        (srgb_oetf(p3_pixel[0]) * 255.0).round() as u8,
        (srgb_oetf(p3_pixel[1]) * 255.0).round() as u8,
        (srgb_oetf(p3_pixel[2]) * 255.0).round() as u8,
        255,
    ];
    let mapped = render_single(
        &mut session,
        SingleDrawSpec::new(&p3_src, 1, 1, 20),
        &RenderEffects {
            gamut_matrix: Some(DISPLAY_P3_TO_REC709),
            ..RenderEffects::default()
        },
    );
    assert_rgba_close(rgba_at(&mapped, 0, 0), expected_srgb, 2, "P3 -> Rec.709");
    assert_ne!(rgba_at(&mapped, 0, 0), raw_srgb);

    // Non-finite matrix safely falls back to identity.
    let bad_matrix = [[f32::NAN, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let safe = render_single(
        &mut session,
        SingleDrawSpec::new(&p3_src, 1, 1, 21),
        &RenderEffects {
            gamut_matrix: Some(bad_matrix),
            ..RenderEffects::default()
        },
    );
    assert_rgba_close(
        rgba_at(&safe, 0, 0),
        raw_srgb,
        2,
        "non-finite matrix falls back to identity",
    );

    // HDR highlights (>1.0) stay unclipped through the gamut matrix in ScRgbLinear.
    let hdr_p3 = FlatRgba16FTileSource::from_f32_pixels(
        1,
        1,
        &[[2.0, 0.5, 0.25, 1.0]],
        ColorInfo {
            is_hdr: true,
            ..ColorInfo::srgb()
        },
    );
    let hdr_out = render_single_format(
        &mut session,
        SingleDrawSpec::new(&hdr_p3, 1, 1, 22),
        &RenderEffects {
            output_color_space: OutputColorSpace::ScRgbLinear,
            gamut_matrix: Some(DISPLAY_P3_TO_REC709),
            ..RenderEffects::default()
        },
        wgpu::TextureFormat::Rgba16Float,
    );
    let got_r = half_to_f32(u16::from_le_bytes([hdr_out.bytes[0], hdr_out.bytes[1]]));
    let exp_r = 1.224_940_1 * 2.0 - 0.224_940_1 * 0.5;
    assert!(
        (got_r - exp_r).abs() <= 0.01 && got_r > 2.0,
        "HDR matrix must preserve >1.0 highlight: got {got_r}, exp {exp_r}"
    );

    // Dual-page heterogeneous override via TilePixelSource::gamut_matrix().
    let left = GamutOverrideSource {
        inner: FlatRgba16FTileSource::from_f32_pixels(1, 1, &[p3_pixel], ColorInfo::srgb()),
        matrix: Some(DISPLAY_P3_TO_REC709),
    };
    let right = GamutOverrideSource {
        inner: FlatRgba16FTileSource::from_f32_pixels(1, 1, &[p3_pixel], ColorInfo::srgb()),
        matrix: None,
    };
    let dual_scene = RenderScene {
        viewport_width: 2,
        viewport_height: 1,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: false,
        checkerboard_size_px: 8.0,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        pages: &[
            page_layer(&left, 23, 0.0, 1, 1),
            page_layer(&right, 24, 1.0, 1, 1),
        ],
    };
    let dual = session
        .render_frame_with_effects(&dual_scene, &RenderEffects::default())
        .expect("dual-page heterogeneous gamut");
    assert_rgba_close(rgba_at(&dual, 0, 0), expected_srgb, 2, "left P3 page");
    assert_rgba_close(rgba_at(&dual, 1, 0), raw_srgb, 2, "right sRGB page");
}

#[test]
fn transparency_bg_modes_render_exact_backdrops_for_alpha_pixels() {
    let Some(gpu) = gpu() else { return };
    let mut session = new_session(&gpu);
    let mut rgba8 = vec![0u8; 16 * 4];
    rgba8[0..4].copy_from_slice(&[200, 100, 50, 0]);
    rgba8[8 * 4..8 * 4 + 4].copy_from_slice(&[200, 100, 50, 0]);
    rgba8[4..8].copy_from_slice(&[200, 100, 50, 128]);
    let source = FlatRgbaTileSource {
        width: 16,
        height: 1,
        rgba8,
    };
    let theme_bg = [0.2_f32, 0.4, 0.6, 1.0];

    let render_bg = |s: &mut ViewportRenderSession, mode| {
        render_single(
            s,
            SingleDrawSpec::new(&source, 16, 1, 30).with_backdrop(true, theme_bg),
            &RenderEffects {
                transparency_bg_mode: mode,
                ..RenderEffects::default()
            },
        )
    };
    let checker = render_bg(&mut session, TransparencyBgMode::Checkerboard);
    assert_rgba_close(
        rgba_at(&checker, 0, 0),
        [194, 194, 194, 255],
        1,
        "light cell",
    );
    assert_rgba_close(
        rgba_at(&checker, 8, 0),
        [143, 143, 143, 255],
        1,
        "dark cell",
    );

    let black = render_bg(&mut session, TransparencyBgMode::Black);
    assert_rgba_close(rgba_at(&black, 0, 0), [0, 0, 0, 255], 1, "black bg");
    assert_rgba_close(rgba_at(&black, 8, 0), [0, 0, 0, 255], 1, "black bg cell 2");
    assert_rgba_close(
        rgba_at(&black, 1, 0),
        [100, 50, 25, 255],
        2,
        "half alpha on black",
    );

    let white = render_bg(&mut session, TransparencyBgMode::White);
    assert_rgba_close(rgba_at(&white, 0, 0), [255, 255, 255, 255], 1, "white bg");
    assert_rgba_close(
        rgba_at(&white, 1, 0),
        [228, 178, 153, 255],
        2,
        "half alpha on white",
    );

    let theme = render_bg(&mut session, TransparencyBgMode::ThemeBg);
    assert_rgba_close(rgba_at(&theme, 0, 0), [51, 102, 153, 255], 1, "theme bg");
    assert_rgba_close(
        rgba_at(&theme, 1, 0),
        [126, 101, 101, 255],
        2,
        "half alpha on theme",
    );

    // Disabled backdrop skips shader compositing; alpha=0 target retains alpha=0.
    let disabled = render_single(
        &mut session,
        SingleDrawSpec::new(&source, 16, 1, 30).with_backdrop(false, [0.2, 0.4, 0.6, 0.0]),
        &RenderEffects {
            transparency_bg_mode: TransparencyBgMode::White,
            ..RenderEffects::default()
        },
    );
    assert_eq!(
        rgba_at(&disabled, 0, 0)[3],
        0,
        "disabled backdrop preserves alpha=0"
    );

    // HDR white backdrop scales to SDR white luminance (200 nits) in ScRgbLinear & Hdr10Pq.
    let transparent_hdr = FlatRgba16FTileSource::from_f32_pixels(
        1,
        1,
        &[[0.0, 0.0, 0.0, 0.0]],
        ColorInfo {
            is_hdr: true,
            ..ColorInfo::srgb()
        },
    );
    let white_hdr_fx = RenderEffects {
        transparency_bg_mode: TransparencyBgMode::White,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(200.0);
    let scrgb_white = render_single_format(
        &mut session,
        SingleDrawSpec::new(&transparent_hdr, 1, 1, 31).with_backdrop(true, [0.0, 0.0, 0.0, 1.0]),
        &RenderEffects {
            output_color_space: OutputColorSpace::ScRgbLinear,
            ..white_hdr_fx
        },
        wgpu::TextureFormat::Rgba16Float,
    );
    let sr = half_to_f32(u16::from_le_bytes([
        scrgb_white.bytes[0],
        scrgb_white.bytes[1],
    ]));
    assert!(
        (sr - 2.5).abs() <= 1e-2,
        "scRGB White backdrop must map to 200 nits (2.5), got {sr}"
    );
    let pq_white = render_single_format(
        &mut session,
        SingleDrawSpec::new(&transparent_hdr, 1, 1, 31).with_backdrop(true, [0.0, 0.0, 0.0, 1.0]),
        &RenderEffects {
            output_color_space: OutputColorSpace::Hdr10Pq,
            ..white_hdr_fx
        },
        wgpu::TextureFormat::Rgb10a2Unorm,
    );
    let word = u32::from_le_bytes([
        pq_white.bytes[0],
        pq_white.bytes[1],
        pq_white.bytes[2],
        pq_white.bytes[3],
    ]);
    let code_r = (word & 0x3ff) as u16;
    let exp_code = (pq_oetf(200.0) * 1023.0).round() as u16;
    assert!(
        code_r.abs_diff(exp_code) <= 1,
        "PQ White backdrop must map to 200 nits code {exp_code}, got {code_r}"
    );
}

#[test]
fn channel_view_modes_isolate_rgba_respect_exposure_and_bypass_backdrop_for_alpha() {
    let Some(gpu) = gpu() else { return };
    let mut session = new_session(&gpu);
    let source = FlatRgba16FTileSource::from_f32_pixels(
        1,
        1,
        &[[0.1_f32, 0.4, 0.8, 0.25]],
        ColorInfo::srgb(),
    );
    let expect_gray = |v: f32| {
        let b = (srgb_oetf(v) * 255.0).round() as u8;
        [b, b, b, 255]
    };

    for (view, val, label) in [
        (ColorChannelView::Red, 0.1_f32, "Red channel"),
        (ColorChannelView::Green, 0.4, "Green channel"),
        (ColorChannelView::Blue, 0.8, "Blue channel"),
    ] {
        let frame = render_single(
            &mut session,
            SingleDrawSpec::new(&source, 1, 1, 40),
            &RenderEffects {
                channel_view: view,
                ..RenderEffects::default()
            },
        );
        assert_rgba_close(rgba_at(&frame, 0, 0), expect_gray(val), 2, label);
    }

    // R/G/B reflect exposure EV and HDR tone mapping before OETF.
    let green_plus1 = render_single(
        &mut session,
        SingleDrawSpec::new(&source, 1, 1, 40),
        &RenderEffects {
            channel_view: ColorChannelView::Green,
            adjustments: ImageAdjustments {
                exposure_ev: 1.0,
                ..ImageAdjustments::default()
            },
            tone_map_operator: ToneMapOperator::Bt2408,
            ..RenderEffects::default()
        },
    );
    assert_rgba_close(
        rgba_at(&green_plus1, 0, 0),
        expect_gray(0.8),
        2,
        "Green channel +1 EV",
    );

    // Alpha outputs linear grayscale (0.25 -> 64), ignoring backdrop, exposure, invert, and LUT.
    let invert_lut = bake_lut(202, 33, |[r, g, b]| [1.0 - r, 1.0 - g, 1.0 - b]);
    session
        .set_monitor_lut_3d(Some(invert_lut))
        .expect("upload invert LUT");
    let alpha = render_single(
        &mut session,
        SingleDrawSpec::new(&source, 1, 1, 40).with_backdrop(true, [1.0, 0.0, 0.0, 1.0]),
        &RenderEffects {
            channel_view: ColorChannelView::Alpha,
            transparency_bg_mode: TransparencyBgMode::White,
            apply_monitor_lut: true,
            adjustments: ImageAdjustments {
                exposure_ev: 3.0,
                invert: true,
                ..ImageAdjustments::default()
            },
            ..RenderEffects::default()
        },
    );
    assert_rgba_close(
        rgba_at(&alpha, 0, 0),
        [64, 64, 64, 255],
        1,
        "Alpha ignores backdrop, exposure, invert, and LUT",
    );

    // Rgba8Unorm alpha outputs raw linear alpha; Red runs sRGB EOTF -> OETF.
    let rgba8_src = FlatRgbaTileSource {
        width: 1,
        height: 1,
        rgba8: vec![250, 10, 20, 128],
    };
    let alpha8 = render_single(
        &mut session,
        SingleDrawSpec::new(&rgba8_src, 1, 1, 41).with_backdrop(true, [0.0, 1.0, 0.0, 1.0]),
        &RenderEffects {
            channel_view: ColorChannelView::Alpha,
            transparency_bg_mode: TransparencyBgMode::Checkerboard,
            ..RenderEffects::default()
        },
    );
    assert_rgba_close(
        rgba_at(&alpha8, 0, 0),
        [128, 128, 128, 255],
        1,
        "Rgba8 Alpha linear grayscale",
    );
    let expected_r = (srgb_oetf(srgb_eotf(250.0 / 255.0)) * 255.0).round() as u8;
    let red8 = render_single(
        &mut session,
        SingleDrawSpec::new(&rgba8_src, 1, 1, 41),
        &RenderEffects {
            channel_view: ColorChannelView::Red,
            ..RenderEffects::default()
        },
    );
    assert_rgba_close(
        rgba_at(&red8, 0, 0),
        [expected_r, expected_r, expected_r, 255],
        2,
        "Rgba8 Red channel",
    );
}
