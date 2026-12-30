// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 T-3 contracts: shortcuts, capture pipeline, clipboard payloads, rename flow,
//! context menu quick bar, and localized copy.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    ClipboardEntry, ClipboardItem, ExternalPaths, Image as GpuiImage,
    ImageFormat as GpuiImageFormat,
};
use rv_core::{
    AppConfig, ColorInfo, ColorManagementMode, Command, DecodedImage, Effect, EscAction,
    FormatKind, ImageAdjustments, ImageError, ImageFilterKind, ImageTransform, InputProfile,
    LoadId, OsdHint, PixelBuffer, ReadingMode, RenameFilenameError, ResampleFilterKind,
    ToneMapOperator, ViewerSession,
};
use rv_ui::capture::{
    CapturedRgba8, bgra_frame_to_rgba8, capture_primary_frame, compose_visible_cpu,
    decoded_has_transparency, process_decoded_to_rgba8, render_primary_cpu_rgba8,
    suggest_visible_save_name, surface_effects_from_snapshot, visible_geometry,
    visible_prompt_directory,
};
use rv_ui::clipboard_flow::{
    ClipboardPayload, classify_clipboard_item, format_kind_for_clipboard_image,
};
use rv_ui::i18n::Translator;
use rv_ui::presenter::{
    GpuiFramePresenter, SurfaceFrame, SurfaceRenderEffects, SurfaceRenderRequest,
    ViewportSurfaceProvider,
};
use rv_ui::rename_flow::{RenameDialog, RenameKeyOutcome, apply_rename_key};
use rv_ui::title::{format_window_title, format_window_title_localized};
use rv_ui::{InputAction, InputRouter, UiAction, UiModalKind};

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-3,
        "expected {expected}, got {actual}"
    );
}

fn no_color(_: &mut [u8], _: &ColorInfo, _: ColorManagementMode, _: Option<&[u8]>) {}

fn identity_transform(
    _: ImageTransform,
    width: u32,
    height: u32,
    bytes: &[u8],
) -> Result<(u32, u32, Vec<u8>), ImageError> {
    Ok((width, height, bytes.to_vec()))
}

fn image_from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> DecodedImage {
    DecodedImage::from_rgba8(width, height, pixels, FormatKind::Png)
}

#[test]
fn v040_shortcuts_map_in_both_profiles_and_slideshow_keys_are_shared() {
    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let router = InputRouter::new(profile, EscAction::ExitApp);
        assert_eq!(
            router.map_ui_action("c", true, false, false),
            Some(UiAction::CopyImageToClipboard),
            "Ctrl+C must copy the image in {profile:?}"
        );
        assert_eq!(
            router.map_ui_action("C", true, false, true),
            Some(UiAction::CopyImagePathToClipboard),
            "Ctrl+Shift+C must copy the file path in {profile:?}"
        );
        assert_eq!(
            router.map_ui_action("V", true, false, false),
            Some(UiAction::PasteFromClipboard),
            "Ctrl+V must paste from the clipboard in {profile:?}"
        );
        assert_eq!(
            router.map_ui_action("S", true, true, false),
            Some(UiAction::SaveVisibleImage),
            "Ctrl+Alt+S must save the visible view in {profile:?}"
        );
        assert_eq!(
            router.map_ui_action("F2", false, false, false),
            Some(UiAction::OpenModal(UiModalKind::Rename)),
            "F2 must open rename in {profile:?}"
        );
        assert_eq!(
            router.map_ui_action("f2", false, false, false),
            Some(UiAction::OpenModal(UiModalKind::Rename)),
            "lowercase f2 must open rename in {profile:?}"
        );
        assert_eq!(
            router.map_ui_action("e", true, false, false),
            Some(UiAction::OpenExternalEditor),
            "Ctrl+E must launch the configured editor in {profile:?}"
        );
        for interval in 1_u8..=9 {
            assert_eq!(
                router.map_key(&interval.to_string(), true, false, false, false),
                Some(InputAction::Single(Command::SlideshowStart {
                    interval_secs: interval
                })),
                "Ctrl+{interval} must start slideshow in {profile:?}"
            );
        }
        assert_eq!(
            router.map_key("0", true, false, false, false),
            Some(InputAction::Single(Command::SlideshowStop)),
            "Ctrl+0 must stop slideshow in {profile:?}"
        );
        // Unsupported modifier combinations stay unbound.
        assert_eq!(router.map_ui_action("v", true, false, true), None);
        assert_eq!(router.map_ui_action("s", true, true, true), None);
        assert_eq!(router.map_ui_action("f2", false, false, true), None);
        assert_eq!(router.map_ui_action("c", true, true, false), None);
        assert_eq!(
            router.map_key("1", true, false, true, false),
            None,
            "Ctrl+Shift+1 must not start slideshow"
        );
    }
}

#[test]
fn surface_effects_follow_snapshot_and_monitor_icc_is_mode_gated() {
    let mut session = ViewerSession::with_config(AppConfig {
        image_filter: ImageFilterKind::Soften,
        tone_map_operator: ToneMapOperator::Reinhard,
        color_management_mode: ColorManagementMode::Monitor,
        ..AppConfig::default()
    });
    let _ = session.dispatch(Command::SetImageAdjustments(ImageAdjustments {
        brightness: 12.0,
        invert: true,
        ..ImageAdjustments::default()
    }));
    let icc: Arc<[u8]> = Arc::from(vec![1_u8, 2, 3]);
    let effects = surface_effects_from_snapshot(&session.snapshot(), Some(Arc::clone(&icc)));
    assert_eq!(effects.image_filter, ImageFilterKind::Soften);
    assert_eq!(effects.tone_map_operator, ToneMapOperator::Reinhard);
    assert_eq!(effects.color_management_mode, ColorManagementMode::Monitor);
    assert_eq!(effects.adjustments.brightness, 12.0);
    assert!(effects.adjustments.invert);
    assert_eq!(effects.monitor_icc.as_deref(), Some(&[1_u8, 2, 3][..]));

    let srgb_session = ViewerSession::with_config(AppConfig::default());
    let srgb_effects = surface_effects_from_snapshot(&srgb_session.snapshot(), Some(icc));
    assert_eq!(
        srgb_effects.color_management_mode,
        ColorManagementMode::Srgb
    );
    assert!(
        srgb_effects.monitor_icc.is_none(),
        "monitor ICC must be dropped outside Monitor mode"
    );
}

