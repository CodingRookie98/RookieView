// SPDX-License-Identifier: GPL-3.0-only
//! Fixture-backed contract tests for `ExifDateTakenProvider` (DateTimeOriginal priority,
//! DateTimeDigitized fallback, and missing/corrupt/invalid `None` results).

mod common;

use common::fixture;
use rv_core::DateTakenProvider;
use rv_image::{ExifDateTakenProvider, decode_path};

const TAKEN_2024_03_05_12_34_56_UTC: i64 = 1_709_642_096;
const TAKEN_2021_06_07_08_09_10_UTC: i64 = 1_623_053_350;
const TAKEN_2019_01_02_03_04_05_UTC: i64 = 1_546_398_245;
const TAKEN_2018_05_06_07_08_09_UTC: i64 = 1_525_590_489;

#[test]
fn reads_datetime_original_from_jpeg_and_tiff_fixtures() {
    let provider = ExifDateTakenProvider;
    assert!(format!("{provider:?}").contains("ExifDateTakenProvider"));

    let jpeg = fixture("exif/jpeg_original.jpg");
    let tiff = fixture("exif/tiff_original.tif");
    let decoded_jpeg = decode_path(&jpeg).expect("jpeg fixture must decode");
    let decoded_tiff = decode_path(&tiff).expect("tiff fixture must decode");
    assert_eq!((decoded_jpeg.width, decoded_jpeg.height), (32, 24));
    assert_eq!((decoded_tiff.width, decoded_tiff.height), (1, 1));

    assert_eq!(
        provider.taken_key(&jpeg),
        Some(TAKEN_2024_03_05_12_34_56_UTC)
    );
    assert_eq!(
        provider.taken_key(&tiff),
        Some(TAKEN_2024_03_05_12_34_56_UTC)
    );

    let dynamic: Box<dyn DateTakenProvider> = Box::new(ExifDateTakenProvider);
    assert_eq!(
        dynamic.taken_key(&jpeg),
        Some(TAKEN_2024_03_05_12_34_56_UTC)
    );
}

#[test]
fn prefers_datetime_original_and_falls_back_to_datetime_digitized() {
    let provider = ExifDateTakenProvider;

    assert_eq!(
        provider.taken_key(&fixture("exif/jpeg_both.jpg")),
        Some(TAKEN_2021_06_07_08_09_10_UTC)
    );
    assert_eq!(
        provider.taken_key(&fixture("exif/jpeg_digitized_only.jpg")),
        Some(TAKEN_2019_01_02_03_04_05_UTC)
    );
    assert_eq!(
        provider.taken_key(&fixture("exif/jpeg_invalid_original_valid_digitized.jpg")),
        Some(TAKEN_2018_05_06_07_08_09_UTC)
    );
}

#[test]
fn missing_exif_corrupt_files_and_invalid_dates_return_none() {
    let provider = ExifDateTakenProvider;

    assert_eq!(provider.taken_key(&fixture("good/png/rgb_3x2.png")), None);
    assert_eq!(
        provider.taken_key(&fixture("good/jpeg/rgb_blocks_32x24.jpg")),
        None
    );
    assert_eq!(provider.taken_key(&fixture("exif/corrupt_app1.jpg")), None);
    assert_eq!(
        provider.taken_key(&fixture("exif/jpeg_invalid_date.jpg")),
        None
    );
    assert_eq!(provider.taken_key(&fixture("bad/fake_text.jpg")), None);
    assert_eq!(provider.taken_key(&fixture("bad/empty.png")), None);
    assert_eq!(
        provider.taken_key(&fixture("exif/does_not_exist.jpg")),
        None
    );
}
