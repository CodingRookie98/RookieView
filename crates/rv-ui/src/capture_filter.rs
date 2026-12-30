// SPDX-License-Identifier: GPL-3.0-only
//! Streaming pixel decoding, spatial convolution kernels, tone mapping, and adjustments
//! shared by the CPU capture pipeline.

use rv_core::{
    ColorChannelView, ColorEffect, DecodedImage, ImageAdjustments, ImageError, ImageFilterKind,
    PixelBuffer, ToneMapOperator, half_to_f32,
};

use super::{RollingRowRing, capture_filter_ring_rows, validate_capture_budget};
use crate::presenter::SurfaceRenderEffects;

const SOFT_KERNEL_WEIGHTS: [[f32; 3]; 3] = [[1.0, 2.0, 1.0], [2.0, 4.0, 2.0], [1.0, 2.0, 1.0]];
const BINOMIAL_5: [f32; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];

fn srgb_to_linear(channel: f32) -> f32 {
    let x = channel.max(0.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_oetf(channel: f32) -> f32 {
    let x = channel.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn bt2408_channel(channel: f32) -> f32 {
    let value = channel.max(0.0);
    if value <= 0.75 {
        value
    } else {
        0.75 + 0.25 * (1.0 - (-(value - 0.75) / 0.75).exp())
    }
}

fn tone_map_rgb(rgb: [f32; 3], operator: ToneMapOperator) -> [f32; 3] {
    match operator {
        ToneMapOperator::Reinhard => rgb.map(|channel| {
            let value = channel.max(0.0);
            value / (1.0 + value)
        }),
        ToneMapOperator::Clip => rgb.map(|channel| channel.clamp(0.0, 1.0)),
        ToneMapOperator::Bt2408 => rgb.map(bt2408_channel),
    }
}

fn apply_adjustments(rgb: [f32; 3], adjustments: ImageAdjustments) -> [f32; 3] {
    let brightness = adjustments.brightness / 100.0;
    let contrast = adjustments.contrast / 100.0;
    let saturation = adjustments.saturation / 100.0;
    let gamma = adjustments.gamma.max(0.2);
    let mut out = rgb.map(|value| value.max(0.0) + brightness);
    out = out.map(|value| (value - 0.5) * (1.0 + contrast) + 0.5);
    let luma = 0.2126 * out[0].max(0.0) + 0.7152 * out[1].max(0.0) + 0.0722 * out[2].max(0.0);
    let saturation_factor = 1.0 + saturation;
    out = out.map(|value| luma + (value - luma) * saturation_factor);
    out = out.map(|value| value.max(0.0).powf(1.0 / gamma));
    if adjustments.invert {
        out = out.map(|value| 1.0 - value);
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

#[inline]
fn decode_rgba8_pixel(pixel: &[u8; 4]) -> [f32; 4] {
    [
        f32::from(pixel[0]) / 255.0,
        f32::from(pixel[1]) / 255.0,
        f32::from(pixel[2]) / 255.0,
        f32::from(pixel[3]) / 255.0,
    ]
}

#[inline]
fn decode_rgba16f_pixel(pixel: &[u16; 4]) -> [f32; 4] {
    [
        half_to_f32(pixel[0]),
        half_to_f32(pixel[1]),
        half_to_f32(pixel[2]),
        half_to_f32(pixel[3]),
    ]
}

pub(super) fn decode_source_row(
    pixels: &PixelBuffer,
    row_y: usize,
    width: usize,
    dst: &mut [[f32; 4]],
) {
    let row_start = row_y * width * 4;
    let row_end = row_start + width * 4;
    match pixels {
        PixelBuffer::Rgba8(bytes) => {
            for (src, out) in bytes[row_start..row_end]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.iter_mut())
            {
                *out = decode_rgba8_pixel(src);
            }
        }
        PixelBuffer::Rgba16F(words) => {
            for (src, out) in words[row_start..row_end]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst.iter_mut())
            {
                *out = decode_rgba16f_pixel(src);
            }
        }
    }
}

#[inline]
fn filter_pixel_from_ring(
    rows_3: [&[[f32; 4]]; 3],
    rows_5: Option<[&[[f32; 4]]; 5]>,
    x: usize,
    max_x: usize,
    filter: ImageFilterKind,
) -> [f32; 4] {
    let center = rows_3[1][x];
    let mut soft = [0.0_f32; 3];
    for (row_idx, row) in rows_3.iter().enumerate() {
        for (col_idx, dx) in (-1_isize..=1).enumerate() {
            let cx = x.saturating_add_signed(dx).min(max_x);
            let weight = SOFT_KERNEL_WEIGHTS[row_idx][col_idx];
            let neighbor = row[cx];
            for channel in 0..3 {
                soft[channel] += neighbor[channel] * weight;
            }
        }
    }
    for channel in &mut soft {
        *channel = (*channel / 16.0).max(0.0);
    }
    if filter == ImageFilterKind::Soften {
        return [soft[0], soft[1], soft[2], center[3]];
    }
    let Some(rows_5) = rows_5 else {
        return [soft[0], soft[1], soft[2], center[3]];
    };
    let mut wide = [0.0_f32; 3];
    for (row_idx, row) in rows_5.iter().enumerate() {
        let wy = BINOMIAL_5[row_idx];
        for (col_idx, dx) in (-2_isize..=2).enumerate() {
            let cx = x.saturating_add_signed(dx).min(max_x);
            let weight = BINOMIAL_5[col_idx] * wy;
            let neighbor = row[cx];
            for channel in 0..3 {
                wide[channel] += neighbor[channel] * weight;
            }
        }
    }
    let mut sharp = [0.0_f32; 3];
    for channel in 0..3 {
        let blurred = (wide[channel] / 256.0).max(0.0);
        sharp[channel] = (soft[channel] + 0.5 * (soft[channel] - blurred)).max(0.0);
    }
    [sharp[0], sharp[1], sharp[2], center[3]]
}

#[derive(Clone, Copy)]
struct ShadeParams {
    is_float: bool,
    is_hdr: bool,
    adjustments: ImageAdjustments,
    exposure: f32,
    tone_map_operator: ToneMapOperator,
    channel_view: ColorChannelView,
}

#[inline]
fn shade_and_quantize_pixel(pixel: [f32; 4], shade: &ShadeParams) -> [u8; 4] {
    if shade.channel_view == ColorChannelView::Alpha {
        let a = quantize_channel(pixel[3]);
        return [a, a, a, 255];
    }
    let mut rgb = [pixel[0], pixel[1], pixel[2]];
    if !shade.is_float {
        rgb = rgb.map(srgb_to_linear);
    }
    rgb = apply_adjustments(rgb, shade.adjustments);
    rgb = rgb.map(|value| value * shade.exposure);
    let isolated = match shade.channel_view {
        ColorChannelView::Red => Some(rgb[0]),
        ColorChannelView::Green => Some(rgb[1]),
        ColorChannelView::Blue => Some(rgb[2]),
        ColorChannelView::Rgb | ColorChannelView::Alpha => None,
    };
    if let Some(ch) = isolated {
        rgb = [ch, ch, ch];
    }
    if shade.is_hdr {
        rgb = tone_map_rgb(rgb, shade.tone_map_operator);
    }
    let alpha = if isolated.is_some() {
        255
    } else {
        quantize_channel(pixel[3])
    };
    [
        quantize_channel(srgb_oetf(rgb[0])),
        quantize_channel(srgb_oetf(rgb[1])),
        quantize_channel(srgb_oetf(rgb[2])),
        alpha,
    ]
}

fn process_filtered_rows(
    image: &DecodedImage,
    width: usize,
    height: usize,
    filter: ImageFilterKind,
    shade: &ShadeParams,
    out: &mut [u8],
) -> Result<(), ImageError> {
    let radius = match filter {
        ImageFilterKind::None => 0,
        ImageFilterKind::Soften => 1,
        ImageFilterKind::SoftenAndSharpen => 2,
    };
    let ring_rows = capture_filter_ring_rows(filter).min(height);
    let mut ring = RollingRowRing::new(width, ring_rows)?;
    let max_x = width - 1;
    let max_y = height - 1;
    let mut loaded_until = 0_usize;
    for y in 0..height {
        let max_needed = (y + radius).min(max_y);
        while loaded_until <= max_needed {
            ring.load_row(&image.pixels, loaded_until);
            loaded_until += 1;
        }
        let row_m1 = ring.row(y.saturating_sub(1));
        let row_0 = ring.row(y);
        let row_p1 = ring.row((y + 1).min(max_y));
        let rows_3 = [row_m1, row_0, row_p1];
        let rows_5 = (filter == ImageFilterKind::SoftenAndSharpen).then(|| {
            [
                ring.row(y.saturating_sub(2)),
                row_m1,
                row_0,
                row_p1,
                ring.row((y + 2).min(max_y)),
            ]
        });
        let out_row_start = y * width * 4;
        let out_row = &mut out[out_row_start..out_row_start + width * 4];
        for (x, dst) in out_row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let filtered = filter_pixel_from_ring(rows_3, rows_5, x, max_x, filter);
            *dst = shade_and_quantize_pixel(filtered, shade);
        }
    }
    Ok(())
}

pub(super) fn quantize_channel(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub(super) fn process_pixels(
    image: &DecodedImage,
    effects: &SurfaceRenderEffects,
) -> Result<Vec<u8>, ImageError> {
    let expected = validate_capture_budget(image.width, image.height)?;
    let width = usize::try_from(image.width)
        .map_err(|_| ImageError::TooLarge(format!("invalid width {}", image.width)))?;
    let height = usize::try_from(image.height)
        .map_err(|_| ImageError::TooLarge(format!("invalid height {}", image.height)))?;
    let is_float = match &image.pixels {
        PixelBuffer::Rgba8(bytes) => {
            if bytes.len() != expected {
                return Err(ImageError::Decode(format!(
                    "invalid RGBA8 buffer length for {}x{}: expected {expected} bytes, got {}",
                    image.width,
                    image.height,
                    bytes.len()
                )));
            }
            false
        }
        PixelBuffer::Rgba16F(words) => {
            if words.len() != expected {
                return Err(ImageError::Decode(format!(
                    "invalid RGBA16F buffer length for {}x{}: expected {expected} elements, got {}",
                    image.width,
                    image.height,
                    words.len()
                )));
            }
            true
        }
    };
    let adjustments = effects.adjustments.clamped();
    let exposure = 2.0_f32.powf(adjustments.exposure_ev);
    let shade = ShadeParams {
        is_float,
        is_hdr: image.color.is_hdr,
        adjustments,
        exposure,
        tone_map_operator: effects.tone_map_operator,
        channel_view: effects.channel_view,
    };
    let mut out = super::try_alloc_zeroed(expected, 0_u8, "capture output")?;
    if effects.image_filter == ImageFilterKind::None {
        match &image.pixels {
            PixelBuffer::Rgba8(bytes) => {
                for (src, dst) in bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(out.as_chunks_mut::<4>().0.iter_mut())
                {
                    *dst = shade_and_quantize_pixel(decode_rgba8_pixel(src), &shade);
                }
            }
            PixelBuffer::Rgba16F(words) => {
                for (src, dst) in words
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(out.as_chunks_mut::<4>().0.iter_mut())
                {
                    *dst = shade_and_quantize_pixel(decode_rgba16f_pixel(src), &shade);
                }
            }
        }
        return Ok(out);
    }
    process_filtered_rows(image, width, height, effects.image_filter, &shade, &mut out)?;
    Ok(out)
}

pub(super) fn process_single_channel_cm<C>(
    image: &DecodedImage,
    expected: usize,
    effective_color: &rv_core::ColorInfo,
    effects: &SurfaceRenderEffects,
    color_manager: &C,
) -> Result<Vec<u8>, ImageError>
where
    C: Fn(&mut [u8], &rv_core::ColorInfo, rv_core::ColorManagementMode, Option<&[u8]>),
{
    let mut rgba8 = if let Some(bytes) = image.as_rgba8() {
        if bytes.len() != expected {
            return Err(ImageError::Decode(format!(
                "invalid RGBA8 buffer length for {}x{}: expected {expected} bytes, got {}",
                image.width,
                image.height,
                bytes.len()
            )));
        }
        let mut working = Vec::new();
        working.try_reserve_exact(expected).map_err(|err| {
            ImageError::TooLarge(format!(
                "failed to allocate capture working copy ({expected} bytes): {err}"
            ))
        })?;
        working.extend_from_slice(bytes);
        color_manager(
            &mut working,
            effective_color,
            rv_core::ColorManagementMode::Srgb,
            None,
        );
        let working_img =
            DecodedImage::from_rgba8(image.width, image.height, working, image.format);
        process_pixels(&working_img, effects)?
    } else {
        process_pixels(image, effects)?
    };
    if effects.color_management_mode == rv_core::ColorManagementMode::Monitor {
        color_manager(
            &mut rgba8,
            &rv_core::ColorInfo::srgb(),
            rv_core::ColorManagementMode::Monitor,
            effects.monitor_icc.as_deref(),
        );
    }
    Ok(rgba8)
}