#[test]
fn visible_geometry_matches_shell_render_formulas() {
    let list = rv_core::DocumentList::from_paths(vec![PathBuf::from("a.png")], Some(0));
    let (mut session, init) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Effect::Decode { id, .. } = init[0] else {
        panic!("expected decode");
    };
    assert!(session.on_decoded(
        id,
        Ok(Arc::new(image_from_rgba(400, 300, vec![0; 480_000])))
    ));
    let _ = session.dispatch(Command::ViewResize {
        width: 800.0,
        height: 600.0,
    });
    let _ = session.dispatch(Command::ViewZoomTo(3.0));
    let _ = session.dispatch(Command::ViewPanBy {
        dx: 50.0,
        dy: -40.0,
    });
    let snap = session.snapshot();
    let (offset_x, offset_y) = snap.viewport.offset();
    let zoom = snap.viewport.zoom();
    let geom = visible_geometry(&snap, 800.0, 600.0, 1.5);
    assert_eq!(geom.phys_width, 1200);
    assert_eq!(geom.phys_height, 900);
    approx(geom.zoom, zoom * 1.5);
    approx(geom.pan_x, offset_x * 1.5);
    approx(geom.pan_y, offset_y * 1.5);
}

#[test]
fn visible_save_suggestions_use_disk_parent_or_current_dir_and_png_extension() {
    let list = rv_core::DocumentList::from_paths(vec![PathBuf::from("album/photo.jpg")], Some(0));
    let (session, _) = ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let snap = session.snapshot();
    assert_eq!(suggest_visible_save_name(&snap), "photo-visible.png");
    assert_eq!(
        visible_prompt_directory(&snap),
        PathBuf::from("album"),
        "disk images prompt inside their parent directory"
    );

    let mut memory_session = ViewerSession::with_config(AppConfig::default());
    let _ = memory_session.dispatch(Command::OpenMemoryImage {
        image: Arc::new(image_from_rgba(1, 1, vec![1, 2, 3, 4])),
        label: "Clipboard image".to_owned(),
    });
    let memory_snap = memory_session.snapshot();
    assert_eq!(
        suggest_visible_save_name(&memory_snap),
        "Clipboard image-visible.png"
    );
    assert_eq!(
        visible_prompt_directory(&memory_snap),
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    );
}

#[test]
fn memory_image_window_title_uses_localized_label_while_disk_and_empty_titles_stay_unchanged() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");

    let mut memory = ViewerSession::with_config(AppConfig::default());
    let _ = memory.dispatch(Command::OpenMemoryImage {
        image: Arc::new(image_from_rgba(1, 1, vec![1, 2, 3, 4])),
        label: en.t("clipboard-pasted-image-label"),
    });
    let snap = memory.snapshot();
    assert_eq!(
        format_window_title_localized(&snap, "0.3.2", &en),
        "Clipboard image — RookieView 0.3.2"
    );
    assert_eq!(
        format_window_title(&snap, "0.3.2"),
        "Clipboard image — RookieView 0.3.2"
    );

    let mut zh_memory = ViewerSession::with_config(AppConfig::default());
    let _ = zh_memory.dispatch(Command::OpenMemoryImage {
        image: Arc::new(image_from_rgba(1, 1, vec![1, 2, 3, 4])),
        label: zh.t("clipboard-pasted-image-label"),
    });
    let zh_snap = zh_memory.snapshot();
    assert_eq!(
        format_window_title_localized(&zh_snap, "0.3.2", &zh),
        "剪贴板图像 — RookieView 0.3.2"
    );

    let empty = ViewerSession::empty();
    assert_eq!(
        format_window_title(&empty.snapshot(), "0.3.2"),
        "RookieView 0.3.2",
        "empty state keeps the bare app/version title"
    );
}

#[test]
fn decoded_has_transparency_detects_rgba8_and_rgba16f_alpha_below_full_opacity() {
    let opaque8 = image_from_rgba(2, 1, vec![10, 20, 30, 255, 40, 50, 60, 255]);
    assert!(!decoded_has_transparency(&opaque8));
    let zero_alpha = image_from_rgba(1, 1, vec![0, 0, 0, 0]);
    assert!(decoded_has_transparency(&zero_alpha));
    let partial_alpha = image_from_rgba(2, 1, vec![255, 255, 255, 255, 0, 209, 220, 140]);
    assert!(decoded_has_transparency(&partial_alpha));
    let almost_opaque = image_from_rgba(1, 1, vec![10, 20, 30, 254]);
    assert!(
        decoded_has_transparency(&almost_opaque),
        "alpha 254 still needs straight-alpha preservation"
    );

    let opaque16f = DecodedImage::from_rgba16f(1, 1, vec![0, 0, 0, 0x3c00], FormatKind::Hdr);
    assert!(
        !decoded_has_transparency(&opaque16f),
        "half-float alpha 1.0 is opaque"
    );
    let transparent16f = DecodedImage::from_rgba16f(1, 1, vec![0, 0, 0, 0x3800], FormatKind::Hdr);
    assert!(
        decoded_has_transparency(&transparent16f),
        "half-float alpha 0.5 is transparent"
    );
    let below_one = DecodedImage::from_rgba16f(1, 1, vec![0, 0, 0, 0x3bff], FormatKind::Hdr);
    assert!(
        decoded_has_transparency(&below_one),
        "half-float alpha below 1.0 triggers the CPU path"
    );
}

#[test]
fn full_res_capture_preserves_straight_alpha_and_skips_the_opaque_gpu_pass() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct OpaqueSurfaceProvider {
        calls: Arc<AtomicUsize>,
    }

    impl ViewportSurfaceProvider for OpaqueSurfaceProvider {
        fn render_surface(
            &mut self,
            req: &SurfaceRenderRequest<'_>,
        ) -> Result<SurfaceFrame, ImageError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            // Mimic the opaque-background GPU pass that flattened alpha in CUA D-01.
            let mut bgra8 = vec![0_u8; (req.phys_width * req.phys_height * 4) as usize];
            for pixel in bgra8.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
            Ok(SurfaceFrame {
                width: req.phys_width,
                height: req.phys_height,
                bgra8,
            })
        }

        fn evict_image(&mut self, _id: LoadId) {}
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let mut presenter = GpuiFramePresenter::new(Some(Box::new(OpaqueSurfaceProvider {
        calls: Arc::clone(&calls),
    })));
    let pixels = vec![
        0, 0, 0, 0, // fully transparent
        0, 209, 220, 140, // semi-transparent cyan
        35, 165, 75, 255, // opaque green
        10, 20, 30, 255,
    ];
    let image = image_from_rgba(4, 1, pixels.clone());
    let effects = SurfaceRenderEffects::default();
    let captured = capture_primary_frame(
        LoadId::new(1),
        &image,
        ImageTransform::new(),
        ResampleFilterKind::Lanczos3,
        &effects,
        &mut presenter,
        &no_color,
        identity_transform,
    )
    .expect("transparent full-resolution capture");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "transparent images must skip the opaque-background GPU pass even when a provider is attached"
    );
    assert_eq!((captured.width, captured.height), (4, 1));
    assert_eq!(
        captured.rgba8, pixels,
        "straight alpha 0/140 and exact RGB must survive without premultiplication against black"
    );
}

