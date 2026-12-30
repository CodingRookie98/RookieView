// SPDX-License-Identifier: GPL-3.0-only
//! GPU offscreen regression tests for R1 P1 #3: transparent backdrop modes (`Checkerboard`,
//! `ThemeBg`, `White`, `Black`), translucent foreground linear-light blending, and letterbox
//! `clear_color` under `ScRgbLinear` (`Rgba16Float`) and `Hdr10Pq` (`Rgb10a2Unorm`).

use std::sync::Arc;

use rv_core::{ColorInfo, ImageTransform, ResampleFilterKind, TransparencyBgMode, half_to_f32};
use rv_render::RenderBudget;
use rv_render::effects::{OutputColorSpace, RenderEffects};
use rv_render::tile_cache::ViewportRect;
use rv_render::tile_source::FlatRgbaTileSource;
use rv_render::wgpu_engine::{PageLayer, RenderScene, ViewportRenderSession, WgpuGpuContext};

fn srgb_to_linear_ref(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn pq_oetf_ref(nits: f64) -> f64 {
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
    ((c1 + c2 * xm1) / (1.0 + c3 * xm1))
        .clamp(0.0, 1.0)
        .powf(m2)
}

fn decode_rgba16f_px(bytes: &[u8], width: u32, x: u32, y: u32) -> [f32; 4] {
    let idx = ((y * width + x) * 8) as usize;
    [
        half_to_f32(u16::from_le_bytes([bytes[idx], bytes[idx + 1]])),
        half_to_f32(u16::from_le_bytes([bytes[idx + 2], bytes[idx + 3]])),
        half_to_f32(u16::from_le_bytes([bytes[idx + 4], bytes[idx + 5]])),
        half_to_f32(u16::from_le_bytes([bytes[idx + 6], bytes[idx + 7]])),
    ]
}

fn decode_rgb10a2_px(bytes: &[u8], width: u32, x: u32, y: u32) -> [u16; 3] {
    let idx = ((y * width + x) * 4) as usize;
    let v = u32::from_le_bytes([bytes[idx], bytes[idx + 1], bytes[idx + 2], bytes[idx + 3]]);
    [
        (v & 0x3ff) as u16,
        ((v >> 10) & 0x3ff) as u16,
        ((v >> 20) & 0x3ff) as u16,
    ]
}

struct BackdropCase<'a> {
    image_rgba: [u8; 4],
    page_w: u32,
    vp_w: u32,
    vp_h: u32,
    clear_srgb: [f32; 4],
    effects: &'a RenderEffects,
    format: wgpu::TextureFormat,
}

