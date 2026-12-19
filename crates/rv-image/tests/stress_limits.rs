// SPDX-License-Identifier: GPL-3.0-only
//! Heavy memory and exhaustive byte-prefix truncation stress tests separated from fast unit/L2 runs.

mod common;

use common::*;
use rv_image::{FormatKind, ImageError, MAX_FILE_BYTES, decode_bytes, decode_path};

#[test]
fn file_size_limit_is_enforced_for_bytes_and_files() {
    let oversized_len = usize::try_from(MAX_FILE_BYTES + 1).expect("fits usize on 64-bit");
    let oversized = vec![0u8; oversized_len];
    expect_too_large(
        decode_bytes(&oversized, None),
        "oversized byte slice (sniffed)",
    );
    expect_too_large(
        decode_bytes(&oversized, Some(FormatKind::Png)),
        "oversized byte slice (declared)",
    );

    // A sparse file larger than the limit must be rejected from metadata without reading it.
    let path = std::env::temp_dir().join(format!("rv_image_size_limit_{}.png", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let file = std::fs::File::create(&path).expect("create temp sparse file");
        file.set_len(MAX_FILE_BYTES + 1)
            .expect("extend sparse file");
    }
    let result = decode_path(&path);
    let _ = std::fs::remove_file(&path);
    expect_too_large(result, "oversized sparse file");
}

#[test]
fn every_truncation_prefix_is_contained_without_panicking() {
    let bases = [
        (FormatKind::Png, "good/png/rgb_3x2.png"),
        (FormatKind::Jpeg, "good/jpeg/rgb_blocks_32x24.jpg"),
        (FormatKind::Bmp, "good/bmp/rgb_3x2.bmp"),
        (FormatKind::Webp, "good/webp/lossless_rgb_3x2.webp"),
        (FormatKind::Gif, "good/gif/palette_3x2.gif"),
    ];
    for (format, relative) in bases {
        let bytes = fixture_bytes(relative);
        for cut in 0..=bytes.len() {
            let outcome = std::panic::catch_unwind(|| decode_bytes(&bytes[..cut], Some(format)));
            let result =
                outcome.unwrap_or_else(|_| panic!("panic escaped for {format:?} at cut {cut}"));
            match result {
                Ok(image) => {
                    assert_eq!(image.format, format, "cut {cut}");
                    assert!(image.width > 0 && image.height > 0, "cut {cut}");
                    let expected_len = u64::from(image.width) * u64::from(image.height) * 4;
                    assert_eq!(image.rgba8.len() as u64, expected_len, "cut {cut}");
                }
                Err(ImageError::Decode(_)) | Err(ImageError::TooLarge(_)) => {}
                Err(other) => panic!("{format:?} cut {cut}: unexpected error variant {other}"),
            }
        }
    }
}