#[test]
fn full_res_capture_uses_the_gpu_path_for_opaque_images_and_falls_back_on_error() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct RecordingProvider {
        calls: Arc<AtomicUsize>,
        fail: bool,
    }

    impl ViewportSurfaceProvider for RecordingProvider {
        fn render_surface(
            &mut self,
            req: &SurfaceRenderRequest<'_>,
        ) -> Result<SurfaceFrame, ImageError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err(ImageError::Decode("simulated GPU capture failure".into()));
            }
            Ok(SurfaceFrame {
                width: req.phys_width,
                height: req.phys_height,
                bgra8: vec![10, 20, 30, 255],
            })
        }

        fn evict_image(&mut self, _id: LoadId) {}
    }

    let image = image_from_rgba(1, 1, vec![255, 0, 0, 255]);
    let effects = SurfaceRenderEffects::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut presenter = GpuiFramePresenter::new(Some(Box::new(RecordingProvider {
        calls: Arc::clone(&calls),
        fail: false,
    })));
    let captured = capture_primary_frame(
        LoadId::new(1),
        &image,
        ImageTransform::new(),
        ResampleFilterKind::Lanczos3,
        &effects,
        &mut presenter,
        &no_color,
        identity_transform,
    )
    .expect("opaque GPU capture");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "opaque images must keep the fast GPU surface path"
    );
    assert_eq!(
        captured.rgba8,
        vec![30, 20, 10, 255],
        "GPU BGRA frame converts to RGBA"
    );

    // GPU failure still falls back to the CPU straight-alpha pipeline.
    let calls = Arc::new(AtomicUsize::new(0));
    let mut presenter = GpuiFramePresenter::new(Some(Box::new(RecordingProvider {
        calls: Arc::clone(&calls),
        fail: true,
    })));
    let captured = capture_primary_frame(
        LoadId::new(1),
        &image,
        ImageTransform::new(),
        ResampleFilterKind::Lanczos3,
        &effects,
        &mut presenter,
        &no_color,
        identity_transform,
    )
    .expect("GPU failure CPU fallback");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(captured.rgba8, vec![255, 0, 0, 255]);

    // Without a provider the same CPU path is used directly.
    let mut presenter = GpuiFramePresenter::new(None);
    let captured = capture_primary_frame(
        LoadId::new(1),
        &image,
        ImageTransform::new(),
        ResampleFilterKind::Lanczos3,
        &effects,
        &mut presenter,
        &no_color,
        identity_transform,
    )
    .expect("no-provider CPU capture");
    assert_eq!(captured.rgba8, vec![255, 0, 0, 255]);
}

#[test]
fn cpu_full_res_capture_keeps_straight_alpha_through_filters_and_adjustments() {
    let filtered = image_from_rgba(1, 1, vec![0, 209, 220, 140]);
    let effects = SurfaceRenderEffects {
        image_filter: ImageFilterKind::SoftenAndSharpen,
        ..SurfaceRenderEffects::default()
    };
    let out = render_primary_cpu_rgba8(
        &filtered,
        ImageTransform::new(),
        &effects,
        &no_color,
        identity_transform,
    )
    .expect("filtered CPU capture");
    assert_eq!(out.rgba8[3], 140, "spatial filters keep alpha 140");
    assert_eq!(
        &out.rgba8[..3],
        &[0, 209, 220],
        "CPU filters must not premultiply RGB against black"
    );

    let transparent = image_from_rgba(2, 1, vec![0, 0, 0, 0, 0, 209, 220, 140]);
    let invert = SurfaceRenderEffects {
        adjustments: ImageAdjustments {
            invert: true,
            ..ImageAdjustments::default()
        },
        ..SurfaceRenderEffects::default()
    };
    let out = render_primary_cpu_rgba8(
        &transparent,
        ImageTransform::new(),
        &invert,
        &no_color,
        identity_transform,
    )
    .expect("inverted CPU capture");
    assert_eq!(out.rgba8[3], 0, "alpha 0 stays 0");
    assert_eq!(out.rgba8[7], 140, "alpha 140 stays 140");
    assert_eq!(
        &out.rgba8[..3],
        &[255, 255, 255],
        "RGB of a transparent pixel is transformed, not black-composited"
    );
}

#[test]
fn cpu_capture_applies_color_management_and_geometric_transform_with_alpha() {
    let image = image_from_rgba(2, 1, vec![10, 20, 30, 40, 50, 60, 70, 80]);
    let effects = SurfaceRenderEffects {
        color_management_mode: ColorManagementMode::Srgb,
        ..SurfaceRenderEffects::default()
    };
    let color_calls = Cell::new(0_u32);
    let color_seen = Cell::new((0_u8, 0_u8, 0_u8));
    let color_manager = |pixels: &mut [u8],
                         color: &ColorInfo,
                         mode: ColorManagementMode,
                         monitor: Option<&[u8]>| {
        color_calls.set(color_calls.get() + 1);
        assert_eq!(mode, ColorManagementMode::Srgb);
        assert!(monitor.is_none());
        assert_eq!(color.transfer, rv_core::TransferFunction::Srgb);
        color_seen.set((pixels[0], pixels[1], pixels[2]));
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[0] = pixel[0].saturating_add(1);
        }
    };
    let transformed_calls = Cell::new(0_u32);
    let transformer = |_transform: ImageTransform,
                       width: u32,
                       height: u32,
                       bytes: &[u8]|
     -> Result<(u32, u32, Vec<u8>), ImageError> {
        transformed_calls.set(transformed_calls.get() + 1);
        let mut out = bytes.to_vec();
        out.swap(0, 2);
        Ok((height, width, out))
    };
    let mut rotated = ImageTransform::new();
    rotated.rotate_cw();
    let captured = render_primary_cpu_rgba8(&image, rotated, &effects, &color_manager, transformer)
        .expect("cpu capture");
    assert_eq!(color_calls.get(), 1);
    assert_eq!(color_seen.get(), (10, 20, 30));
    assert_eq!(transformed_calls.get(), 1);
    assert_eq!((captured.width, captured.height), (1, 2));
    assert_eq!(
        captured.rgba8,
        vec![30, 20, 11, 40, 51, 60, 70, 80],
        "color manager runs before the geometric transform and alpha is preserved"
    );

    // Off mode skips the color manager entirely.
    let off_effects = SurfaceRenderEffects {
        color_management_mode: ColorManagementMode::Off,
        ..SurfaceRenderEffects::default()
    };
    let captured_off = render_primary_cpu_rgba8(
        &image,
        ImageTransform::new(),
        &off_effects,
        &|_: &mut [u8], _: &ColorInfo, _: ColorManagementMode, _: Option<&[u8]>| {
            panic!("color manager must not run for Off")
        },
        identity_transform,
    )
    .expect("off capture");
    assert_eq!(captured_off.width, 2);
    assert_eq!(captured_off.rgba8, vec![10, 20, 30, 40, 50, 60, 70, 80]);
}