fn render_backdrop(gpu: &Arc<WgpuGpuContext>, case: BackdropCase<'_>) -> Vec<u8> {
    let mut session = ViewportRenderSession::new(
        Arc::clone(gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    );
    let src = FlatRgbaTileSource {
        width: case.page_w,
        height: case.vp_h,
        rgba8: case.image_rgba.repeat((case.page_w * case.vp_h) as usize),
    };
    let _ = ColorInfo::srgb();
    match session.render_frame_to_format(
        &RenderScene {
            viewport_width: case.vp_w,
            viewport_height: case.vp_h,
            filter: ResampleFilterKind::Bilinear,
            is_interacting: false,
            checkerboard: true,
            checkerboard_size_px: 8.0,
            clear_color: case.clear_srgb,
            pages: &[PageLayer {
                image_id: 700,
                image_width: case.page_w,
                image_height: case.vp_h,
                target_rect: ViewportRect {
                    x: 0.0,
                    y: 0.0,
                    width: case.page_w as f32,
                    height: case.vp_h as f32,
                },
                zoom: 1.0,
                offset_x: 0.0,
                offset_y: 0.0,
                transform: ImageTransform::new(),
                source: &src,
            }],
        },
        case.effects,
        case.format,
    ) {
        Ok(frame) => frame.bytes,
        Err(err) => panic!("render_frame_to_format failed: {err}"),
    }
}

#[test]
fn scrgb_linear_encodes_checkerboard_theme_bg_and_clear_color_in_linear_nits() {
    let Ok(gpu) = WgpuGpuContext::new() else {
        eprintln!("[v050 hdr backdrop] skipping GPU test: no local adapter");
        return;
    };
    let gpu = Arc::new(gpu);
    let sdr_white_nits = 200.0_f32;
    let scale = f64::from(sdr_white_nits) / 80.0; // 2.5
    let dark_theme_srgb = 32.0_f32 / 255.0;
    let clear_srgb = [dark_theme_srgb, dark_theme_srgb, dark_theme_srgb, 1.0];

    let checker_fx = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        transparency_bg_mode: TransparencyBgMode::Checkerboard,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits);
    let checker = render_backdrop(
        &gpu,
        BackdropCase {
            image_rgba: [0, 0, 0, 0],
            page_w: 16,
            vp_w: 16,
            vp_h: 8,
            clear_srgb,
            effects: &checker_fx,
            format: wgpu::TextureFormat::Rgba16Float,
        },
    );
    let exp_light = srgb_to_linear_ref(0.76) * scale;
    let exp_dark = srgb_to_linear_ref(0.56) * scale;
    let got_light = decode_rgba16f_px(&checker, 16, 0, 0);
    let got_dark = decode_rgba16f_px(&checker, 16, 8, 0);
    assert!(
        (f64::from(got_light[0]) - exp_light).abs() <= 5e-3,
        "scRGB light checker got {} expected {exp_light}",
        got_light[0]
    );
    assert!(
        (f64::from(got_dark[0]) - exp_dark).abs() <= 5e-3,
        "scRGB dark checker got {} expected {exp_dark}",
        got_dark[0]
    );

    // Viewport 24px wide with 16px page: x=0 is ThemeBg backdrop, x=20 is pass clear_color.
    let theme_fx = RenderEffects {
        output_color_space: OutputColorSpace::ScRgbLinear,
        transparency_bg_mode: TransparencyBgMode::ThemeBg,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits);
    let theme = render_backdrop(
        &gpu,
        BackdropCase {
            image_rgba: [0, 0, 0, 0],
            page_w: 16,
            vp_w: 24,
            vp_h: 8,
            clear_srgb,
            effects: &theme_fx,
            format: wgpu::TextureFormat::Rgba16Float,
        },
    );
    let exp_theme = srgb_to_linear_ref(f64::from(dark_theme_srgb)) * scale;
    let got_theme = decode_rgba16f_px(&theme, 24, 0, 0);
    let got_clear = decode_rgba16f_px(&theme, 24, 20, 0);
    assert!(
        (f64::from(got_theme[0]) - exp_theme).abs() <= 2e-3,
        "scRGB ThemeBg got {} expected {exp_theme} (must not be raw sRGB ~0.1255)",
        got_theme[0]
    );
    assert!(
        (f64::from(got_clear[0]) - exp_theme).abs() <= 2e-3,
        "scRGB clear_color got {} expected {exp_theme}",
        got_clear[0]
    );
    assert!(
        (got_theme[0] - got_clear[0]).abs() <= 1e-3,
        "ThemeBg and letterbox clear_color must match seamlessly"
    );

    // 50% opaque white over dark ThemeBg blends in linear light (not post-encoding).
    let half_white = render_backdrop(
        &gpu,
        BackdropCase {
            image_rgba: [255, 255, 255, 128],
            page_w: 16,
            vp_w: 16,
            vp_h: 8,
            clear_srgb,
            effects: &theme_fx,
            format: wgpu::TextureFormat::Rgba16Float,
        },
    );
    let a = 128.0_f64 / 255.0;
    let exp_blend = (srgb_to_linear_ref(f64::from(dark_theme_srgb)) * (1.0 - a) + a) * scale;
    let got_blend = decode_rgba16f_px(&half_white, 16, 0, 0);
    assert!(
        (f64::from(got_blend[0]) - exp_blend).abs() <= 5e-3,
        "scRGB translucent blend got {} expected {exp_blend}",
        got_blend[0]
    );
}

