// SPDX-License-Identifier: GPL-3.0-only
//! Pixel-buffer geometric transforms (flip first, then clockwise quarter-turn rotation).

use rv_core::{DecodedImage, ImageError, ImageTransform, PixelBuffer};

/// Apply `transform` to a tightly-packed RGBA8 pixel buffer, returning `(width, height, rgba8)`.
///
/// Transform order is flip first (in source coordinates), then clockwise rotation.
///
/// # Errors
///
/// Returns [`ImageError::TooLarge`] when `width * height * 4` overflows `usize` or when
/// reserving the output buffer fails, and [`ImageError::Decode`] when `rgba.len()` does
/// not match `width * height * 4`.
pub fn transform_rgba8(
    transform: ImageTransform,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(u32, u32, Vec<u8>), ImageError> {
    transform_pixels(transform, width, height, rgba, "RGBA")
}

/// Apply `transform` to a tightly-packed linear RGBA16F pixel buffer.
///
/// Same element-order semantics as [`transform_rgba8`] with four `u16` words per pixel.
///
/// # Errors
///
/// Returns [`ImageError::TooLarge`] on dimension overflow or allocation failure, and
/// [`ImageError::Decode`] when `rgba16f.len()` does not match `width * height * 4`.
pub fn transform_rgba16f(
    transform: ImageTransform,
    width: u32,
    height: u32,
    rgba16f: &[u16],
) -> Result<(u32, u32, Vec<u16>), ImageError> {
    transform_pixels(transform, width, height, rgba16f, "RGBA16F")
}

fn transform_pixels<T: Copy + Default>(
    transform: ImageTransform,
    width: u32,
    height: u32,
    source: &[T],
    label: &str,
) -> Result<(u32, u32, Vec<T>), ImageError> {
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|elements| usize::try_from(elements).ok())
        .ok_or_else(|| {
            ImageError::TooLarge(format!("{label} dimensions overflow: {width}x{height}"))
        })?;

    let actual = source.len();
    if actual != expected {
        return Err(ImageError::Decode(format!(
            "invalid {label} buffer length for {width}x{height}: expected {expected} elements, got {actual}"
        )));
    }

    let (out_w, out_h) = transform.size_after(width, height);
    if transform.is_identity() {
        return Ok((out_w, out_h, source.to_vec()));
    }

    let mut out = Vec::new();
    out.try_reserve_exact(expected).map_err(|err| {
        ImageError::TooLarge(format!(
            "failed to allocate {expected} elements for {label} output: {err}"
        ))
    })?;
    out.resize(expected, T::default());

    let src_w = width as usize;
    let dst_w = out_w as usize;
    for y in 0..height {
        for x in 0..width {
            let flipped_x = if transform.is_flip_horizontal() {
                width - 1 - x
            } else {
                x
            };
            let flipped_y = if transform.is_flip_vertical() {
                height - 1 - y
            } else {
                y
            };
            let (dst_x, dst_y) =
                map_rotated_coords(transform.rotation(), width, height, flipped_x, flipped_y);
            let src_offset = (y as usize * src_w + x as usize) * 4;
            let dst_offset = (dst_y as usize * dst_w + dst_x as usize) * 4;
            out[dst_offset..dst_offset + 4].copy_from_slice(&source[src_offset..src_offset + 4]);
        }
    }

    Ok((out_w, out_h, out))
}

fn map_rotated_coords(rotation: u16, width: u32, height: u32, x: u32, y: u32) -> (u32, u32) {
    match rotation {
        90 => (height - 1 - y, x),
        180 => (width - 1 - x, height - 1 - y),
        270 => (y, width - 1 - x),
        _ => (x, y),
    }
}

/// Apply `transform` to a [`DecodedImage`], returning a new [`DecodedImage`] that preserves the
/// pixel buffer variant (RGBA8 or linear RGBA16F), [`ColorInfo`](rv_core::ColorInfo), and format.
///
/// # Errors
///
/// Propagates [`ImageError::TooLarge`] and [`ImageError::Decode`] from [`transform_rgba8`] /
/// [`transform_rgba16f`].
pub fn transform_decoded(
    image: &DecodedImage,
    transform: ImageTransform,
) -> Result<DecodedImage, ImageError> {
    let (width, height, pixels) = match &image.pixels {
        PixelBuffer::Rgba8(bytes) => {
            let (width, height, out) =
                transform_rgba8(transform, image.width, image.height, bytes)?;
            (width, height, PixelBuffer::Rgba8(out))
        }
        PixelBuffer::Rgba16F(words) => {
            let (width, height, out) =
                transform_rgba16f(transform, image.width, image.height, words)?;
            (width, height, PixelBuffer::Rgba16F(out))
        }
    };
    Ok(DecodedImage {
        width,
        height,
        pixels,
        color: image.color.clone(),
        format: image.format,
    })
}