#[test]
fn cpu_capture_applies_adjustments_filters_and_hdr_tone_mapping() {
    // Invert on pure red -> cyan, alpha preserved.
    let red = image_from_rgba(1, 1, vec![255, 0, 0, 128]);
    let invert_effects = SurfaceRenderEffects {
        adjustments: ImageAdjustments {
            invert: true,
            ..ImageAdjustments::default()
        },
        ..SurfaceRenderEffects::default()
    };
    let inverted = process_decoded_to_rgba8(&red, &invert_effects, &no_color).expect("invert");
    assert_eq!(inverted.rgba8, vec![0, 255, 255, 128]);

    // Grayscale equalizes channels; sepia keeps them distinct.
    let gray_effects = SurfaceRenderEffects {
        adjustments: ImageAdjustments {
            color_effect: rv_core::ColorEffect::Grayscale,
            ..ImageAdjustments::default()
        },
        ..SurfaceRenderEffects::default()
    };
    let gray = process_decoded_to_rgba8(&red, &gray_effects, &no_color).expect("gray");
    assert_eq!(gray.rgba8[0], gray.rgba8[1]);
    assert_eq!(gray.rgba8[1], gray.rgba8[2]);
    assert!((100..=150).contains(&gray.rgba8[0]), "{:?}", gray.rgba8);
    assert_eq!(gray.rgba8[3], 128);

    let sepia_effects = SurfaceRenderEffects {
        adjustments: ImageAdjustments {
            color_effect: rv_core::ColorEffect::Sepia,
            ..ImageAdjustments::default()
        },
        ..SurfaceRenderEffects::default()
    };
    let sepia = process_decoded_to_rgba8(&red, &sepia_effects, &no_color).expect("sepia");
    assert!(sepia.rgba8[0] > sepia.rgba8[2], "{:?}", sepia.rgba8);

    // Brightness/exposure/gamma brighten a mid-gray pixel and clamp safely.
    let mid = image_from_rgba(1, 1, vec![128, 128, 128, 255]);
    let bright_effects = SurfaceRenderEffects {
        adjustments: ImageAdjustments {
            brightness: 20.0,
            exposure_ev: 1.0,
            gamma: 2.0,
            ..ImageAdjustments::default()
        },
        ..SurfaceRenderEffects::default()
    };
    let bright = process_decoded_to_rgba8(&mid, &bright_effects, &no_color).expect("bright");
    assert!(bright.rgba8[0] > 200, "{:?}", bright.rgba8);
    assert_eq!(bright.rgba8[3], 255);

    // Spatial soften spreads an impulse; soften+sharpen peaks higher than soften.
    let mut impulse_pixels = vec![0_u8; 3 * 3 * 4];
    for alpha in impulse_pixels.as_chunks_mut::<4>().0 {
        alpha[3] = 255;
    }
    let center = (4 * 4) as usize;
    impulse_pixels[center..center + 4].copy_from_slice(&[255, 255, 255, 255]);
    let impulse = image_from_rgba(3, 3, impulse_pixels);
    let soft_effects = SurfaceRenderEffects {
        image_filter: ImageFilterKind::Soften,
        ..SurfaceRenderEffects::default()
    };
    let soft = process_decoded_to_rgba8(&impulse, &soft_effects, &no_color).expect("soften");
    assert!((60..=68).contains(&soft.rgba8[center]), "{:?}", soft.rgba8);
    let neighbor = (3 + 4) * 4;
    assert!(soft.rgba8[neighbor] > 0, "soften must spread to neighbors");
    let sharp_effects = SurfaceRenderEffects {
        image_filter: ImageFilterKind::SoftenAndSharpen,
        ..SurfaceRenderEffects::default()
    };
    let sharp = process_decoded_to_rgba8(&impulse, &sharp_effects, &no_color).expect("sharpen");
    assert!(
        sharp.rgba8[center] > soft.rgba8[center],
        "{:?}",
        sharp.rgba8
    );
    let none_effects = SurfaceRenderEffects::default();
    let raw = process_decoded_to_rgba8(&impulse, &none_effects, &no_color).expect("raw");
    assert_eq!(
        raw.rgba8,
        impulse.as_rgba8().map(<[u8]>::to_vec).unwrap_or_default()
    );

    // HDR RGBA16F: 2.0 linear highlights respond differently to Clip / BT.2408 / Reinhard.
    let hdr =
        DecodedImage::from_rgba16f(1, 1, vec![0x4000, 0x4000, 0x4000, 0x3c00], FormatKind::Hdr);
    assert_eq!(
        hdr.pixels,
        PixelBuffer::Rgba16F(vec![0x4000, 0x4000, 0x4000, 0x3c00])
    );
    let mut outputs = Vec::new();
    for operator in [
        ToneMapOperator::Clip,
        ToneMapOperator::Bt2408,
        ToneMapOperator::Reinhard,
    ] {
        let effects = SurfaceRenderEffects {
            tone_map_operator: operator,
            ..SurfaceRenderEffects::default()
        };
        let out = process_decoded_to_rgba8(&hdr, &effects, &no_color).expect("hdr capture");
        outputs.push((operator, out.rgba8[0]));
        assert_eq!(out.rgba8[3], 255);
    }
    let clip = outputs[0].1;
    let bt2408 = outputs[1].1;
    let reinhard = outputs[2].1;
    assert_eq!(clip, 255);
    assert!(
        bt2408 > reinhard,
        "BT.2408 shoulder keeps more highlight than Reinhard: {outputs:?}"
    );
    assert!(reinhard > 180, "{reinhard}");
    assert!(bt2408 >= 240, "{bt2408}");
}

#[test]
fn bgra_frame_conversion_swaps_channels_and_validates_length() {
    let frame = SurfaceFrame {
        width: 1,
        height: 1,
        bgra8: vec![10, 20, 30, 40],
    };
    assert_eq!(
        bgra_frame_to_rgba8(frame).expect("convert").rgba8,
        vec![30, 20, 10, 40]
    );
    let bad = SurfaceFrame {
        width: 2,
        height: 2,
        bgra8: vec![0; 4],
    };
    assert!(matches!(
        bgra_frame_to_rgba8(bad),
        Err(ImageError::Decode(_))
    ));
}

fn solid_captured(width: u32, height: u32, rgba: [u8; 4]) -> CapturedRgba8 {
    let pixels = rgba
        .iter()
        .copied()
        .cycle()
        .take(width as usize * height as usize * 4)
        .collect();
    CapturedRgba8 {
        width,
        height,
        rgba8: pixels,
    }
}

