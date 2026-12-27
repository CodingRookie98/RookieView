// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 pure-Rust RGBA8 encoding: PNG, Win32 CF_DIB payloads, and atomic file saves.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rv_core::{FormatKind, ImageError};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn validate_rgba8(width: u32, height: u32, rgba8: &[u8]) -> Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Decode(format!(
            "cannot encode zero-dimension RGBA8 image: {width}x{height}"
        )));
    }
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| ImageError::Decode(format!("RGBA8 size overflow for {width}x{height}")))?;
    if u64::try_from(rgba8.len()).ok() != Some(expected) {
        return Err(ImageError::Decode(format!(
            "RGBA8 buffer length {} does not match {width}x{height} (expected {expected} bytes)",
            rgba8.len()
        )));
    }
    crate::check_dimensions(width, height)?;
    Ok(())
}

/// Encode RGBA8 pixels as a lossless PNG (alpha preserved).
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for zero dimensions or a mismatched buffer length and
/// [`ImageError::TooLarge`] when decoder resource limits are exceeded.
pub fn encode_png_rgba8(width: u32, height: u32, rgba8: &[u8]) -> Result<Vec<u8>, ImageError> {
    encode_rgba8(width, height, rgba8, FormatKind::Png)
}

/// Encode RGBA8 pixels as a Win32 `CF_DIB` payload.
///
/// The payload starts with a 40-byte `BITMAPINFOHEADER` (32-bit `BI_RGB`, positive height for
/// bottom-up row order, no color table) followed by bottom-up BGRA pixels with alpha intact.
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for zero dimensions or a mismatched buffer length and
/// [`ImageError::TooLarge`] when decoder resource limits are exceeded.
pub fn encode_cf_dib_rgba8(width: u32, height: u32, rgba8: &[u8]) -> Result<Vec<u8>, ImageError> {
    validate_rgba8(width, height, rgba8)?;
    let pixel_bytes = width as usize * height as usize * 4;
    let size_image = u32::try_from(pixel_bytes).map_err(|_| {
        ImageError::Decode(format!(
            "CF_DIB pixel payload too large for {width}x{height}"
        ))
    })?;
    let mut dib = Vec::with_capacity(40 + pixel_bytes);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(width as i32).to_le_bytes());
    dib.extend_from_slice(&(height as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&size_image.to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]);

    let row_bytes = width as usize * 4;
    for row in (0..height as usize).rev() {
        let start = row * row_bytes;
        for pixel in rgba8[start..start + row_bytes].as_chunks::<4>().0 {
            dib.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    Ok(dib)
}

/// Encode RGBA8 pixels into an in-memory image container.
///
/// Supports PNG (alpha preserved), JPEG (RGB, lossy), BMP, lossless WebP, and TIFF.
///
/// # Errors
///
/// Returns [`ImageError::Decode`] for invalid RGBA8 input, [`ImageError::TooLarge`] when
/// resource limits are exceeded, [`ImageError::Unsupported`] for other formats, and
/// [`ImageError::Decode`] if the encoder rejects the image.
pub fn encode_rgba8(
    width: u32,
    height: u32,
    rgba8: &[u8],
    format: FormatKind,
) -> Result<Vec<u8>, ImageError> {
    validate_rgba8(width, height, rgba8)?;
    if !matches!(
        format,
        FormatKind::Png | FormatKind::Jpeg | FormatKind::Bmp | FormatKind::Webp | FormatKind::Tiff
    ) {
        return Err(ImageError::Unsupported(format!(
            "unsupported image save format: {format:?}"
        )));
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba8.to_vec())
        .ok_or_else(|| ImageError::Decode("RGBA8 buffer does not match image dimensions".into()))?;
    let image = image::DynamicImage::ImageRgba8(buffer);
    let mut out = Vec::new();
    let mut cursor = Cursor::new(&mut out);
    let result = match format {
        FormatKind::Png => image.write_to(&mut cursor, image::ImageFormat::Png),
        FormatKind::Jpeg => {
            let rgb = image::DynamicImage::ImageRgb8(image.to_rgb8());
            rgb.write_to(&mut cursor, image::ImageFormat::Jpeg)
        }
        FormatKind::Bmp => image.write_to(&mut cursor, image::ImageFormat::Bmp),
        FormatKind::Webp => image.write_to(&mut cursor, image::ImageFormat::WebP),
        FormatKind::Tiff => image.write_to(&mut cursor, image::ImageFormat::Tiff),
        _ => {
            return Err(ImageError::Unsupported(format!(
                "unsupported image save format: {format:?}"
            )));
        }
    };
    result.map_err(crate::map_image_error)?;
    Ok(out)
}

fn sibling_temp_path(target: &Path) -> io::Result<PathBuf> {
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "save path has no file name"))?;
    let counter = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let mut temp_name = OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(format!(".{}.{}.tmp", std::process::id(), counter));
    Ok(parent.join(temp_name))
}

fn create_sibling_temp(target: &Path) -> io::Result<(PathBuf, fs::File)> {
    for _ in 0..64 {
        let temp_path = sibling_temp_path(target)?;
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => return Ok((temp_path, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a sibling temporary file",
    ))
}

fn write_atomic(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let (temp_path, mut file) = create_sibling_temp(target)?;
    let write_result = file
        .write_all(bytes)
        .and_then(|()| file.flush())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, target) {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    Ok(())
}

/// Encode RGBA8 pixels according to the target extension and replace it atomically.
///
/// Only PNG, JPEG, BMP, WebP, and TIFF extensions are accepted (matched case-insensitively).
/// Bytes are fully encoded in memory, written to a unique sibling temp file, flushed and
/// synced, then renamed over `path`. Any failure removes the temp file and leaves an existing
/// target untouched.
///
/// # Errors
///
/// Returns [`ImageError::Unsupported`] for unsupported or missing extensions,
/// [`ImageError::Decode`]/[`ImageError::TooLarge`] for invalid RGBA8 input, and
/// [`ImageError::Io`] for filesystem failures.
pub fn save_rgba8_atomic(
    path: &Path,
    width: u32,
    height: u32,
    rgba8: &[u8],
) -> Result<(), ImageError> {
    let format = FormatKind::from_path(path).ok_or_else(|| {
        ImageError::Unsupported(format!(
            "unsupported image save extension: {}",
            path.display()
        ))
    })?;
    let bytes = encode_rgba8(width, height, rgba8, format)?;
    write_atomic(path, &bytes).map_err(ImageError::Io)
}
