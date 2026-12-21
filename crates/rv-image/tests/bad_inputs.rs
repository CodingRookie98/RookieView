// SPDX-License-Identifier: GPL-3.0-only
//! Bad-input coverage: empty, truncated, corrupt, fake-extension, mismatched-format, and
//! over-limit inputs for every format, plus path-level error taxonomy and panic containment.

mod common;

use common::*;
use rv_image::{FormatKind, decode_bytes, decode_path};

struct BadCase {
    format: FormatKind,
    good: &'static str,
    oversize: &'static str,
    mismatch: &'static str,
    corrupt: fn(&mut [u8]),
}

fn corrupt_png(bytes: &mut [u8]) {
    let idat = find_bytes(bytes, b"IDAT");
    bytes[idat + 4] ^= 0xFF;
}

fn corrupt_jpeg(bytes: &mut [u8]) {
    // First baseline SOF0 marker: set sample precision to an invalid 7 bits.
    let sof = find_bytes(bytes, &[0xFF, 0xC0]);
    bytes[sof + 4] = 7;
}

fn corrupt_bmp(bytes: &mut [u8]) {
    // biBitCount in BITMAPINFOHEADER: 3 bits per channel is invalid.
    bytes[28] = 3;
}

fn corrupt_webp(bytes: &mut [u8]) {
    let vp8l = find_bytes(bytes, b"VP8L");
    bytes[vp8l + 12] ^= 0xFF;
}

fn corrupt_gif(bytes: &mut [u8]) {
    // Corrupt the logical-screen descriptor control byte so block parsing fails.
    bytes[10] ^= 0xFF;
}

fn bad_cases() -> [BadCase; 5] {
    [
        BadCase {
            format: FormatKind::Png,
            good: "good/png/rgb_3x2.png",
            oversize: "bad/oversize_png_20000x20000.png",
            mismatch: "good/jpeg/rgb_blocks_32x24.jpg",
            corrupt: corrupt_png,
        },
        BadCase {
            format: FormatKind::Jpeg,
            good: "good/jpeg/rgb_blocks_32x24.jpg",
            oversize: "bad/oversize_jpeg_20000x20000.jpg",
            mismatch: "good/png/rgb_3x2.png",
            corrupt: corrupt_jpeg,
        },
        BadCase {
            format: FormatKind::Bmp,
            good: "good/bmp/rgb_3x2.bmp",
            oversize: "bad/oversize_bmp_20000x20000.bmp",
            mismatch: "good/png/rgb_3x2.png",
            corrupt: corrupt_bmp,
        },
        BadCase {
            format: FormatKind::Webp,
            good: "good/webp/lossless_rgb_3x2.webp",
            oversize: "bad/oversize_webp_pixels_16384x16384.webp",
            mismatch: "good/png/rgb_3x2.png",
            corrupt: corrupt_webp,
        },
        BadCase {
            format: FormatKind::Gif,
            good: "good/gif/palette_3x2.gif",
            oversize: "bad/oversize_gif_20000x20000.gif",
            mismatch: "good/png/rgb_3x2.png",
            corrupt: corrupt_gif,
        },
    ]
}

#[test]
fn each_format_rejects_empty_truncated_corrupt_fake_mismatch_and_oversize() {
    for case in bad_cases() {
        let label = format!("{:?}", case.format);
        let good = fixture_bytes(case.good);

        // 1. Zero bytes, both with and without a declared format.
        expect_decode_err(
            decode_bytes(&[], Some(case.format)),
            &format!("{label}: empty declared"),
        );
        expect_decode_err(decode_bytes(&[], None), &format!("{label}: empty sniffed"));

        // 2. Truncated mid-file (half of a valid image).
        let cut = good.len() / 2;
        assert!(cut > 8, "{label}: fixture unexpectedly short");
        expect_decode_err(
            decode_bytes(&good[..cut], Some(case.format)),
            &format!("{label}: truncated at {cut}/{}", good.len()),
        );

        // 3. Structurally corrupt payload/header with a valid magic signature.
        let mut corrupt = good;
        (case.corrupt)(&mut corrupt);
        expect_decode_err(
            decode_bytes(&corrupt, Some(case.format)),
            &format!("{label}: corrupt"),
        );

        // 4. Fake extension content: plain text presented as this format.
        let fake = b"this is plain text, not an image\n";
        expect_decode_err(
            decode_bytes(fake, Some(case.format)),
            &format!("{label}: fake content"),
        );

        // 5. A valid image of a different format declared as this format.
        let mismatched = fixture_bytes(case.mismatch);
        expect_decode_err(
            decode_bytes(&mismatched, Some(case.format)),
            &format!("{label}: mismatched content"),
        );

        // 6. Header claiming dimensions above the limit: rejected before pixel allocation.
        let oversize = fixture_bytes(case.oversize);
        expect_too_large(
            decode_bytes(&oversize, Some(case.format)),
            &format!("{label}: oversize bytes"),
        );
        expect_too_large(
            decode_path(&fixture(case.oversize)),
            &format!("{label}: oversize path"),
        );
    }
}

#[test]
fn pixel_limit_applies_even_when_each_edge_is_within_the_edge_limit() {
    // 8192x8192 = 67,108,864 pixels > MAX_PIXELS (50,000,000) while 8192 <= MAX_DIMENSION.
    // 16384x16384 = 268,435,456 pixels > MAX_PIXELS while 16384 == MAX_DIMENSION.
    // Both fixtures are tiny header-only files, so they also prove rejection happens
    // before any pixel buffer is allocated.
    expect_too_large(
        decode_path(&fixture("bad/oversize_png_pixels_8192x8192.png")),
        "png 8192x8192 pixel limit",
    );
    expect_too_large(
        decode_path(&fixture("bad/oversize_webp_pixels_16384x16384.webp")),
        "webp 16384x16384 pixel limit",
    );
}

#[test]
fn decode_path_distinguishes_io_unsupported_decode_and_too_large() {
    expect_io(
        decode_path(&fixture("bad/does_not_exist.png")),
        "missing file",
    );
    expect_unsupported(
        decode_path(&fixture("bad/unsupported.txt")),
        "unsupported extension",
    );

    for extension in ["png", "jpg", "bmp", "webp", "gif"] {
        expect_decode_err(
            decode_path(&fixture(&format!("bad/fake_text.{extension}"))),
            &format!("fake extension .{extension}"),
        );
    }
    expect_decode_err(
        decode_path(&fixture("bad/mismatch_png_as_jpg.jpg")),
        "png content named .jpg",
    );
    expect_decode_err(
        decode_path(&fixture("bad/mismatch_jpeg_as_png.png")),
        "jpeg content named .png",
    );
    expect_decode_err(decode_path(&fixture("bad/empty.png")), "empty .png file");
    expect_too_large(
        decode_path(&fixture("bad/oversize_png_20000x20000.png")),
        "oversize file path",
    );

    expect_unsupported(decode_bytes(b"not an image", None), "sniff plain text");
    let sniffed_svg = decode_bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>", None)
        .expect("sniff and decode SVG");
    assert_format(&sniffed_svg, FormatKind::Svg, "sniffed SVG");
    assert_eq!((sniffed_svg.width, sniffed_svg.height), (100, 100));
    expect_unsupported(
        decode_bytes(&[0xDE, 0xAD, 0xBE, 0xEF, 0x10, 0x20, 0x30, 0x40], None),
        "sniff unsupported random bytes",
    );
}
