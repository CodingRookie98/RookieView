// SPDX-License-Identifier: GPL-3.0-only
//! Pixel-buffer geometric transforms (flip first, then clockwise quarter-turn rotation).

use rv_core::{DecodedImage, ImageError, ImageTransform};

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
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| {
            ImageError::TooLarge(format!("RGBA dimensions overflow: {width}x{height}"))
        })?;

    let actual = rgba.len();
    if actual != expected {
        return Err(ImageError::Decode(format!(
            "invalid RGBA buffer length for {width}x{height}: expected {expected} bytes, got {actual}"
        )));
    }

    let (out_w, out_h) = transform.size_after(width, height);
    if transform.is_identity() {
        return Ok((out_w, out_h, rgba.to_vec()));
    }

    let mut out = Vec::new();
    out.try_reserve_exact(expected).map_err(|err| {
        ImageError::TooLarge(format!(
            "failed to allocate {expected} bytes for RGBA output: {err}"
        ))
    })?;
    out.resize(expected, 0);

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
            out[dst_offset..dst_offset + 4].copy_from_slice(&rgba[src_offset..src_offset + 4]);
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

/// Apply `transform` to a [`DecodedImage`], returning a new [`DecodedImage`] with the same format.
///
/// # Errors
///
/// Propagates [`ImageError::TooLarge`] and [`ImageError::Decode`] from [`transform_rgba8`].
pub fn transform_decoded(
    image: &DecodedImage,
    transform: ImageTransform,
) -> Result<DecodedImage, ImageError> {
    let (width, height, rgba8) =
        transform_rgba8(transform, image.width, image.height, &image.rgba8)?;
    Ok(DecodedImage {
        width,
        height,
        rgba8,
        format: image.format,
    })
}
