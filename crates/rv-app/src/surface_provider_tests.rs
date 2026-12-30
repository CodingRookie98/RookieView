// SPDX-License-Identifier: GPL-3.0-only
//! Test-only module: GPU surface provider, tile sources and color-management upload path.
use super::*;
use rv_core::{
    ColorInfo, ColorManagementMode, ColorPrimaries, FormatKind, ImageAdjustments, ImageFilterKind,
    ImageTransform, ReadingMode, ResampleFilterKind, ToneMapOperator, TransferFunction,
};
use rv_render::wgpu_engine::WgpuGpuContext;
use rv_ui::presenter::{SurfaceRenderEffects, SurfaceRenderRequest, ViewportSurfaceProvider};

fn hdr_two_point_zero() -> DecodedImage {
    DecodedImage::from_rgba16f(
        1,
        1,
        // IEEE 754 binary16: 2.0 = 0x4000, 1.0 = 0x3c00.
        vec![0x4000, 0x4000, 0x4000, 0x3c00],
        FormatKind::Hdr,
    )
    .with_color(ColorInfo {
        is_hdr: true,
        ..ColorInfo::srgb()
    })
}

fn rgba8_solid(r: u8, g: u8, b: u8) -> DecodedImage {
    DecodedImage::from_rgba8(1, 1, vec![r, g, b, 255], FormatKind::Png)
}

fn request_for(image: &DecodedImage, primary_id: u64) -> SurfaceRenderRequest<'_> {
    SurfaceRenderRequest {
        primary_id: LoadId::new(primary_id),
        primary: image,
        secondary: None,
        transform: ImageTransform::new(),
        reading_mode: ReadingMode::Single,
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        phys_width: image.width,
        phys_height: image.height,
        filter: ResampleFilterKind::Bilinear,
        is_interacting: false,
        checkerboard: false,
        canvas_bg: 0x202020,
    }
}

fn bgra_rgb(frame: &SurfaceFrame, index: usize) -> [u8; 3] {
    let offset = index * 4;
    [
        frame.bgra8[offset + 2],
        frame.bgra8[offset + 1],
        frame.bgra8[offset],
    ]
}

#[test]
fn surface_tile_source_keeps_rgba16f_words_without_downsampling() {
    let words = vec![
        0x4000, 0x3800, 0x0000, 0x3c00, 0x3c00, 0x4200, 0x3400, 0x3c00,
    ];
    let image =
        DecodedImage::from_rgba16f(2, 1, words.clone(), FormatKind::Hdr).with_color(ColorInfo {
            is_hdr: true,
            ..ColorInfo::srgb()
        });
    let effects = SurfaceRenderEffects::default();
    let owned = prepare_owned_surface(&image, &effects);
    let source = cached_tile_source(&image, owned.as_ref(), false, effects.color_management_mode);
    assert_eq!(source.pixel_format(), TilePixelFormat::Rgba16Float);
    assert!(source.color_info().is_hdr);
    let rect = TileRect {
        key: rv_render::TileKey {
            image_id: 1,
            level: 0,
            col: 0,
            row: 0,
        },
        x: 0,
        y: 0,
        width: 2,
        height: 1,
    };
    let mut out = Vec::new();
    source.read_tile_rgba16f(rect, &mut out);
    assert_eq!(out, words, "Rgba16F words must be copied losslessly");

    let rgba8 = DecodedImage::from_rgba8(1, 1, vec![10, 20, 30, 255], FormatKind::Png);
    let owned8 = prepare_owned_surface(&rgba8, &effects);
    let source8 = cached_tile_source(
        &rgba8,
        owned8.as_ref(),
        false,
        effects.color_management_mode,
    );
    assert_eq!(source8.pixel_format(), TilePixelFormat::Rgba8Unorm);
    let mut out8 = Vec::new();
    source8.read_tile_rgba8(
        TileRect {
            key: rect.key,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        },
        &mut out8,
    );
    assert_eq!(out8, vec![10, 20, 30, 255]);
}

