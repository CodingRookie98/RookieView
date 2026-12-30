// SPDX-License-Identifier: GPL-3.0-only
//! GPUI `RenderImage` conversion (RGBA8 -> BGRA8) and `(LoadId, ImageTransform)` cache.

use std::sync::Arc;

use gpui::RenderImage;
use rv_core::{ColorInfo, ColorManagementMode, DecodedImage, ImageError, ImageTransform, LoadId};

use crate::presenter::bgra8_to_render_image;

/// Convert tightly-packed RGBA8 pixels in-place to BGRA8 for GPUI's Windows D3D11 backend.
pub fn rgba_to_bgra_in_place(bytes: &mut [u8]) {
    let (pixels, _) = bytes.as_chunks_mut::<4>();
    for pixel in pixels {
        pixel.swap(0, 2);
    }
}

/// Build a GPUI [`RenderImage`] from a [`DecodedImage`] and [`ImageTransform`].
///
/// RGBA8 pixels are used zero-copy (cloned once); linear RGBA16F images are converted through the
/// SDR fallback first. When `transform.is_identity()` is true, `transformer` is skipped and the
/// pixel slice is cloned once before swapping RGBA -> BGRA in-place.
///
/// # Errors
///
/// Returns [`ImageError::TooLarge`] on dimension overflow, [`ImageError::Decode`] on invalid
/// buffer lengths, or any error propagated from `transformer`.
pub fn build_render_image<F>(
    image: &DecodedImage,
    transform: ImageTransform,
    transformer: F,
) -> Result<Arc<RenderImage>, ImageError>
where
    F: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
{
    build_render_image_with_color(
        image,
        transform,
        ColorManagementMode::Off,
        None,
        |_, _, _, _| {},
        transformer,
    )
}

