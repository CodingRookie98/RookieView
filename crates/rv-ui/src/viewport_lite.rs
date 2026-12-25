// SPDX-License-Identifier: GPL-3.0-only
//! GPUI `RenderImage` conversion (RGBA8 -> BGRA8) and `(LoadId, ImageTransform)` cache.

use std::sync::Arc;

use gpui::RenderImage;
use rv_core::{DecodedImage, ImageError, ImageTransform, LoadId};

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

    let sdr = image.to_rgba8_sdr();
    let source = sdr.as_ref();
    if source.len() != expected {
        return Err(ImageError::Decode(format!(
            "invalid RGBA buffer length for {}x{}: expected {expected} bytes, got {}",
            image.width,
            image.height,
            source.len()
        )));
    }

    let (out_w, out_h, mut bytes) = if transform.is_identity() {
        (image.width, image.height, source.to_vec())
    } else {
        transformer(transform, image.width, image.height, source)?
    };

    rgba_to_bgra_in_place(&mut bytes);
    bgra8_to_render_image(out_w, out_h, bytes)
}

/// Single-entry cache keyed by `(LoadId, ImageTransform)` so pan/zoom/resize never rebuilds pixels.
#[derive(Default)]
pub struct RenderImageCache {
    entry: Option<(LoadId, ImageTransform, Arc<RenderImage>)>,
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
        if let Some((cached_id, cached_transform, render_image)) = &self.entry
            && *cached_id == id
            && *cached_transform == transform
        {
            return Ok(Arc::clone(render_image));
        }

        self.entry = None;
        let render_image = build_render_image(image, transform, transformer)?;
        self.entry = Some((id, transform, Arc::clone(&render_image)));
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
}