#[test]
fn wgpu_surface_provider_forwards_rgba16f_tone_map_color_and_filter_effects() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping: no local wgpu adapter");
        return;
    };
    let gpu = Arc::new(context);
    let new_provider = || {
        WgpuSurfaceProvider::new(ViewportRenderSession::new(
            Arc::clone(&gpu),
            RenderBudget {
                tile_size_px: 512,
                gpu_cache_bytes: 8 * 1024 * 1024,
            },
        ))
    };

    // 1) Rgba16F HDR 2.0 reaches WGSL un-downsampled and tone-map choice is forwarded.
    let hdr = hdr_two_point_zero();
    let req = request_for(&hdr, 1);
    let mut provider = new_provider();
    let bt2408 = provider
        .render_surface_with_effects(
            &req,
            SurfaceRenderEffects {
                tone_map_operator: ToneMapOperator::Bt2408,
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("BT.2408 HDR surface");
    let reinhard = provider
        .render_surface_with_effects(
            &req,
            SurfaceRenderEffects {
                tone_map_operator: ToneMapOperator::Reinhard,
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("Reinhard HDR surface");
    let bt_px = bgra_rgb(&bt2408, 0);
    let rh_px = bgra_rgb(&reinhard, 0);
    assert!(
        bt_px[0].abs_diff(250) <= 3,
        "BT.2408 2.0 -> 250, got {bt_px:?}"
    );
    assert!(
        rh_px[0].abs_diff(213) <= 3,
        "Reinhard 2.0 -> 213, got {rh_px:?}"
    );
    assert_ne!(bt2408.bgra8, reinhard.bgra8);
    assert_eq!((bt2408.bgra8[3], reinhard.bgra8[3]), (255, 255));
    // Downsampled RGBA8 fallback would clip 2.0 to white (255) for both tone maps.
    assert!(bt_px[0] < 255 && rh_px[0] < 255);

    // 2) Color adjustments are forwarded (Invert on an Rgba8 SDR surface).
    let white = rgba8_solid(255, 255, 255);
    let white_req = request_for(&white, 2);
    let baseline = provider
        .render_surface_with_effects(&white_req, SurfaceRenderEffects::default())
        .expect("baseline white");
    assert_eq!(bgra_rgb(&baseline, 0), [255, 255, 255]);
    let inverted = provider
        .render_surface_with_effects(
            &white_req,
            SurfaceRenderEffects {
                adjustments: ImageAdjustments {
                    invert: true,
                    ..ImageAdjustments::default()
                },
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("inverted surface");
    assert_eq!(
        bgra_rgb(&inverted, 0),
        [0, 0, 0],
        "invert adjustment must be forwarded"
    );

    // 3) ImageFilterKind is forwarded: Soften on a 3x3 white impulse spreads energy.
    let mut pixels = vec![0u8; 3 * 3 * 4];
    for px in pixels.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    pixels[4 * 4..4 * 4 + 4].copy_from_slice(&[255, 255, 255, 255]);
    let impulse = DecodedImage::from_rgba8(3, 3, pixels, FormatKind::Png);
    let impulse_req = request_for(&impulse, 3);
    let sharp = provider
        .render_surface_with_effects(&impulse_req, SurfaceRenderEffects::default())
        .expect("unfiltered impulse");
    let softened = provider
        .render_surface_with_effects(
            &impulse_req,
            SurfaceRenderEffects {
                image_filter: ImageFilterKind::Soften,
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("softened impulse");
    assert_eq!(bgra_rgb(&sharp, 4), [255, 255, 255]);
    let center = bgra_rgb(&softened, 4);
    assert!(
        center[0].abs_diff(64) <= 3,
        "Soften must filter the center impulse to ~64, got {center:?}"
    );
    assert_ne!(sharp.bgra8, softened.bgra8);
}

#[test]
fn wgpu_surface_provider_applies_off_srgb_monitor_management_to_display_p3() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping: no local wgpu adapter");
        return;
    };
    let p3_icc = moxcms::ColorProfile::new_display_p3()
        .encode()
        .unwrap_or_else(|error| panic!("encode P3 ICC: {error}"));
    let adobe_icc = moxcms::ColorProfile::new_adobe_rgb()
        .encode()
        .unwrap_or_else(|error| panic!("encode Adobe RGB ICC: {error}"));
    let raw = vec![180, 120, 60, 255];
    let color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        icc_profile: Some(Arc::from(p3_icc)),
        icc_description: Some("Display P3".to_owned()),
        ..ColorInfo::srgb()
    };
    let image =
        DecodedImage::from_rgba8(1, 1, raw.clone(), FormatKind::Png).with_color(color.clone());
    let req = request_for(&image, 1);
    let gpu = Arc::new(context);
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let effects = |mode, monitor: Option<Vec<u8>>| SurfaceRenderEffects {
        color_management_mode: mode,
        monitor_icc: monitor.map(Arc::from),
        ..SurfaceRenderEffects::default()
    };
    let expected_for = |mode, monitor: Option<&[u8]>| {
        let mut pixels = raw.clone();
        let report =
            rv_image::color::apply_color_management_rgba8(&mut pixels, &color, mode, monitor);
        assert!(report.warning.is_none(), "{report:?}");
        [pixels[0], pixels[1], pixels[2]]
    };
    let off_frame = provider
        .render_surface_with_effects(&req, effects(ColorManagementMode::Off, None))
        .expect("off surface");
    let srgb_frame = provider
        .render_surface_with_effects(&req, effects(ColorManagementMode::Srgb, None))
        .expect("srgb surface");
    let monitor_frame = provider
        .render_surface_with_effects(
            &req,
            effects(ColorManagementMode::Monitor, Some(adobe_icc.clone())),
        )
        .expect("monitor surface");
    let fallback_frame = provider
        .render_surface_with_effects(&req, effects(ColorManagementMode::Monitor, None))
        .expect("monitor fallback surface");

    let off = bgra_rgb(&off_frame, 0);
    let srgb = bgra_rgb(&srgb_frame, 0);
    let monitor = bgra_rgb(&monitor_frame, 0);
    let fallback = bgra_rgb(&fallback_frame, 0);
    let expected_off = expected_for(ColorManagementMode::Off, None);
    let expected_srgb = expected_for(ColorManagementMode::Srgb, None);
    let expected_monitor = expected_for(ColorManagementMode::Monitor, Some(&adobe_icc));
    for (actual, expected, label) in [
        (off, expected_off, "Off"),
        (srgb, expected_srgb, "Srgb"),
        (monitor, expected_monitor, "Monitor"),
        (fallback, expected_srgb, "Monitor fallback"),
    ] {
        for channel in 0..3 {
            assert!(
                actual[channel].abs_diff(expected[channel]) <= 3,
                "{label} channel {channel}: got {actual:?}, expected {expected:?}"
            );
        }
    }
    assert_ne!(
        off, srgb,
        "Display P3 -> sRGB must differ from raw Off pixels"
    );
    assert_ne!(
        srgb, monitor,
        "sRGB target and Adobe RGB monitor target must differ"
    );
    assert_ne!(off, monitor);
    assert_eq!(
        fallback, srgb,
        "unavailable monitor ICC must fail closed to sRGB"
    );
    assert_ne!(fallback, off);
}

#[test]
fn surface_provider_converts_rgba16f_wide_primaries_to_linear_rec709_working_space() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping: no local wgpu adapter");
        return;
    };
    let half = |value: f32| rv_image::color::f32_to_f16(value);
    let raw_words = vec![half(0.2), half(0.8), half(0.1), half(1.0)];
    let p3 = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Linear,
        is_hdr: true,
        ..ColorInfo::srgb()
    };
    let bt709 = ColorInfo {
        primaries: ColorPrimaries::Bt709,
        transfer: TransferFunction::Linear,
        is_hdr: true,
        ..ColorInfo::srgb()
    };
    let converted = rv_image::color::convert_linear_rgba16f_to_rec709(&raw_words, &p3)
        .expect("Display P3 linear RGBA16F has a Rec.709 conversion matrix");
    assert_ne!(
        converted, raw_words,
        "working-space conversion must change wide-gamut samples"
    );
    let p3_image =
        DecodedImage::from_rgba16f(1, 1, raw_words.clone(), FormatKind::Hdr).with_color(p3);
    let raw_709_image =
        DecodedImage::from_rgba16f(1, 1, raw_words, FormatKind::Hdr).with_color(bt709.clone());
    let converted_image =
        DecodedImage::from_rgba16f(1, 1, converted, FormatKind::Hdr).with_color(bt709);
    let gpu = Arc::new(context);
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let p3_req = request_for(&p3_image, 1);
    let raw_req = request_for(&raw_709_image, 2);
    let converted_req = request_for(&converted_image, 3);
    let p3_frame = provider
        .render_surface_with_effects(&p3_req, SurfaceRenderEffects::default())
        .expect("P3 Rgba16F surface");
    let raw_frame = provider
        .render_surface_with_effects(&raw_req, SurfaceRenderEffects::default())
        .expect("raw Rgba16F surface");
    let converted_frame = provider
        .render_surface_with_effects(&converted_req, SurfaceRenderEffects::default())
        .expect("converted Rgba16F surface");
    assert_ne!(
        p3_frame.bgra8, raw_frame.bgra8,
        "wide-gamut Rgba16F must be converted before the WGSL pipeline"
    );
    assert_eq!(
        p3_frame.bgra8, converted_frame.bgra8,
        "P3 Rgba16F output must match explicitly converted linear Rec.709 input"
    );
    assert_ne!(converted_frame.bgra8, raw_frame.bgra8);
}

fn encode_profile(profile: moxcms::ColorProfile, label: &str) -> Vec<u8> {
    profile
        .encode()
        .unwrap_or_else(|error| panic!("encode {label} ICC: {error}"))
}

#[test]
fn recognized_srgb_icc_uses_zero_copy_fast_path_and_renders_identity_sdr() {
    let srgb_icc = encode_profile(moxcms::ColorProfile::new_srgb(), "sRGB");
    let info = rv_image::color::color_info_from_icc_bytes(&srgb_icc);
    assert!(rv_image::color::is_srgb_unchanged_color(&info));
    let pixels = vec![
        10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
    ];
    let image = DecodedImage::from_rgba8(2, 2, pixels.clone(), FormatKind::Png).with_color(info);
    let effects = SurfaceRenderEffects::default();
    assert_eq!(effects.color_management_mode, ColorManagementMode::Srgb);
    assert!(
        prepare_owned_surface(&image, &effects).is_none(),
        "recognized sRGB ICC must remain borrowed in Srgb mode"
    );
    let owned = prepare_owned_surface(&image, &effects);
    let source = cached_tile_source(&image, owned.as_ref(), false, effects.color_management_mode);
    assert!(matches!(source, SurfaceTileSource::Rgba8(_)));
    assert_eq!(
        source.color_info().icc_profile.as_deref(),
        Some(srgb_icc.as_slice())
    );

    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping GPU sRGB fast-path render: no adapter");
        return;
    };
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::new(context),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let req = request_for(&image, 11);
    let frame = provider
        .render_surface_with_effects(&req, effects)
        .expect("sRGB ICC fast-path surface");
    assert!(provider.color_prep.primary.is_none());
    assert_eq!(frame.bgra8.len(), 2 * 2 * 4);
    for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(bgra_rgb(&frame, index), [pixel[0], pixel[1], pixel[2]]);
    }
}