/// Build a CPU fallback frame after applying the same color-management mode/monitor profile
/// as the main presentation path. Rgba16F sources first pass through the SDR sRGB fallback;
/// its source primaries are retained with sRGB transfer because those bytes are sRGB-encoded.
///
/// # Errors
///
/// Same failure modes as [`build_render_image`].
pub fn build_render_image_with_color<F, C>(
    image: &DecodedImage,
    transform: ImageTransform,
    mode: ColorManagementMode,
    monitor_icc: Option<&[u8]>,
    color_manager: C,
    transformer: F,
) -> Result<Arc<RenderImage>, ImageError>
where
    F: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
    C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
{
    let expected = u64::from(image.width)
        .checked_mul(u64::from(image.height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| {
            ImageError::TooLarge(format!(
                "RGBA dimensions overflow: {}x{}",
                image.width, image.height
            ))
        })?;

    let mut bytes = image.to_rgba8_sdr().into_owned();
    if bytes.len() != expected {
        return Err(ImageError::Decode(format!(
            "invalid RGBA buffer length for {}x{}: expected {expected} bytes, got {}",
            image.width,
            image.height,
            bytes.len()
        )));
    }

    if mode != ColorManagementMode::Off {
        let effective = if image.as_rgba16f().is_some() {
            // to_rgba8_sdr() linearizes HDR/EXR/float input and encodes with the sRGB OETF.
            ColorInfo {
                primaries: image.color.primaries,
                transfer: rv_core::TransferFunction::Srgb,
                is_hdr: false,
                hdr_metadata: None,
                icc_profile: None,
                icc_description: None,
                gain_map: None,
            }
        } else {
            image.color.clone()
        };
        color_manager(&mut bytes, &effective, mode, monitor_icc);
    }

    let (out_w, out_h, mut bytes) = if transform.is_identity() {
        (image.width, image.height, bytes)
    } else {
        transformer(transform, image.width, image.height, &bytes)?
    };

    rgba_to_bgra_in_place(&mut bytes);
    bgra8_to_render_image(out_w, out_h, bytes)
}

/// Single-entry cache keyed by `(LoadId, ImageTransform)` so pan/zoom/resize never rebuilds pixels.
type FallbackCacheEntry = (
    LoadId,
    ImageTransform,
    ColorManagementMode,
    Option<Arc<[u8]>>,
    Arc<RenderImage>,
);

/// Single-entry cache keyed by load id, transform, color mode and monitor ICC identity.
#[derive(Default)]
pub struct RenderImageCache {
    entry: Option<FallbackCacheEntry>,
}

impl RenderImageCache {
    /// Drop any cached [`RenderImage`].
    pub fn clear(&mut self) {
        self.entry = None;
    }

    /// Return a cached [`RenderImage`] for `(id, transform)` or build and store a new one.
    ///
    /// Any stale entry is dropped before allocating the new image buffer to bound peak memory.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`build_render_image`].
    pub fn get_or_build<F>(
        &mut self,
        id: LoadId,
        image: &DecodedImage,
        transform: ImageTransform,
        transformer: F,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        F: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
    {
        self.get_or_build_with_color(
            id,
            image,
            transform,
            ColorManagementMode::Off,
            None,
            |_, _, _, _| {},
            transformer,
        )
    }

    /// Return a cached fallback frame for `(id, transform, color mode, monitor ICC identity)`
    /// or rebuild it with `color_manager` and the geometric `transformer`.
    ///
    /// # Errors
    ///
    /// Propagates errors from [`build_render_image_with_color`].
    #[expect(
        clippy::too_many_arguments,
        reason = "CPU fallback cache key and color manager require explicit inputs"
    )]
    pub fn get_or_build_with_color<F, C>(
        &mut self,
        id: LoadId,
        image: &DecodedImage,
        transform: ImageTransform,
        mode: ColorManagementMode,
        monitor_icc: Option<Arc<[u8]>>,
        color_manager: C,
        transformer: F,
    ) -> Result<Arc<RenderImage>, ImageError>
    where
        F: FnOnce(ImageTransform, u32, u32, &[u8]) -> Result<(u32, u32, Vec<u8>), ImageError>,
        C: Fn(&mut [u8], &ColorInfo, ColorManagementMode, Option<&[u8]>),
    {
        if let Some((cached_id, cached_transform, cached_mode, cached_icc, render_image)) =
            &self.entry
            && *cached_id == id
            && *cached_transform == transform
            && *cached_mode == mode
            && match (cached_icc.as_ref(), monitor_icc.as_ref()) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.as_ref() == b.as_ref(),
                _ => false,
            }
        {
            return Ok(Arc::clone(render_image));
        }

        self.entry = None;
        let render_image = build_render_image_with_color(
            image,
            transform,
            mode,
            monitor_icc.as_deref(),
            color_manager,
            transformer,
        )?;
        self.entry = Some((id, transform, mode, monitor_icc, Arc::clone(&render_image)));
        Ok(render_image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::FormatKind;

    #[test]
    fn rgba8_to_bgra8_swaps_red_and_blue_channels_preserving_alpha() {
        let mut pixels = vec![10, 20, 30, 40, 255, 0, 128, 200];
        rgba_to_bgra_in_place(&mut pixels);
        assert_eq!(pixels, vec![30, 20, 10, 40, 128, 0, 255, 200]);
    }

    #[test]
    fn build_render_image_applies_non_identity_transform_via_callback() {
        let decoded =
            DecodedImage::from_rgba8(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255], FormatKind::Png);
        let mut transform = ImageTransform::new();
        transform.rotate_cw();
        let mut called = false;

        let render = build_render_image(&decoded, transform, |tr, w, h, bytes| {
            called = true;
            assert_eq!(tr, transform);
            assert_eq!((w, h), (2, 1));
            Ok((1, 2, bytes.to_vec()))
        })
        .expect("build_render_image should succeed");

        assert!(called);
        assert_eq!(
            render.size(0),
            gpui::size(gpui::DevicePixels(1), gpui::DevicePixels(2))
        );
    }

    #[test]
    fn render_image_cache_reuses_same_id_and_transform_and_invalidates_on_change() {
        let decoded = DecodedImage::from_rgba8(1, 1, vec![1, 2, 3, 255], FormatKind::Png);
        let mut cache = RenderImageCache::default();
        let id1 = LoadId::new(1);
        let id2 = LoadId::new(2);
        let identity = ImageTransform::new();
        let mut rotated = ImageTransform::new();
        rotated.rotate_cw();

        let first = cache
            .get_or_build(id1, &decoded, identity, |_, w, h, b| Ok((w, h, b.to_vec())))
            .expect("first build");
        let second = cache
            .get_or_build(id1, &decoded, identity, |_, _, _, _| {
                panic!("transformer must not run on cache hit")
            })
            .expect("cache hit");
        assert!(Arc::ptr_eq(&first, &second));

        let after_rotate = cache
            .get_or_build(id1, &decoded, rotated, |_, w, h, b| Ok((w, h, b.to_vec())))
            .expect("transform miss");
        assert!(!Arc::ptr_eq(&first, &after_rotate));

        let after_nav = cache
            .get_or_build(id2, &decoded, identity, |_, w, h, b| Ok((w, h, b.to_vec())))
            .expect("load id miss");
        assert!(!Arc::ptr_eq(&after_rotate, &after_nav));
    }

    #[test]
    fn build_render_image_rejects_invalid_buffer_length() {
        let bad = DecodedImage::from_rgba8(2, 2, vec![0; 4], FormatKind::Png);
        let err = build_render_image(&bad, ImageTransform::new(), |_, w, h, b| {
            Ok((w, h, b.to_vec()))
        })
        .expect_err("short buffer should fail");
        assert!(matches!(err, ImageError::Decode(_)));
    }

    #[test]
    fn build_render_image_uses_sdr_fallback_for_rgba16f() {
        let decoded =
            DecodedImage::from_rgba16f(1, 1, vec![0x3c00, 0x0000, 0x0000, 0x3c00], FormatKind::Hdr);
        let render = build_render_image(&decoded, ImageTransform::new(), |_, _, _, _| {
            panic!("identity transform must not invoke the transformer")
        })
        .expect("RGBA16F fallback should build a RenderImage");
        assert_eq!(
            render.size(0),
            gpui::size(gpui::DevicePixels(1), gpui::DevicePixels(1))
        );
    }

    fn panic_identity_transform(
        _: ImageTransform,
        _: u32,
        _: u32,
        _: &[u8],
    ) -> Result<(u32, u32, Vec<u8>), ImageError> {
        panic!("identity geometric transform must not run")
    }

    #[test]
    fn render_image_cache_invalidates_on_color_mode_monitor_identity_and_manages_rgba16f_fallback()
    {
        use rv_core::{ColorPrimaries, TransferFunction};
        let source_color = ColorInfo {
            primaries: ColorPrimaries::DisplayP3,
            transfer: TransferFunction::Srgb,
            ..ColorInfo::srgb()
        };
        let decoded = DecodedImage::from_rgba8(1, 1, vec![180, 120, 60, 255], FormatKind::Png)
            .with_color(source_color);
        let calls = std::cell::RefCell::new(Vec::new());
        let manager = |pixels: &mut [u8], color: &ColorInfo, mode, monitor: Option<&[u8]>| {
            calls
                .borrow_mut()
                .push((color.clone(), mode, monitor.map(<[u8]>::to_vec)));
            pixels[0] = match mode {
                ColorManagementMode::Off => 0,
                ColorManagementMode::Srgb => 1,
                ColorManagementMode::Monitor => 2,
            };
            if let Some(icc) = monitor {
                pixels[1] = icc.first().copied().unwrap_or(0);
            }
        };
        let transform = ImageTransform::new();
        let id = LoadId::new(7);
        let mut cache = RenderImageCache::default();
        let first = cache
            .get_or_build_with_color(
                id,
                &decoded,
                transform,
                ColorManagementMode::Srgb,
                None,
                manager,
                panic_identity_transform,
            )
            .expect("srgb fallback");
        let hit = cache
            .get_or_build_with_color(
                id,
                &decoded,
                transform,
                ColorManagementMode::Srgb,
                None,
                manager,
                panic_identity_transform,
            )
            .expect("srgb cache hit");
        assert!(Arc::ptr_eq(&first, &hit));
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(calls.borrow()[0].1, ColorManagementMode::Srgb);
        assert_eq!(calls.borrow()[0].2, None);

        let monitor_bytes: Arc<[u8]> = Arc::from(vec![5u8, 6, 7]);
        let monitor = cache
            .get_or_build_with_color(
                id,
                &decoded,
                transform,
                ColorManagementMode::Monitor,
                Some(Arc::clone(&monitor_bytes)),
                manager,
                panic_identity_transform,
            )
            .expect("monitor fallback");
        assert!(!Arc::ptr_eq(&first, &monitor));
        assert_eq!(calls.borrow().len(), 2);
        assert_eq!(calls.borrow()[1].1, ColorManagementMode::Monitor);
        assert_eq!(calls.borrow()[1].2.as_deref(), Some(&[5u8, 6, 7][..]));
        // Equal monitor profile bytes hit the cache even when the Arc is freshly allocated.
        let monitor_hit = cache
            .get_or_build_with_color(
                id,
                &decoded,
                transform,
                ColorManagementMode::Monitor,
                Some(Arc::from(vec![5u8, 6, 7])),
                manager,
                panic_identity_transform,
            )
            .expect("monitor identity cache hit");
        assert!(Arc::ptr_eq(&monitor, &monitor_hit));
        assert_eq!(calls.borrow().len(), 2);

        // A different monitor ICC identity must invalidate and re-run color management.
        let monitor_changed = cache
            .get_or_build_with_color(
                id,
                &decoded,
                transform,
                ColorManagementMode::Monitor,
                Some(Arc::from(vec![9u8, 9])),
                manager,
                panic_identity_transform,
            )
            .expect("monitor profile change");
        assert!(!Arc::ptr_eq(&monitor, &monitor_changed));
        assert_eq!(calls.borrow().len(), 3);
        assert_eq!(calls.borrow()[2].2.as_deref(), Some(&[9u8, 9][..]));

        // Off bypasses color management entirely and still keys cache invalidation.
        let off = cache
            .get_or_build_with_color(
                id,
                &decoded,
                transform,
                ColorManagementMode::Off,
                None,
                manager,
                panic_identity_transform,
            )
            .expect("off fallback");
        assert!(!Arc::ptr_eq(&monitor_changed, &off));
        assert_eq!(calls.borrow().len(), 3, "Off must bypass color_manager");

        // Rgba16F CPU fallback presents the effective sRGB-encoded color info (not linear HDR).
        let hdr =
            DecodedImage::from_rgba16f(1, 1, vec![0x3c00, 0x0000, 0x0000, 0x3c00], FormatKind::Hdr)
                .with_color(ColorInfo {
                    primaries: ColorPrimaries::Bt2020,
                    transfer: TransferFunction::Linear,
                    is_hdr: true,
                    icc_profile: Some(Arc::from(vec![1u8, 2, 3])),
                    icc_description: Some("wide gamut".to_owned()),
                    ..ColorInfo::srgb()
                });
        let _ = cache
            .get_or_build_with_color(
                LoadId::new(8),
                &hdr,
                transform,
                ColorManagementMode::Srgb,
                None,
                manager,
                panic_identity_transform,
            )
            .expect("rgba16f cpu fallback");
        let last = calls
            .borrow()
            .last()
            .cloned()
            .expect("manager invoked for rgba16f");
        assert_eq!(last.1, ColorManagementMode::Srgb);
        assert_eq!(last.0.primaries, ColorPrimaries::Bt2020);
        assert_eq!(last.0.transfer, TransferFunction::Srgb);
        assert!(!last.0.is_hdr);
        assert!(last.0.icc_profile.is_none());
    }
}
