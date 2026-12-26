// SPDX-License-Identifier: GPL-3.0-only
//! BL-065 regression tests: bitstream-exact truncated JPEG detection with zero pixel heuristics.

mod common;

use std::sync::{Mutex, OnceLock};

use common::{expect_decode_err, fixture_bytes};
use rv_core::ImageErrorKind;
use rv_image::jpeg_guard::{JpegIntegrity, inspect_jpeg_integrity};
use rv_image::{DecodeLimits, FormatKind, ImageError, decode_bytes, decode_bytes_with_limits};

struct CaptureLogger;

static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for CaptureLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata())
            && let Ok(mut logs) = LOGS.lock()
        {
            logs.push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

fn init_logger() {
    static LOGGER: OnceLock<()> = OnceLock::new();
    LOGGER.get_or_init(|| {
        let _ = log::set_boxed_logger(Box::new(CaptureLogger));
        log::set_max_level(log::LevelFilter::Warn);
        let _ = log::set_logger;
    });
}

fn logs_snapshot() -> Vec<String> {
    LOGS.lock().map(|logs| logs.clone()).unwrap_or_default()
}

fn clear_logs() {
    if let Ok(mut logs) = LOGS.lock() {
        logs.clear();
    }
}

fn noisy_jpeg(width: u32, height: u32, quality: u8) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    let mut state: u32 = 0x9e37_79b9;
    for _ in 0..width * height {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        pixels.push((state >> 16) as u8);
        pixels.push((state >> 8) as u8);
        pixels.push(state as u8);
    }
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .encode(&pixels, width, height, image::ExtendedColorType::Rgb8)
        .unwrap_or_else(|error| panic!("encode synthetic noisy JPEG: {error}"));
    out
}

fn gray_bottom_jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let px = if y >= height / 2 {
                [128u8, 128, 128]
            } else {
                [
                    (x * 37 % 256) as u8,
                    (y * 53 % 256) as u8,
                    ((x + y) * 29 % 256) as u8,
                ]
            };
            pixels.extend_from_slice(&px);
        }
    }
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    encoder
        .encode(&pixels, width, height, image::ExtendedColorType::Rgb8)
        .unwrap_or_else(|error| panic!("encode gray-bottom JPEG: {error}"));
    out
}

fn strip_trailing_eoi(mut bytes: Vec<u8>) -> Vec<u8> {
    assert!(bytes.len() >= 2, "JPEG must contain EOI");
    assert_eq!(
        &bytes[bytes.len() - 2..],
        &[0xff, 0xd9],
        "encoder ends with EOI"
    );
    bytes.truncate(bytes.len() - 2);
    bytes
}