#[test]
fn wide_gamut_color_prep_is_cached_across_pan_and_zoom_frames() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping GPU pan/zoom color cache gate: no adapter");
        return;
    };
    let p3_icc = encode_profile(moxcms::ColorProfile::new_display_p3(), "Display P3");
    let adobe_icc = encode_profile(moxcms::ColorProfile::new_adobe_rgb(), "Adobe RGB");
    let p3_monitor_icc = encode_profile(moxcms::ColorProfile::new_display_p3(), "P3 monitor");
    let (width, height) = (192u32, 128u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend_from_slice(&[
                (30 + x % 200) as u8,
                (40 + y % 180) as u8,
                ((x + y) % 220) as u8,
                255,
            ]);
        }
    }
    let color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        icc_profile: Some(Arc::from(p3_icc)),
        icc_description: Some("Display P3".to_owned()),
        ..ColorInfo::srgb()
    };
    let image = DecodedImage::from_rgba8(width, height, pixels, FormatKind::Png).with_color(color);
    let gpu = Arc::new(context);
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 128,
            gpu_cache_bytes: 32 * 1024 * 1024,
        },
    ));
    let mut req = request_for(&image, 21);
    req.phys_width = width;
    req.phys_height = height;
    let srgb_effects = SurfaceRenderEffects {
        color_management_mode: ColorManagementMode::Srgb,
        ..SurfaceRenderEffects::default()
    };
    let first = provider
        .render_surface_with_effects(&req, srgb_effects.clone())
        .expect("initial wide-gamut frame");
    assert_eq!(first.bgra8.len(), (width * height * 4) as usize);
    assert_eq!(
        provider.color_prep_builds, 1,
        "initial frame builds color prep once"
    );
    assert!(provider.color_prep.primary.is_some());

    // Pan/zoom frames (including filter changes) keep the same image + color identity and
    // must borrow the already prepared owned buffer instead of re-running moxcms per frame.
    for step in 1..=8u32 {
        req.pan_x = -(step as f32) * 7.0;
        req.pan_y = -(step as f32) * 3.5;
        req.zoom = 1.0 + 0.125 * step as f32;
        req.filter = if step % 2 == 0 {
            ResampleFilterKind::Lanczos3
        } else {
            ResampleFilterKind::Bilinear
        };
        req.is_interacting = step % 3 == 0;
        let frame = provider
            .render_surface_with_effects(&req, srgb_effects.clone())
            .unwrap_or_else(|error| panic!("pan/zoom frame {step} failed: {error}"));
        assert_eq!(frame.bgra8.len(), (width * height * 4) as usize);
        assert_eq!(
            provider.color_prep_builds, 1,
            "pan/zoom frame {step} must reuse cached color preparation"
        );
    }

    let monitor_effects = SurfaceRenderEffects {
        color_management_mode: ColorManagementMode::Monitor,
        monitor_icc: Some(Arc::from(adobe_icc)),
        ..SurfaceRenderEffects::default()
    };
    let _ = provider
        .render_surface_with_effects(&req, monitor_effects.clone())
        .expect("monitor frame rebuild");
    assert_eq!(
        provider.color_prep_builds, 2,
        "mode/monitor change rebuilds prep once"
    );
    let _ = provider
        .render_surface_with_effects(&req, monitor_effects)
        .expect("monitor cached frame");
    assert_eq!(
        provider.color_prep_builds, 2,
        "same monitor identity must hit cache"
    );

    let changed_monitor = SurfaceRenderEffects {
        color_management_mode: ColorManagementMode::Monitor,
        monitor_icc: Some(Arc::from(p3_monitor_icc)),
        ..SurfaceRenderEffects::default()
    };
    let _ = provider
        .render_surface_with_effects(&req, changed_monitor)
        .expect("changed monitor identity frame");
    assert_eq!(
        provider.color_prep_builds, 3,
        "different monitor ICC identity rebuilds prep"
    );

    // A replacement image under the same LoadId (new source pixel identity) must rebuild.
    let replacement = DecodedImage::from_rgba8(
        width,
        height,
        [7, 8, 9, 255].repeat((width * height) as usize),
        FormatKind::Png,
    )
    .with_color(ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        icc_profile: Some(Arc::from(encode_profile(
            moxcms::ColorProfile::new_display_p3(),
            "P3 replacement",
        ))),
        ..ColorInfo::srgb()
    });
    let replacement_req = request_for(&replacement, 21);
    let _ = provider
        .render_surface_with_effects(
            &replacement_req,
            SurfaceRenderEffects {
                color_management_mode: ColorManagementMode::Srgb,
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("replacement image frame");
    assert_eq!(
        provider.color_prep_builds, 4,
        "new source pixel identity rebuilds prep"
    );
}

#[test]
fn rgba16f_gpu_modes_match_cpu_fallback_for_wide_primaries_sdr() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping GPU Rgba16F mode parity: no adapter");
        return;
    };
    let adobe_icc = encode_profile(moxcms::ColorProfile::new_adobe_rgb(), "Adobe RGB monitor");
    let half = |value: f32| rv_image::color::f32_to_f16(value);
    let words = vec![half(0.2), half(0.8), half(0.1), half(1.0)];
    let source_color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Linear,
        is_hdr: false,
        ..ColorInfo::srgb()
    };
    let image = DecodedImage::from_rgba16f(1, 1, words, FormatKind::Hdr).with_color(source_color);
    // CPU fallback: to_rgba8_sdr() then apply_color_management_rgba8 with effective color.
    let cpu_sdr = image.to_rgba8_sdr().into_owned();
    assert_eq!(cpu_sdr.len(), 4);
    let effective = rv_image::color::srgb_encoded_fallback_color_info(&image.color);
    assert_eq!(effective.primaries, ColorPrimaries::DisplayP3);
    assert_eq!(effective.transfer, TransferFunction::Srgb);
    assert!(!effective.is_hdr);
    let cpu_expected = |mode: ColorManagementMode, monitor: Option<&[u8]>| -> [u8; 3] {
        let mut pixels = cpu_sdr.clone();
        if mode != ColorManagementMode::Off {
            let _ = rv_image::color::apply_color_management_rgba8(
                &mut pixels,
                &effective,
                mode,
                monitor,
            );
        }
        [pixels[0], pixels[1], pixels[2]]
    };
    let gpu = Arc::new(context);
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let req = request_for(&image, 31);
    let effects = |mode, monitor: Option<Vec<u8>>| SurfaceRenderEffects {
        color_management_mode: mode,
        monitor_icc: monitor.map(Arc::from),
        ..SurfaceRenderEffects::default()
    };
    let off_frame = provider
        .render_surface_with_effects(&req, effects(ColorManagementMode::Off, None))
        .expect("float Off");
    let srgb_frame = provider
        .render_surface_with_effects(&req, effects(ColorManagementMode::Srgb, None))
        .expect("float Srgb");
    let monitor_frame = provider
        .render_surface_with_effects(
            &req,
            effects(ColorManagementMode::Monitor, Some(adobe_icc.clone())),
        )
        .expect("float Monitor");
    let fallback_frame = provider
        .render_surface_with_effects(&req, effects(ColorManagementMode::Monitor, None))
        .expect("float Monitor fallback");
    assert_eq!(
        provider.color_prep_builds, 4,
        "each mode transition rebuilds once"
    );

    let actual_off = bgra_rgb(&off_frame, 0);
    let actual_srgb = bgra_rgb(&srgb_frame, 0);
    let actual_monitor = bgra_rgb(&monitor_frame, 0);
    let actual_fallback = bgra_rgb(&fallback_frame, 0);
    let expected_off = cpu_expected(ColorManagementMode::Off, None);
    let expected_srgb = cpu_expected(ColorManagementMode::Srgb, None);
    let expected_monitor = cpu_expected(ColorManagementMode::Monitor, Some(&adobe_icc));
    let expected_fallback = cpu_expected(ColorManagementMode::Monitor, None);
    let check = |actual: [u8; 3], expected: [u8; 3], tolerance: u8, label: &str| {
        for channel in 0..3 {
            assert!(
                actual[channel].abs_diff(expected[channel]) <= tolerance,
                "{label}: channel {channel} GPU {actual:?} vs CPU fallback {expected:?} (tol {tolerance})"
            );
        }
    };
    check(actual_off, expected_off, 2, "Rgba16F Off");
    check(actual_srgb, expected_srgb, 4, "Rgba16F Srgb");
    check(actual_monitor, expected_monitor, 6, "Rgba16F Monitor");
    check(
        actual_fallback,
        expected_fallback,
        4,
        "Rgba16F Monitor fallback",
    );
    assert_ne!(actual_off, actual_srgb, "Off must skip the Rec.709 matrix");
    assert_ne!(
        actual_srgb, actual_monitor,
        "Monitor must apply the monitor profile"
    );
    assert_ne!(actual_off, actual_monitor);
    for channel in 0..3 {
        assert!(
            actual_srgb[channel].abs_diff(actual_fallback[channel]) <= 2,
            "unavailable monitor must fail closed to sRGB path: {actual_srgb:?} vs {actual_fallback:?}"
        );
    }
}

