// SPDX-License-Identifier: GPL-3.0-only
//! EXIF orientation coverage: JPEG values 1-8 (dimensions and pixel order), PNG/WebP EXIF,
//! and an invalid orientation value falling back to the identity transform.

mod common;

use common::*;
use rv_image::{FormatKind, decode_bytes, decode_path};

// Base grid (2 columns x 3 rows of 16x16 blocks):
//   A B
//   C D
//   E F
const A: [u8; 4] = [220, 30, 30, 255]; // red
const B: [u8; 4] = [30, 180, 60, 255]; // green
const C: [u8; 4] = [30, 60, 220, 255]; // blue
const D: [u8; 4] = [230, 200, 30, 255]; // yellow
const E: [u8; 4] = [200, 40, 200, 255]; // magenta
const F: [u8; 4] = [30, 200, 210, 255]; // cyan

/// Expected upright block layout for each EXIF orientation value, derived from the EXIF
/// definition (1 = identity ... 8 = rotate 270 CW), independent of the image crate.
fn expected_grid(orientation: u8) -> (u32, u32, Vec<Vec<[u8; 4]>>) {
    match orientation {
        1 => (2, 3, vec![vec![A, B], vec![C, D], vec![E, F]]),
        2 => (2, 3, vec![vec![B, A], vec![D, C], vec![F, E]]),
        3 => (2, 3, vec![vec![F, E], vec![D, C], vec![B, A]]),
        4 => (2, 3, vec![vec![E, F], vec![C, D], vec![A, B]]),
        5 => (3, 2, vec![vec![A, C, E], vec![B, D, F]]),
        6 => (3, 2, vec![vec![E, C, A], vec![F, D, B]]),
        7 => (3, 2, vec![vec![F, D, B], vec![E, C, A]]),
        8 => (3, 2, vec![vec![B, D, F], vec![A, C, E]]),
        other => panic!("no expected grid for orientation {other}"),
    }
}

fn assert_oriented_blocks(image: &rv_image::DecodedImage, orientation: u8, tolerance: u8) {
    let (cols, rows, expected) = expected_grid(orientation);
    assert_eq!(image.width, cols * 16, "orientation {orientation}: width");
    assert_eq!(image.height, rows * 16, "orientation {orientation}: height");
    assert_eq!(
        image.rgba8.len(),
        (image.width as usize) * (image.height as usize) * 4,
        "orientation {orientation}: RGBA buffer length"
    );
    // Sample several interior points of every 16x16 block, away from JPEG block edges.
    let offsets = [(4, 4), (12, 4), (4, 12), (12, 12), (8, 8)];
    for (row_index, row) in expected.iter().enumerate() {
        for (col_index, expected_color) in row.iter().enumerate() {
            for (dx, dy) in offsets {
                let x = col_index as u32 * 16 + dx;
                let y = row_index as u32 * 16 + dy;
                let context = format!(
                    "orientation {orientation}, block row {row_index} col {col_index}, offset ({dx},{dy})"
                );
                assert_pixel_close(rgba_at(image, x, y), *expected_color, tolerance, &context);
            }
        }
    }
}

#[test]
fn jpeg_exif_orientation_1_through_8_produces_upright_pixels() {
    for orientation in 1..=8u8 {
        let relative = format!("orientation/jpeg/orient_{orientation}.jpg");
        let image = decode_path(&fixture(&relative)).unwrap_or_else(|e| panic!("{relative}: {e}"));
        assert_format(&image, FormatKind::Jpeg, &relative);
        assert_oriented_blocks(&image, orientation, 12);
    }
}

#[test]
fn png_and_webp_exif_orientation_is_applied() {
    for (relative, format) in [
        ("orientation/png/orient_6.png", FormatKind::Png),
        ("orientation/webp/orient_6.webp", FormatKind::Webp),
    ] {
        let image = decode_path(&fixture(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"));
        assert_format(&image, format, relative);
        // Lossless fixtures: orientation 6 must rotate the 32x48 source to 48x32 exactly.
        assert_oriented_blocks(&image, 6, 0);
    }
}

#[test]
fn invalid_exif_orientation_value_falls_back_to_identity() {
    let mut bytes = fixture_bytes("orientation/jpeg/orient_1.jpg");
    // Big-endian EXIF IFD entry for tag 0x0112 (Orientation), type SHORT, count 1, value 1.
    let entry = [
        0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
    ];
    let position = find_bytes(&bytes, &entry);
    bytes[position + 8..position + 10].copy_from_slice(&[0x00, 0x09]);

    let image = decode_bytes(&bytes, Some(FormatKind::Jpeg)).unwrap();
    assert_format(&image, FormatKind::Jpeg, "invalid orientation value 9");
    assert_oriented_blocks(&image, 1, 12);
}
