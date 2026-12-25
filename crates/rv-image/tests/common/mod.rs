// SPDX-License-Identifier: GPL-3.0-only
//! Shared helpers for rv-image integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use rv_image::{DecodedImage, FormatKind, ImageError};

/// Six fully opaque primary/secondary colours in row-major order.
pub const RGB6: [[u8; 4]; 6] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [0, 0, 255, 255],
    [255, 255, 0, 255],
    [0, 255, 255, 255],
    [255, 0, 255, 255],
];

/// RGBA sample covering opaque, translucent, and fully transparent pixels.
pub const RGBA6: [[u8; 4]; 6] = [
    [255, 0, 0, 255],
    [0, 255, 0, 128],
    [0, 0, 255, 64],
    [255, 255, 0, 0],
    [0, 255, 255, 200],
    [255, 0, 255, 255],
];

pub fn fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(relative)
}

pub fn fixture_bytes(relative: &str) -> Vec<u8> {
    let path = fixture(relative);
    std::fs::read(&path).unwrap_or_else(|error| panic!("read fixture {}: {error}", path.display()))
}

pub fn rgba_at(image: &DecodedImage, x: u32, y: u32) -> [u8; 4] {
    assert!(
        x < image.width && y < image.height,
        "pixel ({x},{y}) out of bounds for {}x{}",
        image.width,
        image.height
    );
    let offset = ((y as usize) * (image.width as usize) + (x as usize)) * 4;
    let pixel = &rgba8_bytes(image)[offset..offset + 4];
    [pixel[0], pixel[1], pixel[2], pixel[3]]
}

fn rgba8_bytes(image: &DecodedImage) -> &[u8] {
    image
        .as_rgba8()
        .unwrap_or_else(|| panic!("expected RGBA8 decoded image, got RGBA16F"))
}

pub fn assert_pixels_exact(image: &DecodedImage, expected: &[[u8; 4]]) {
    let pixels = rgba8_bytes(image);
    assert_eq!(pixels.len(), expected.len() * 4, "RGBA buffer length");
    for (index, want) in expected.iter().enumerate() {
        let got = &pixels[index * 4..index * 4 + 4];
        assert_eq!(got, want.as_slice(), "pixel {index} mismatch");
    }
}

pub fn assert_pixel_close(actual: [u8; 4], expected: [u8; 4], tolerance: u8, context: &str) {
    assert_eq!(
        actual[3], expected[3],
        "{context}: alpha mismatch (actual {actual:?}, expected {expected:?})"
    );
    for channel in 0..3 {
        assert!(
            actual[channel].abs_diff(expected[channel]) <= tolerance,
            "{context}: channel {channel} mismatch (actual {actual:?}, expected {expected:?}, tolerance {tolerance})"
        );
    }
}

pub fn expect_decode_err(result: Result<DecodedImage, ImageError>, context: &str) {
    match result {
        Err(ImageError::Decode(_)) => {}
        other => panic!("{context}: expected Decode error, got {other:?}"),
    }
}

pub fn expect_too_large(result: Result<DecodedImage, ImageError>, context: &str) {
    match result {
        Err(ImageError::TooLarge(_)) => {}
        other => panic!("{context}: expected TooLarge error, got {other:?}"),
    }
}

pub fn expect_unsupported(result: Result<DecodedImage, ImageError>, context: &str) {
    match result {
        Err(ImageError::Unsupported(_)) => {}
        other => panic!("{context}: expected Unsupported error, got {other:?}"),
    }
}

pub fn expect_io(result: Result<DecodedImage, ImageError>, context: &str) {
    match result {
        Err(ImageError::Io(_)) => {}
        other => panic!("{context}: expected Io error, got {other:?}"),
    }
}

pub fn find_bytes(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap_or_else(|| panic!("pattern {needle:?} not found in {} bytes", haystack.len()))
}

pub fn assert_format(image: &DecodedImage, format: FormatKind, context: &str) {
    assert_eq!(image.format, format, "{context}: format");
}