#[test]
fn rgba16f_hdr_monitor_applies_profile_after_tone_mapping() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping HDR monitor post-tone-map test: no adapter");
        return;
    };
    let adobe_icc = encode_profile(moxcms::ColorProfile::new_adobe_rgb(), "Adobe RGB monitor");
    let half = |value: f32| rv_image::color::f32_to_f16(value);
    let image = DecodedImage::from_rgba16f(
        1,
        1,
        vec![half(1.5), half(0.8), half(0.1), half(1.0)],
        FormatKind::Hdr,
    )
    .with_color(ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        transfer: TransferFunction::Linear,
        is_hdr: true,
        ..ColorInfo::srgb()
    });
    let gpu = Arc::new(context);
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::clone(&gpu),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let req = request_for(&image, 41);
    let srgb_frame = provider
        .render_surface_with_effects(
            &req,
            SurfaceRenderEffects {
                color_management_mode: ColorManagementMode::Srgb,
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("HDR Srgb frame");
    let monitor_frame = provider
        .render_surface_with_effects(
            &req,
            SurfaceRenderEffects {
                color_management_mode: ColorManagementMode::Monitor,
                monitor_icc: Some(Arc::from(adobe_icc.clone())),
                ..SurfaceRenderEffects::default()
            },
        )
        .expect("HDR Monitor frame");
    let srgb = bgra_rgb(&srgb_frame, 0);
    let mut expected_rgba = vec![srgb[0], srgb[1], srgb[2], 255];
    let report = rv_image::color::apply_color_management_rgba8(
        &mut expected_rgba,
        &ColorInfo::srgb(),
        ColorManagementMode::Monitor,
        Some(&adobe_icc),
    );
    assert_eq!(
        report.outcome,
        rv_image::color::ColorTransformOutcome::ConvertedMonitor
    );
    let actual = bgra_rgb(&monitor_frame, 0);
    let expected = [expected_rgba[0], expected_rgba[1], expected_rgba[2]];
    // 33^3 Rgba16Float 3D LUT trilinear sampling vs 8-bit moxcms CPU reference allows <= 1 LSB.
    for channel in 0..3 {
        assert!(
            actual[channel].abs_diff(expected[channel]) <= 1,
            "Monitor profile after tone-map channel {channel}: got {actual:?}, expected {expected:?}"
        );
    }
    assert_ne!(actual, srgb);
}

#[test]
fn monitor_lut_3d_caches_per_icc_and_keeps_checkerboard_clean() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping monitor LUT checkerboard test: no adapter");
        return;
    };
    let adobe_icc = encode_profile(moxcms::ColorProfile::new_adobe_rgb(), "Adobe RGB monitor");
    let transparent =
        DecodedImage::from_rgba8(16, 16, [0, 0, 0, 0].repeat(16 * 16), FormatKind::Png);
    let mut req = request_for(&transparent, 51);
    req.checkerboard = true;
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::new(context),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let srgb_frame = provider
        .render_surface_with_effects(&req, SurfaceRenderEffects::default())
        .expect("sRGB checkerboard");
    let monitor_effects = SurfaceRenderEffects {
        color_management_mode: ColorManagementMode::Monitor,
        monitor_icc: Some(Arc::from(adobe_icc)),
        ..SurfaceRenderEffects::default()
    };
    let mon_first = provider
        .render_surface_with_effects(&req, monitor_effects.clone())
        .expect("monitor checkerboard first");
    let mon_second = provider
        .render_surface_with_effects(&req, monitor_effects)
        .expect("monitor checkerboard second");
    assert_eq!(
        provider.monitor_lut_builds, 1,
        "identical monitor ICC must reuse cached 33^3 3D LUT"
    );
    assert_eq!(
        srgb_frame.bgra8, mon_first.bgra8,
        "checkerboard backing must not be tinted by monitor 3D LUT"
    );
    assert_eq!(mon_first.bgra8, mon_second.bgra8);
}