#[test]
fn bl065_positive_and_negative_regression_cases() {
    init_logger();

    // Sanity: the pre-existing tiny fixtures still take the EOI fast path.
    for fixture_path in [
        "good/jpeg/rgb_blocks_32x24.jpg",
        "good/jpeg/gray_blocks_16x24.jpeg",
        "good/jpeg/progressive_rgb_24x16.jpg",
    ] {
        let bytes = fixture_bytes(fixture_path);
        assert_eq!(
            inspect_jpeg_integrity(&bytes, DecodeLimits::DEFAULT),
            JpegIntegrity::EoiPresent,
            "{fixture_path} must take the EOI fast path"
        );
    }

    // Case 1: a 1 KiB truncated JPEG with zero complete MCU rows -> CorruptedData.
    let full = noisy_jpeg(768, 512, 88);
    assert!(
        full.len() > 16 * 1024,
        "noisy JPEG should be large, got {}",
        full.len()
    );
    let truncated_1k = full[..1024].to_vec();
    assert_eq!(truncated_1k.len(), 1024);
    let integrity = inspect_jpeg_integrity(&truncated_1k, DecodeLimits::DEFAULT);
    assert_eq!(
        integrity,
        JpegIntegrity::NoDecodedRows,
        "1 KiB truncation must reach the bitstream check and report zero complete iMCU rows"
    );
    assert!(integrity.is_fatal());
    clear_logs();
    let error = match decode_bytes(&truncated_1k, Some(FormatKind::Jpeg)) {
        Err(ImageError::Decode(message)) => {
            assert!(
                message.contains("truncated JPEG"),
                "unexpected error message: {message}"
            );
            ImageError::Decode(message)
        }
        other => panic!("1 KiB truncated JPEG must fail with Decode, got {other:?}"),
    };
    assert_eq!(
        error.kind(),
        ImageErrorKind::DecodeCorrupt,
        "BL-065 1 KiB truncated JPEG must classify as the corrupt-data error kind"
    );

    // Case 2: valid JPEG with trailing camera bytes after EOI -> Ok, zero false positive.
    let mut with_trailer = full;
    with_trailer.extend_from_slice(b"MPF/trailer camera thumbnail bytes after EOI\xFF\xD8trailer");
    assert_eq!(
        inspect_jpeg_integrity(&with_trailer, DecodeLimits::DEFAULT),
        JpegIntegrity::EoiPresent
    );
    clear_logs();
    let decoded =
        decode_bytes(&with_trailer, Some(FormatKind::Jpeg)).expect("valid JPEG with trailer");
    assert_eq!((decoded.width, decoded.height), (768, 512));
    assert_eq!(decoded.format, FormatKind::Jpeg);
    assert!(
        logs_snapshot()
            .iter()
            .all(|line| !line.contains("truncated JPEG") && !line.contains("missing trailing EOI")),
        "trailing bytes after EOI must not emit truncation warnings: {:?}",
        logs_snapshot()
    );

    // Case 3: solid-gray bottom half, complete MCUs, only the trailing EOI removed -> Ok + WARN.
    let gray_full = gray_bottom_jpeg(96, 64);
    let gray_missing_eoi = strip_trailing_eoi(gray_full);
    let integrity = inspect_jpeg_integrity(&gray_missing_eoi, DecodeLimits::DEFAULT);
    assert!(
        matches!(integrity, JpegIntegrity::CompleteMissingEoi { mcu_rows } if mcu_rows > 0),
        "complete gray-bottom JPEG without EOI must be classified complete, got {integrity:?}"
    );
    clear_logs();
    let decoded = decode_bytes(&gray_missing_eoi, Some(FormatKind::Jpeg))
        .expect("complete-MCU JPEG missing only EOI must still render");
    assert_eq!((decoded.width, decoded.height), (96, 64));
    assert!(
        logs_snapshot()
            .iter()
            .any(|line| line.contains("JPEG missing trailing EOI marker")),
        "complete missing-EOI JPEG must log WARN, logs: {:?}",
        logs_snapshot()
    );

    // Case 4: mid-stream truncated partial JPEG with >=1 decoded iMCU row -> Ok partial + WARN.
    let partial_full = noisy_jpeg(384, 384, 90);
    assert!(
        partial_full.len() > 12 * 1024,
        "partial fixture should be large, got {}",
        partial_full.len()
    );
    let cut = partial_full.len() * 2 / 3;
    let partial = partial_full[..cut].to_vec();
    let integrity = inspect_jpeg_integrity(&partial, DecodeLimits::DEFAULT);
    let decoded_rows = integrity.decoded_mcu_rows();
    assert!(
        matches!(integrity, JpegIntegrity::Partial { .. }) && decoded_rows >= 1,
        "2/3 truncation must preserve at least one complete iMCU row, got {integrity:?}"
    );
    assert!(!integrity.is_fatal());
    clear_logs();
    let decoded = decode_bytes(&partial, Some(FormatKind::Jpeg))
        .expect("partial JPEG with complete rows should render available data");
    assert_eq!((decoded.width, decoded.height), (384, 384));
    assert!(
        logs_snapshot()
            .iter()
            .any(|line| line.contains("truncated JPEG: partial scan decoded")),
        "partial JPEG must log WARN, logs: {:?}",
        logs_snapshot()
    );

    // A tiny synthetic malformed SOI-only file remains a clean Decode error, never a panic.
    expect_decode_err(
        decode_bytes(&[0xff, 0xd8, 0xff, 0xd9], Some(FormatKind::Jpeg)),
        "SOI+EOI without scan",
    );
}

#[test]
fn jpeg_integrity_guard_applies_decode_limits_before_counting_rows() {
    let valid_fixture = fixture_bytes("good/jpeg/rgb_blocks_32x24.jpg");
    // Row-counting fallback (complete MCU rows, missing trailing EOI) is gated by limits.
    let missing_eoi = strip_trailing_eoi(gray_bottom_jpeg(96, 64));
    let default_integrity = inspect_jpeg_integrity(&missing_eoi, DecodeLimits::DEFAULT);
    assert!(matches!(
        default_integrity,
        JpegIntegrity::CompleteMissingEoi { mcu_rows } if mcu_rows > 0
    ));

    // Dimension limit: limits fail before row counting.
    let dim_limits = DecodeLimits {
        max_dimension: 16,
        ..DecodeLimits::DEFAULT
    };
    assert_eq!(
        inspect_jpeg_integrity(&missing_eoi, dim_limits),
        JpegIntegrity::NoDecodedRows
    );
    assert!(matches!(
        decode_bytes_with_limits(&valid_fixture, Some(FormatKind::Jpeg), dim_limits),
        Err(ImageError::TooLarge(_))
    ));

    // Memory estimate: width * height * 8 must fit max_decode_alloc.
    let mem_limits = DecodeLimits {
        max_decode_alloc: 1024,
        max_pixels: u64::MAX,
        max_file_bytes: u64::MAX,
        ..DecodeLimits::DEFAULT
    };
    assert_eq!(
        inspect_jpeg_integrity(&missing_eoi, mem_limits),
        JpegIntegrity::NoDecodedRows
    );
    let valid_mem_limits = DecodeLimits {
        max_decode_alloc: 1024,
        ..DecodeLimits::DEFAULT
    };
    assert!(matches!(
        decode_bytes_with_limits(&valid_fixture, Some(FormatKind::Jpeg), valid_mem_limits),
        Err(ImageError::TooLarge(_))
    ));
}