#[test]
fn hdr10_pq_encodes_checkerboard_theme_bg_white_and_clear_color_consistently() {
    let Ok(gpu) = WgpuGpuContext::new() else {
        eprintln!("[v050 hdr backdrop] skipping GPU test: no local adapter");
        return;
    };
    let gpu = Arc::new(gpu);
    let sdr_white_nits = 200.0_f64;
    let dark_theme_srgb = 32.0_f32 / 255.0;
    let clear_srgb = [dark_theme_srgb, dark_theme_srgb, dark_theme_srgb, 1.0];

    let theme_fx = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        transparency_bg_mode: TransparencyBgMode::ThemeBg,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits as f32);
    let theme = render_backdrop(
        &gpu,
        BackdropCase {
            image_rgba: [0, 0, 0, 0],
            page_w: 16,
            vp_w: 24,
            vp_h: 8,
            clear_srgb,
            effects: &theme_fx,
            format: wgpu::TextureFormat::Rgb10a2Unorm,
        },
    );
    let exp_theme_code =
        (pq_oetf_ref(srgb_to_linear_ref(f64::from(dark_theme_srgb)) * sdr_white_nits) * 1023.0)
            .round() as u16;
    let got_theme = decode_rgb10a2_px(&theme, 24, 0, 0);
    let got_clear = decode_rgb10a2_px(&theme, 24, 20, 0);
    for c in 0..3 {
        assert!(
            got_theme[c].abs_diff(exp_theme_code) <= 2,
            "PQ ThemeBg ch{c} got {} expected {exp_theme_code}",
            got_theme[c]
        );
        assert!(
            got_clear[c].abs_diff(exp_theme_code) <= 2,
            "PQ clear_color ch{c} got {} expected {exp_theme_code}",
            got_clear[c]
        );
    }

    let checker_fx = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        transparency_bg_mode: TransparencyBgMode::Checkerboard,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits as f32);
    let checker = render_backdrop(
        &gpu,
        BackdropCase {
            image_rgba: [0, 0, 0, 0],
            page_w: 16,
            vp_w: 16,
            vp_h: 8,
            clear_srgb,
            effects: &checker_fx,
            format: wgpu::TextureFormat::Rgb10a2Unorm,
        },
    );
    let exp_light_code =
        (pq_oetf_ref(srgb_to_linear_ref(0.76) * sdr_white_nits) * 1023.0).round() as u16;
    let got_light = decode_rgb10a2_px(&checker, 16, 0, 0);
    assert!(
        got_light[0].abs_diff(exp_light_code) <= 2,
        "PQ light checker got {} expected {exp_light_code}",
        got_light[0]
    );

    let white_fx = RenderEffects {
        output_color_space: OutputColorSpace::Hdr10Pq,
        transparency_bg_mode: TransparencyBgMode::White,
        ..RenderEffects::default()
    }
    .with_sdr_white_nits(sdr_white_nits as f32);
    let white = render_backdrop(
        &gpu,
        BackdropCase {
            image_rgba: [0, 0, 0, 0],
            page_w: 16,
            vp_w: 16,
            vp_h: 8,
            clear_srgb,
            effects: &white_fx,
            format: wgpu::TextureFormat::Rgb10a2Unorm,
        },
    );
    let exp_white_code = (pq_oetf_ref(sdr_white_nits) * 1023.0).round() as u16;
    let got_white = decode_rgb10a2_px(&white, 16, 0, 0);
    assert!(
        got_white[0].abs_diff(exp_white_code) <= 2,
        "PQ White backdrop got {} expected {exp_white_code}",
        got_white[0]
    );
}