#[test]
fn evict_image_and_release_offscreen_target_clear_prepared_color_cache() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping color cache eviction test: no adapter");
        return;
    };
    let p3_icc = encode_profile(moxcms::ColorProfile::new_display_p3(), "Display P3");
    let color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        icc_profile: Some(Arc::from(p3_icc)),
        icc_description: Some("Display P3".to_owned()),
        ..ColorInfo::srgb()
    };
    let primary =
        DecodedImage::from_rgba8(16, 16, [200, 100, 50, 255].repeat(256), FormatKind::Png)
            .with_color(color.clone());
    let secondary =
        DecodedImage::from_rgba8(16, 16, [50, 100, 200, 255].repeat(256), FormatKind::Png)
            .with_color(color);
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::new(context),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    let mut req = request_for(&primary, 61);
    req.reading_mode = ReadingMode::DualLtr {
        cover_separate: false,
    };
    req.secondary = Some((LoadId::new(62), &secondary));
    req.phys_width = 64;
    req.phys_height = 32;
    let _ = provider
        .render_surface_with_effects(&req, SurfaceRenderEffects::default())
        .expect("dual spread color prep");
    assert_eq!(provider.color_prep_byte_len(), 16 * 16 * 4 * 2);

    provider.evict_image(LoadId::new(62));
    assert_eq!(
        provider.color_prep_byte_len(),
        16 * 16 * 4,
        "evicting secondary must release secondary prepared buffer"
    );
    provider.release_offscreen_target();
    assert_eq!(
        provider.color_prep_byte_len(),
        0,
        "release_offscreen_target must drop remaining prepared color buffers"
    );
}