#[test]
fn cpu_visible_compositor_handles_single_zoom_pan_and_dual_page_order() {
    let red = solid_captured(1, 1, [255, 0, 0, 255]);
    let single = compose_visible_cpu(
        &red,
        None,
        ReadingMode::Single,
        2.0,
        0.0,
        0.0,
        4,
        4,
        0x000000,
    )
    .expect("single compose");
    assert_eq!(single.rgba8.len(), 4 * 4 * 4);
    let pixel = |capture: &CapturedRgba8, x: usize, y: usize| -> [u8; 4] {
        let offset = (y * capture.width as usize + x) * 4;
        [
            capture.rgba8[offset],
            capture.rgba8[offset + 1],
            capture.rgba8[offset + 2],
            capture.rgba8[offset + 3],
        ]
    };
    assert_eq!(pixel(&single, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&single, 1, 1), [255, 0, 0, 255]);
    assert_eq!(pixel(&single, 2, 0), [0, 0, 0, 255]);
    assert_eq!(pixel(&single, 3, 3), [0, 0, 0, 255]);

    let panned = compose_visible_cpu(
        &red,
        None,
        ReadingMode::Single,
        1.0,
        1.0,
        1.0,
        3,
        3,
        0x112233,
    )
    .expect("panned compose");
    assert_eq!(pixel(&panned, 0, 0), [0x11, 0x22, 0x33, 255]);
    assert_eq!(pixel(&panned, 1, 1), [255, 0, 0, 255]);
    assert_eq!(pixel(&panned, 2, 2), [0x11, 0x22, 0x33, 255]);

    // Dual page at zoom 3 over a 12x11 physical viewport puts both 2x1 pages at y=1:
    // left slot x=0..2, right slot x=10..12 (8px gap). LTR puts primary left, RTL right.
    let primary = solid_captured(2, 1, [255, 0, 0, 255]);
    let secondary = solid_captured(2, 1, [0, 255, 0, 255]);
    let ltr = compose_visible_cpu(
        &primary,
        Some(&secondary),
        ReadingMode::DualLtr {
            cover_separate: false,
        },
        3.0,
        0.0,
        0.0,
        12,
        11,
        0x000000,
    )
    .expect("dual ltr");
    assert_eq!(pixel(&ltr, 0, 1), [255, 0, 0, 255]);
    assert_eq!(pixel(&ltr, 1, 1), [255, 0, 0, 255]);
    assert_eq!(pixel(&ltr, 10, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(&ltr, 11, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(&ltr, 5, 1), [0, 0, 0, 255]);

    let rtl = compose_visible_cpu(
        &primary,
        Some(&secondary),
        ReadingMode::DualRtl {
            cover_separate: false,
        },
        3.0,
        0.0,
        0.0,
        12,
        11,
        0x000000,
    )
    .expect("dual rtl");
    assert_eq!(pixel(&rtl, 0, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(&rtl, 10, 1), [255, 0, 0, 255]);
}

#[test]
fn rename_dialog_preselects_stem_and_handles_editing_and_validation() {
    let mut dialog =
        RenameDialog::new(PathBuf::from("album/photo.jpg"), Vec::new()).expect("rename dialog");
    assert_eq!(dialog.new_name(), "photo.jpg");
    assert_eq!(dialog.editor.selection(), (0, 5));
    assert_eq!(dialog.validation(), Ok(()));
    assert!(!dialog.can_confirm(), "unchanged name is not a rename");

    let key = |dialog: &mut RenameDialog,
               key: &str,
               ctrl: bool,
               alt: bool,
               shift: bool,
               key_char: Option<&str>,
               clipboard: Option<&str>| {
        apply_rename_key(dialog, key, ctrl, alt, shift, key_char, clipboard)
    };

    assert_eq!(
        key(&mut dialog, "c", false, false, false, Some("c"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "c.jpg");
    assert_eq!(
        key(&mut dialog, "a", false, false, false, Some("a"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(
        key(&mut dialog, "t", false, false, false, Some("t"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "cat.jpg");
    assert!(dialog.can_confirm());
    assert_eq!(dialog.validation(), Ok(()));

    assert_eq!(
        key(&mut dialog, "backspace", false, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "ca.jpg");
    assert_eq!(
        key(&mut dialog, "left", false, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.editor.caret(), 1);
    assert_eq!(
        key(&mut dialog, "delete", false, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "c.jpg");
    assert_eq!(
        key(&mut dialog, "end", false, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(
        key(&mut dialog, "4", false, false, false, Some("4"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "c.jpg4");
    assert_eq!(
        key(&mut dialog, "space", false, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "c.jpg4 ");

    // Trailing space is rejected live; Ctrl+A + paste replaces the selection.
    assert_eq!(
        dialog.validation(),
        Err(RenameFilenameError::TrailingDotOrSpace)
    );
    assert!(!dialog.can_confirm());
    assert_eq!(
        key(&mut dialog, "a", true, false, false, Some("a"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(
        dialog.editor.selection(),
        (0, dialog.new_name().chars().count())
    );
    assert_eq!(
        key(
            &mut dialog,
            "v",
            true,
            false,
            false,
            Some("v"),
            Some("holiday photo.png\r\n")
        ),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "holiday photo.png");
    assert_eq!(dialog.validation(), Ok(()));
    assert!(dialog.can_confirm());

    // Reserved names, separators, empty names, and traversal are rejected inline.
    for (bad, expected) in [
        ("CON.txt", RenameFilenameError::ReservedDeviceName),
        ("bad/name.jpg", RenameFilenameError::PathSeparator),
        ("..", RenameFilenameError::DotEntry),
        ("", RenameFilenameError::Empty),
        ("trail.", RenameFilenameError::TrailingDotOrSpace),
    ] {
        assert_eq!(
            key(&mut dialog, "a", true, false, false, None, None),
            RenameKeyOutcome::Edited
        );
        if bad.is_empty() {
            assert_eq!(
                key(&mut dialog, "backspace", false, false, false, None, None),
                RenameKeyOutcome::Edited
            );
        } else {
            assert_eq!(
                key(&mut dialog, "v", true, false, false, None, Some(bad)),
                RenameKeyOutcome::Edited
            );
        }
        assert_eq!(dialog.new_name(), bad);
        assert_eq!(dialog.validation(), Err(expected), "validation for {bad:?}");
        assert!(!dialog.can_confirm(), "{bad:?} must not be confirmable");
    }

    // Escape cancels; Enter submits; Ctrl+V with no clipboard text is consumed.
    assert_eq!(
        key(&mut dialog, "escape", false, false, false, None, None),
        RenameKeyOutcome::Cancel
    );
    assert_eq!(
        key(&mut dialog, "enter", false, false, false, None, None),
        RenameKeyOutcome::Submit
    );
    assert_eq!(
        key(&mut dialog, "v", true, false, false, Some("v"), None),
        RenameKeyOutcome::Consumed
    );

    // Unicode stem selection and editing are char-indexed.
    let mut unicode =
        RenameDialog::new(PathBuf::from("图像.jpg"), Vec::new()).expect("unicode dialog");
    assert_eq!(unicode.editor.selection(), (0, 2));
    assert_eq!(
        key(&mut unicode, "新", false, false, false, Some("新"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(unicode.new_name(), "新.jpg");
    assert_eq!(unicode.validation(), Ok(()));
}

#[test]
fn clipboard_payload_classification_prefers_images_then_paths_then_existing_paths() {
    for (gpui_format, expected) in [
        (GpuiImageFormat::Png, FormatKind::Png),
        (GpuiImageFormat::Jpeg, FormatKind::Jpeg),
        (GpuiImageFormat::Webp, FormatKind::Webp),
        (GpuiImageFormat::Gif, FormatKind::Gif),
        (GpuiImageFormat::Svg, FormatKind::Svg),
        (GpuiImageFormat::Bmp, FormatKind::Bmp),
        (GpuiImageFormat::Tiff, FormatKind::Tiff),
        (GpuiImageFormat::Ico, FormatKind::Ico),
        (GpuiImageFormat::Pnm, FormatKind::Pnm),
    ] {
        assert_eq!(format_kind_for_clipboard_image(gpui_format), expected);
    }

    let image_item =
        ClipboardItem::new_image(&GpuiImage::from_bytes(GpuiImageFormat::Png, vec![1, 2, 3]));
    assert_eq!(
        classify_clipboard_item(&image_item),
        ClipboardPayload::Image {
            format: FormatKind::Png,
            bytes: vec![1, 2, 3]
        }
    );

    let temp = std::env::temp_dir().join(format!(
        "rv-ui-v040-clipboard-path-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    fs::write(&temp, b"fixture").expect("write clipboard path fixture");

    let text_item = ClipboardItem::new_string(temp.display().to_string());
    assert_eq!(
        classify_clipboard_item(&text_item),
        ClipboardPayload::Paths(vec![temp.clone()])
    );
    let quoted_item = ClipboardItem::new_string(format!("\"{}\"", temp.display()));
    assert_eq!(
        classify_clipboard_item(&quoted_item),
        ClipboardPayload::Paths(vec![temp.clone()])
    );
    let external_item = ClipboardItem {
        entries: vec![ClipboardEntry::ExternalPaths(ExternalPaths(
            [temp.clone()].into_iter().collect(),
        ))],
    };
    assert_eq!(
        classify_clipboard_item(&external_item),
        ClipboardPayload::Paths(vec![temp.clone()])
    );

    // Images take precedence over paths/text in a mixed clipboard item.
    let mixed = ClipboardItem {
        entries: vec![
            ClipboardEntry::ExternalPaths(ExternalPaths([temp.clone()].into_iter().collect())),
            ClipboardEntry::Image(GpuiImage::from_bytes(GpuiImageFormat::Png, vec![9, 8, 7])),
        ],
    };
    assert_eq!(
        classify_clipboard_item(&mixed),
        ClipboardPayload::Image {
            format: FormatKind::Png,
            bytes: vec![9, 8, 7]
        }
    );

    let plain_text = ClipboardItem::new_string("not a path".to_owned());
    assert_eq!(
        classify_clipboard_item(&plain_text),
        ClipboardPayload::Unsupported
    );
    let missing = ClipboardItem::new_string(
        temp.with_extension("definitely-missing")
            .display()
            .to_string(),
    );
    assert_eq!(
        classify_clipboard_item(&missing),
        ClipboardPayload::Unsupported
    );
    assert_eq!(
        classify_clipboard_item(&ClipboardItem::new_string("   ".to_owned())),
        ClipboardPayload::Unsupported
    );
    let multiline = ClipboardItem::new_string(format!("{}\n{}", temp.display(), temp.display()));
    assert_eq!(
        classify_clipboard_item(&multiline),
        ClipboardPayload::Unsupported
    );

    let _ = fs::remove_file(&temp);
}

#[test]
fn v040_ftl_keys_resolve_and_stay_bilingual() {
    for code in ["en", "zh-CN"] {
        let tr = rv_ui::i18n::Translator::new(code);
        for key in [
            "ctx-copy-image",
            "ctx-save-visible",
            "ctx-rename",
            "ctx-paste",
            "clipboard-image-copied-toast",
            "clipboard-image-pasted-toast",
            "clipboard-empty-toast",
            "clipboard-unsupported-toast",
            "clipboard-path-unavailable-toast",
            "error-copy-image-failed",
            "error-clipboard-decode-failed",
            "visible-image-saved-toast",
            "error-save-visible-failed",
            "rename-dialog-title",
            "rename-dialog-label",
            "rename-dialog-confirm",
            "rename-dialog-hint",
            "rename-succeeded-toast",
            "rename-succeeded-companions-skipped-toast",
            "rename-unavailable-toast",
            "error-rename-failed",
            "rename-error-empty",
            "rename-error-dot-entry",
            "rename-error-separator",
            "rename-error-invalid-char",
            "rename-error-trailing",
            "rename-error-reserved",
            "external-editor-unconfigured-toast",
            "external-editor-clipboard-image-toast",
            "error-external-editor-failed",
            "settings-external-editor-label",
            "settings-external-editor-none",
            "settings-external-editor-choose",
            "settings-external-editor-clear",
            "settings-external-editor-hint",
            "osd-slideshow-repeat-on",
            "osd-slideshow-repeat-off",
            "osd-slideshow-shuffle-on",
            "osd-slideshow-shuffle-off",
            "osd-slideshow-transition-none",
            "osd-slideshow-transition-fade",
            "osd-slideshow-transition-slide",
            "osd-slideshow-transition-flip",
        ] {
            let value = tr.t(key);
            assert_ne!(value, key, "unresolved {key} in {code}");
            assert!(!value.trim().is_empty(), "empty {key} in {code}");
            assert!(
                !value.contains('\u{2068}') && !value.contains('\u{2069}'),
                "bidi isolate in {key} ({code})"
            );
        }
        let renamed = tr.t_args(
            "rename-succeeded-toast",
            &[("name", fluent_bundle::FluentValue::from("new.png"))],
        );
        assert!(renamed.contains("new.png"), "{renamed}");
        let skipped = tr.t_args(
            "rename-succeeded-companions-skipped-toast",
            &[
                ("name", fluent_bundle::FluentValue::from("new.png")),
                ("names", fluent_bundle::FluentValue::from("new.cr2")),
            ],
        );
        assert!(
            skipped.contains("new.png") && skipped.contains("new.cr2"),
            "{skipped}"
        );
    }
    for key in [
        "ctx-copy-image",
        "clipboard-empty-toast",
        "rename-dialog-title",
        "settings-external-editor-label",
    ] {
        assert_ne!(
            rv_ui::i18n::Translator::new("en").t(key),
            rv_ui::i18n::Translator::new("zh-CN").t(key),
            "key {key} must be localized"
        );
    }
    assert_eq!(
        rv_ui::chrome::format_osd_hint(
            &OsdHint::SlideshowRepeatChanged(true),
            &rv_ui::i18n::Translator::new("en")
        ),
        rv_ui::i18n::Translator::new("en").t("osd-slideshow-repeat-on")
    );
    assert_eq!(
        rv_ui::chrome::format_osd_hint(
            &OsdHint::SlideshowRepeatChanged(true),
            &rv_ui::i18n::Translator::new("zh-CN")
        ),
        rv_ui::i18n::Translator::new("zh-CN").t("osd-slideshow-repeat-on")
    );
}

#[test]
fn context_menu_quick_bar_uses_copy_image_and_disables_disk_only_items_for_memory_images() {
    use rv_ui::chrome::{CONTEXT_MENU_HEIGHT, clamp_menu_position, quick_bar_items};

    let disk_items = quick_bar_items(Some(PathBuf::from("album/photo.png").as_path()));
    assert_eq!(
        disk_items.len(),
        7,
        "quick bar must expose exactly seven icons"
    );
    let ids: Vec<&str> = disk_items.iter().map(|item| item.id).collect();
    assert_eq!(
        ids,
        vec![
            "rv-cm-q-img",
            "rv-cm-q-copy",
            "rv-cm-q-save",
            "rv-cm-q-rename",
            "rv-cm-q-edit",
            "rv-cm-q-dir",
            "rv-cm-q-close",
        ]
    );
    let copy_item = disk_items
        .iter()
        .find(|item| item.id == "rv-cm-q-copy")
        .expect("copy quick item");
    assert_eq!(copy_item.glyph, rv_ui::icons::UiIcon::Copy);
    assert_eq!(copy_item.action, Some(UiAction::CopyImageToClipboard));
    assert!(!copy_item.disk_only);
    assert!(
        disk_items.iter().all(|item| item.action.is_some()),
        "all quick items are enabled for disk images"
    );

    let memory_items = quick_bar_items(None);
    assert_eq!(memory_items.len(), 7);
    for item in &memory_items {
        let expect_enabled = !item.disk_only;
        assert_eq!(
            item.action.is_some(),
            expect_enabled,
            "in-memory quick item {} enabled state",
            item.id
        );
    }
    let memory_action = |id: &str| {
        memory_items
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| item.action.clone())
    };
    assert_eq!(
        memory_action("rv-cm-q-copy"),
        Some(UiAction::CopyImageToClipboard),
        "copy quick icon copies image pixels"
    );
    assert_eq!(
        memory_action("rv-cm-q-save"),
        Some(UiAction::SaveVisibleImage),
        "save visible image works for in-memory images"
    );
    assert_eq!(memory_action("rv-cm-q-rename"), None);
    assert_eq!(memory_action("rv-cm-q-edit"), None);
    assert_eq!(memory_action("rv-cm-q-dir"), None);

    // Adding daily-op rows raised the clamping height above the legacy 612px menu.
    assert_eq!(
        CONTEXT_MENU_HEIGHT, 724.0,
        "menu height grew from the legacy 612px layout for the new daily-op rows"
    );
    assert_eq!(
        clamp_menu_position(100.0, 50.0, 284.0, CONTEXT_MENU_HEIGHT, 1280.0, 800.0),
        (100.0, 50.0)
    );
    assert_eq!(
        clamp_menu_position(100.0, 700.0, 284.0, CONTEXT_MENU_HEIGHT, 1280.0, 800.0),
        (100.0, 72.0),
        "tall menu clamps above the new maximum y (800 - 724 - 4)"
    );
    assert_eq!(
        clamp_menu_position(5000.0, 5000.0, 284.0, CONTEXT_MENU_HEIGHT, 320.0, 240.0),
        (32.0, 4.0)
    );
}

#[test]
fn presenter_capture_surface_frame_forwards_effects_without_replacing_active_image() {
    use std::sync::Mutex;

    use rv_ui::presenter::{
        GpuiFramePresenter, SurfaceRenderEffects, SurfaceRenderRequest, ViewportSurfaceProvider,
    };

    struct CaptureProvider {
        seen_effects: Arc<Mutex<Option<SurfaceRenderEffects>>>,
    }

    impl ViewportSurfaceProvider for CaptureProvider {
        fn render_surface(
            &mut self,
            _req: &SurfaceRenderRequest<'_>,
        ) -> Result<SurfaceFrame, ImageError> {
            panic!("capture must call render_surface_with_effects")
        }

        fn render_surface_with_effects(
            &mut self,
            req: &SurfaceRenderRequest<'_>,
            effects: SurfaceRenderEffects,
        ) -> Result<SurfaceFrame, ImageError> {
            *self.seen_effects.lock().expect("effects lock") = Some(effects);
            assert_eq!(req.phys_width, 2);
            assert_eq!(req.phys_height, 1);
            assert_eq!(req.reading_mode, ReadingMode::Single);
            assert_eq!(req.zoom, 1.0);
            assert!(!req.checkerboard);
            Ok(SurfaceFrame {
                width: 2,
                height: 1,
                bgra8: vec![10, 20, 30, 40, 50, 60, 70, 80],
            })
        }

        fn evict_image(&mut self, _id: rv_core::LoadId) {}
    }

    let seen = Arc::new(Mutex::new(None));
    let provider = CaptureProvider {
        seen_effects: Arc::clone(&seen),
    };
    let mut presenter = GpuiFramePresenter::new(Some(Box::new(provider)));
    let decoded = image_from_rgba(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 128]);
    let request = SurfaceRenderRequest {
        primary_id: rv_core::LoadId::new(1),
        primary: &decoded,
        secondary: None,
        transform: ImageTransform::new(),
        reading_mode: ReadingMode::Single,
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        phys_width: 2,
        phys_height: 1,
        filter: rv_core::ResampleFilterKind::Lanczos3,
        is_interacting: false,
        checkerboard: false,
        canvas_bg: 0,
    };
    let effects = SurfaceRenderEffects {
        image_filter: ImageFilterKind::SoftenAndSharpen,
        adjustments: ImageAdjustments {
            invert: true,
            brightness: 10.0,
            ..ImageAdjustments::default()
        },
        tone_map_operator: ToneMapOperator::Reinhard,
        color_management_mode: ColorManagementMode::Monitor,
        monitor_icc: Some(Arc::from(vec![4_u8, 5, 6])),
        ..SurfaceRenderEffects::default()
    };
    let frame = presenter
        .capture_surface_frame(&request, &effects)
        .expect("provider capture");
    assert_eq!(frame.width, 2);
    assert_eq!(frame.height, 1);
    assert_eq!(frame.bgra8, vec![10, 20, 30, 40, 50, 60, 70, 80]);
    assert!(
        presenter.active_image().is_none(),
        "capture must not replace the presented RenderImage"
    );
    let recorded = seen
        .lock()
        .expect("effects lock")
        .clone()
        .expect("capture forwarded effects");
    assert_eq!(recorded.image_filter, ImageFilterKind::SoftenAndSharpen);
    assert!(recorded.adjustments.invert);
    assert_eq!(recorded.adjustments.brightness, 10.0);
    assert_eq!(recorded.tone_map_operator, ToneMapOperator::Reinhard);
    assert_eq!(recorded.color_management_mode, ColorManagementMode::Monitor);
    assert_eq!(recorded.monitor_icc.as_deref(), Some(&[4_u8, 5, 6][..]));

    let captured = bgra_frame_to_rgba8(frame).expect("bgra to rgba");
    assert_eq!(captured.rgba8, vec![30, 20, 10, 40, 70, 60, 50, 80]);
}

#[test]
fn v040_ui_wiring_uses_host_services_background_executor_and_localized_rename_modal() {
    let daily = include_str!("../src/shell_daily_ops.rs");
    let capture_shell = include_str!("../src/shell_capture.rs");
    let capture_pipeline = include_str!("../src/capture.rs");
    let capture_primary = include_str!("../src/capture_primary.rs");
    let shell_actions = include_str!("../src/shell_actions.rs");
    let context_menu = include_str!("../src/chrome/context_menu.rs");
    let rename_modal = include_str!("../src/dialogs/rename.rs");
    let general = include_str!("../src/dialogs/settings/general.rs");
    let chrome_mod = include_str!("../src/chrome/mod.rs");

    // Ctrl+C / clipboard write and Ctrl+V decode run off the UI thread.
    for needle in [
        "self.prepare_primary_capture()",
        "host.copy_image_to_clipboard(captured.width, captured.height, &captured.rgba8)",
        "background_executor()",
        "clipboard-empty-toast",
        "clipboard-unsupported-toast",
        "error-clipboard-decode-failed",
        "decoder.decode_bytes(&bytes, Some(format))",
        "Command::OpenMemoryImage",
        "clipboard-pasted-image-label",
        "paste_from_clipboard",
        "classify_clipboard_item",
    ] {
        assert!(
            daily.contains(needle),
            "shell_daily_ops.rs missing {needle:?}"
        );
    }
    // Ctrl+Alt+S prompts for a new path and saves atomically via HostPlatform on bg executor.
    for needle in [
        "self.prepare_visible_capture(window)",
        "capture::visible_prompt_directory",
        "capture::suggest_visible_save_name",
        "cx.prompt_for_new_path(&directory, Some(&suggested))",
        "background_executor()",
        "host_for_save.save_image_rgba8(",
        "visible-image-saved-toast",
        "error-save-visible-failed",
    ] {
        assert!(
            daily.contains(needle),
            "shell_daily_ops.rs missing {needle:?}"
        );
    }
    // F2 rename: background HostPlatform::rename_file, session state update, companion notice.
    for needle in [
        "RenameDialog::new(path, companions)",
        "companions_with_fallback",
        "apply_rename_key(",
        "host.rename_file(&old_for_bg, &new_for_bg)",
        "session.apply_rename_result(&old_path, &new_path)",
        "rename-succeeded-companions-skipped-toast",
        "error-rename-failed",
        "rename-unavailable-toast",
    ] {
        assert!(
            daily.contains(needle),
            "shell_daily_ops.rs missing {needle:?}"
        );
    }
    // Ctrl+E and the Settings -> General picker never self-launch when unconfigured.
    for needle in [
        "external-editor-clipboard-image-toast",
        "external-editor-unconfigured-toast",
        "self.host.launch_external_editor(&editor, &path)",
        "error-external-editor-failed",
        "Command::SetExternalEditorPath(Some(path.clone()))",
        "cx.prompt_for_paths(PathPromptOptions",
    ] {
        assert!(
            daily.contains(needle),
            "shell_daily_ops.rs missing {needle:?}"
        );
    }
    for needle in [
        "surface_effects_from_snapshot(&snap, monitor_icc)",
        "self.host.monitor_icc_profile()",
        "capture_primary_gpu_surface_frame(",
        "compose_visible_cpu_with_bg(",
        "self.media.transformer",
    ] {
        assert!(
            capture_shell.contains(needle),
            "shell_capture.rs missing {needle:?}"
        );
    }
    for needle in [
        "pub fn render_primary_cpu_rgba8<C, T>(",
        "pub fn decoded_has_transparency(image: &DecodedImage) -> bool",
        "pub use crate::capture_primary::capture_primary_frame;",
    ] {
        assert!(
            capture_pipeline.contains(needle),
            "capture.rs missing {needle:?}"
        );
    }
    for needle in [
        "capture_surface_frame(&request, effects)",
        "render_primary_cpu_rgba8(",
        "checkerboard: false",
        "decoded_has_transparency(primary_image)",
        "if presenter.has_provider() && !decoded_has_transparency(primary_image)",
    ] {
        assert!(
            capture_primary.contains(needle),
            "capture_primary.rs missing {needle:?}"
        );
    }
    for needle in [
        "UiAction::CopyImageToClipboard => self.copy_current_image_to_clipboard(cx)",
        "UiAction::PasteFromClipboard => self.paste_from_clipboard(window, cx)",
        "UiAction::SaveVisibleImage => self.save_visible_image(window, cx)",
        "UiAction::ConfirmRename => self.confirm_rename(cx)",
        "UiAction::PickExternalEditor => self.pick_external_editor(cx)",
        "UiAction::OpenExternalEditor => self.open_in_external_editor(cx)",
        "self.open_rename_modal(cx)",
        "self.cancel_rename(cx)",
        "clipboard-path-unavailable-toast",
    ] {
        assert!(
            shell_actions.contains(needle),
            "shell_actions.rs missing {needle:?}"
        );
    }
    for needle in [
        "CONTEXT_MENU_HEIGHT",
        "quick_bar_items(snap.document.current_path)",
        "quick_bar_items",
        "CopyImageToClipboard",
        "SaveVisibleImage",
        "has_current_path.then_some(UiAction::OpenModal(UiModalKind::Rename))",
        "has_current_path.then_some(UiAction::OpenExternalEditor)",
        "has_current_path.then_some(UiAction::RevealInExplorer)",
        "UiAction::PasteFromClipboard",
        "tr.t(\"ctx-paste\")",
    ] {
        assert!(
            context_menu.contains(needle),
            "context_menu.rs missing {needle:?}"
        );
    }
    for needle in [
        "dialog.editor.selection()",
        "dialog.can_confirm()",
        "UiAction::ConfirmRename",
        "format_rename_validation_error",
        "rename-dialog-title",
        "rv-rename-input",
        "rv-rename-confirm",
        "rv-rename-cancel",
    ] {
        assert!(
            rename_modal.contains(needle),
            "dialogs/rename.rs missing {needle:?}"
        );
    }
    for needle in [
        "rv-settings-editor-choose",
        "rv-settings-editor-clear",
        "UiAction::PickExternalEditor",
        "Command::SetExternalEditorPath(None)",
        "settings-external-editor-label",
        ".external_editor_path",
    ] {
        assert!(
            general.contains(needle),
            "settings/general.rs missing {needle:?}"
        );
    }
    assert!(
        chrome_mod.contains("shell.handle_rename_key_down(event, cx)"),
        "root key handler must route keys into an open Rename modal"
    );
}