#[test]
fn wide_gamut_rgba16f_uses_gpu_gamut_matrix_with_zero_cpu_prep() {
    let half = |value: f32| rv_image::color::f32_to_f16(value);
    for primaries in [
        ColorPrimaries::DisplayP3,
        ColorPrimaries::AdobeRgb,
        ColorPrimaries::Bt2020,
    ] {
        let image = DecodedImage::from_rgba16f(
            4,
            4,
            [half(0.4), half(0.6), half(0.2), half(1.0)].repeat(16),
            FormatKind::Hdr,
        )
        .with_color(ColorInfo {
            primaries,
            transfer: TransferFunction::Linear,
            is_hdr: true,
            ..ColorInfo::srgb()
        });
        let effects = SurfaceRenderEffects::default();
        assert!(
            prepare_owned_surface(&image, &effects).is_none(),
            "wide-gamut Rgba16F ({primaries:?}) must require zero CPU prep copy"
        );
        let source = cached_tile_source(&image, None, false, ColorManagementMode::Srgb);
        assert_eq!(
            source.gamut_matrix(),
            rv_image::color::primaries_to_rec709_matrix(primaries)
        );
        assert!(source.gamut_matrix().is_some());
        let off_source = cached_tile_source(&image, None, false, ColorManagementMode::Off);
        assert!(off_source.gamut_matrix().is_none());
    }
}

#[test]
fn oversized_rgba8_icc_degrades_to_on_demand_tile_conversion() {
    let Ok(context) = WgpuGpuContext::new() else {
        eprintln!("[rv-app surface test] skipping on-demand tile ICC test: no adapter");
        return;
    };
    let p3_icc = encode_profile(moxcms::ColorProfile::new_display_p3(), "Display P3");
    let raw = [180_u8, 120, 60, 255].repeat(16 * 16);
    let color = ColorInfo {
        primaries: ColorPrimaries::DisplayP3,
        icc_profile: Some(Arc::from(p3_icc)),
        icc_description: Some("Display P3".to_owned()),
        ..ColorInfo::srgb()
    };
    let image =
        DecodedImage::from_rgba8(16, 16, raw.clone(), FormatKind::Png).with_color(color.clone());
    let mut provider = WgpuSurfaceProvider::new(ViewportRenderSession::new(
        Arc::new(context),
        RenderBudget {
            tile_size_px: 512,
            gpu_cache_bytes: 8 * 1024 * 1024,
        },
    ));
    provider.set_color_prep_budget_bytes(8);
    let req = request_for(&image, 71);
    let frame = provider
        .render_surface_with_effects(&req, SurfaceRenderEffects::default())
        .expect("on-demand tile ICC surface");
    assert_eq!(provider.color_prep_byte_len(), 0);
    assert!(provider.color_prep.primary_on_demand);

    let mut expected = raw;
    let _ = rv_image::color::apply_color_management_rgba8(
        &mut expected,
        &color,
        ColorManagementMode::Srgb,
        None,
    );
    let actual = bgra_rgb(&frame, 0);
    for ch in 0..3 {
        assert!(
            actual[ch].abs_diff(expected[ch]) <= 2,
            "on-demand tile ICC channel {ch}: got {actual:?}, expected {:?}",
            &expected[..3]
        );
    }
}
