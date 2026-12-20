// SPDX-License-Identifier: GPL-3.0-only
//! Tests for GIF/WebP animation streaming, header-only EXIF metadata extraction,
//! and bounded LRU PrefetchPool.

mod common;

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use common::fixture;
use image::codecs::gif::{GifEncoder, Repeat};
use image::codecs::webp::WebPEncoder;
use image::{Delay, DynamicImage, ExtendedColorType, Frame, ImageFormat, RgbaImage};
use rv_core::{AnimationOpener, FormatKind, ImageError, MetadataExtractor};
use rv_image::{DefaultAnimationOpener, ExifMetadataExtractor, PrefetchPool};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rv_image_anim_exif_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        fs::create_dir_all(&path).unwrap_or_else(|e| panic!("create temp dir: {e}"));
        Self { path }
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        fs::write(&path, bytes).unwrap_or_else(|e| panic!("write temp file: {e}"));
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn build_animated_gif(delay_ms: u32) -> Vec<u8> {
    let f0_img = RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
    let f1_img = RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 255]));
    let f0 = Frame::from_parts(f0_img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
    let f1 = Frame::from_parts(f1_img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));

    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Finite(3))
            .unwrap_or_else(|e| panic!("set repeat: {e}"));
        enc.encode_frames([f0, f1])
            .unwrap_or_else(|e| panic!("encode gif frames: {e}"));
    }
    out
}

fn encode_webp_vp8l_chunk(img: &RgbaImage) -> Vec<u8> {
    let mut single = Vec::new();
    WebPEncoder::new_lossless(&mut single)
        .encode(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .unwrap_or_else(|e| panic!("encode lossless webp: {e}"));
    // Single-frame lossless WebP layout: "RIFF" <size:4> "WEBP" "VP8L" <chunk_size:4> <payload...>
    assert_eq!(&single[0..4], b"RIFF");
    assert_eq!(&single[8..12], b"WEBP");
    assert_eq!(&single[12..16], b"VP8L");
    single[12..].to_vec()
}

fn push_anmf_chunk(out: &mut Vec<u8>, width: u32, height: u32, delay_ms: u32, vp8l_chunk: &[u8]) {
    let payload_len = 16 + vp8l_chunk.len();
    out.extend_from_slice(b"ANMF");
    out.extend_from_slice(&(payload_len as u32).to_le_bytes());

    let w_minus_1 = (width - 1).to_le_bytes();
    let h_minus_1 = (height - 1).to_le_bytes();
    let dur = delay_ms.to_le_bytes();
    // Frame X (3), Frame Y (3), Width-1 (3), Height-1 (3), Duration (3), Flags (1)
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&w_minus_1[..3]);
    out.extend_from_slice(&h_minus_1[..3]);
    out.extend_from_slice(&dur[..3]);
    out.push(0x02); // do not blend, dispose=none
    out.extend_from_slice(vp8l_chunk);
    if payload_len % 2 == 1 {
        out.push(0);
    }
}

fn build_animated_webp(delays_ms: [u32; 2]) -> Vec<u8> {
    let width = 2u32;
    let height = 2u32;
    let c0 = encode_webp_vp8l_chunk(&RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([10, 20, 240, 255]),
    ));
    let c1 = encode_webp_vp8l_chunk(&RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([240, 200, 10, 255]),
    ));

    let mut body = Vec::new();
    body.extend_from_slice(b"WEBP");

    // VP8X: flags (ANIM=0x02 | ALPHA=0x10) + 3 reserved + width-1 (3) + height-1 (3)
    body.extend_from_slice(b"VP8X");
    body.extend_from_slice(&10u32.to_le_bytes());
    body.extend_from_slice(&[0x12, 0x00, 0x00, 0x00]);
    body.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    body.extend_from_slice(&(height - 1).to_le_bytes()[..3]);

    // ANIM: 4-byte bg color + 2-byte loop count (0 = infinite)
    body.extend_from_slice(b"ANIM");
    body.extend_from_slice(&6u32.to_le_bytes());
    body.extend_from_slice(&[0, 0, 0, 0, 0, 0]);

    push_anmf_chunk(&mut body, width, height, delays_ms[0], &c0);
    push_anmf_chunk(&mut body, width, height, delays_ms[1], &c1);

    let mut riff = Vec::with_capacity(8 + body.len());
    riff.extend_from_slice(b"RIFF");
    riff.extend_from_slice(&(body.len() as u32).to_le_bytes());
    riff.extend_from_slice(&body);
    riff
}

fn build_exif_tiff_payload() -> Vec<u8> {
    // Little-endian TIFF with IFD0 (Make, Model, Software, ExifIFDPointer, GPSInfoIFDPointer),
    // ExifIFD (ExposureTime, FNumber, PhotographicSensitivity, DateTimeOriginal, FocalLength),
    // GPSIFD (GPSLatitudeRef, GPSLatitude, GPSLongitudeRef, GPSLongitude).
    let mut buf = Vec::new();
    // TIFF header: "II", 42, IFD0 offset = 8
    buf.extend_from_slice(b"II");
    buf.extend_from_slice(&42u16.to_le_bytes());
    buf.extend_from_slice(&8u32.to_le_bytes());

    let push_entry = |b: &mut Vec<u8>, tag: u16, typ: u16, count: u32, value_or_offset: [u8; 4]| {
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&typ.to_le_bytes());
        b.extend_from_slice(&count.to_le_bytes());
        b.extend_from_slice(&value_or_offset);
    };

    // Placeholders for IFD0 (5 entries: 2 + 5*12 + 4 = 66 bytes, ends at 8 + 66 = 74)
    let ifd0_count: u16 = 5;
    let exif_ifd_offset = 74u32;
    // ExifIFD has 5 entries: 2 + 5*12 + 4 = 66 bytes, ends at 74 + 66 = 140
    let gps_ifd_offset = 140u32;
    // GPSIFD has 4 entries: 2 + 4*12 + 4 = 54 bytes, ends at 140 + 54 = 194
    let mut data_cursor = 194u32;
    let mut data_area = Vec::new();

    let mut alloc_bytes = |bytes: &[u8]| -> u32 {
        let off = data_cursor;
        data_area.extend_from_slice(bytes);
        data_cursor += bytes.len() as u32;
        off
    };

    let make_off = alloc_bytes(b"TestCam\0");
    let model_off = alloc_bytes(b"RV-X1\0");
    let soft_off = alloc_bytes(b"RookieViewTest\0");
    let exp_off = alloc_bytes(
        &[1u32, 125u32]
            .into_iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>(),
    );
    let fnum_off = alloc_bytes(
        &[28u32, 10u32]
            .into_iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>(),
    );
    let dto_off = alloc_bytes(b"2026:12:17 15:00:00\0");
    let focal_off = alloc_bytes(
        &[50u32, 1u32]
            .into_iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>(),
    );
    // 37 deg 46 min 30 sec N -> 37 + 46/60 + 30/3600 = 37.775
    let lat_off = alloc_bytes(
        &[37u32, 1, 46, 1, 30, 1]
            .into_iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>(),
    );
    // 122 deg 25 min 12 sec W -> -(122 + 25/60 + 12/3600) = -122.42
    let lon_off = alloc_bytes(
        &[122u32, 1, 25, 1, 12, 1]
            .into_iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>(),
    );

    // Write IFD0
    buf.extend_from_slice(&ifd0_count.to_le_bytes());
    push_entry(&mut buf, 0x010F, 2, 8, make_off.to_le_bytes()); // Make
    push_entry(&mut buf, 0x0110, 2, 6, model_off.to_le_bytes()); // Model
    push_entry(&mut buf, 0x0131, 2, 15, soft_off.to_le_bytes()); // Software
    push_entry(&mut buf, 0x8769, 4, 1, exif_ifd_offset.to_le_bytes()); // ExifIFDPointer
    push_entry(&mut buf, 0x8825, 4, 1, gps_ifd_offset.to_le_bytes()); // GPSInfoIFDPointer
    buf.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0
    assert_eq!(buf.len(), exif_ifd_offset as usize);

    // Write ExifIFD (tags sorted ascending)
    buf.extend_from_slice(&5u16.to_le_bytes());
    push_entry(&mut buf, 0x829A, 5, 1, exp_off.to_le_bytes()); // ExposureTime
    push_entry(&mut buf, 0x829D, 5, 1, fnum_off.to_le_bytes()); // FNumber
    push_entry(
        &mut buf,
        0x8827,
        3,
        1,
        [400u16.to_le_bytes()[0], 400u16.to_le_bytes()[1], 0, 0],
    ); // ISO=400
    push_entry(&mut buf, 0x9003, 2, 20, dto_off.to_le_bytes()); // DateTimeOriginal
    push_entry(&mut buf, 0x920A, 5, 1, focal_off.to_le_bytes()); // FocalLength
    buf.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(buf.len(), gps_ifd_offset as usize);

    // Write GPSIFD (tags sorted ascending)
    buf.extend_from_slice(&4u16.to_le_bytes());
    push_entry(&mut buf, 0x0001, 2, 2, *b"N\0\0\0"); // GPSLatitudeRef
    push_entry(&mut buf, 0x0002, 5, 3, lat_off.to_le_bytes()); // GPSLatitude
    push_entry(&mut buf, 0x0003, 2, 2, *b"W\0\0\0"); // GPSLongitudeRef
    push_entry(&mut buf, 0x0004, 5, 3, lon_off.to_le_bytes()); // GPSLongitude
    buf.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(buf.len(), 194);

    buf.extend_from_slice(&data_area);
    buf
}

fn build_jpeg_with_exif(width: u32, height: u32) -> Vec<u8> {
    let img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        width,
        height,
        image::Rgb([12, 34, 56]),
    ));
    let mut jpeg = Cursor::new(Vec::new());
    img.write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap_or_else(|e| panic!("encode jpeg: {e}"));
    let raw_jpeg = jpeg.into_inner();
    assert_eq!(&raw_jpeg[0..2], &[0xFF, 0xD8]);

    let tiff = build_exif_tiff_payload();
    let app1_len = (2 + 6 + tiff.len()) as u16;

    let mut out = Vec::with_capacity(raw_jpeg.len() + app1_len as usize + 2);
    out.extend_from_slice(&[0xFF, 0xD8]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&app1_len.to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out.extend_from_slice(&raw_jpeg[2..]);
    out
}

#[test]
fn gif_zero_ms_delay_is_clamped_to_16_ms_and_resets_cleanly() {
    let dir = TempDir::new("gif_anim");
    let gif_path = dir.write("zero_delay.gif", &build_animated_gif(0));

    let opener = DefaultAnimationOpener;
    let mut stream = opener.open_animation(&gif_path).unwrap().unwrap();

    assert_eq!(stream.loop_count(), Some(3));

    let f0 = stream.next_frame().unwrap().unwrap();
    assert_eq!(f0.index, 0);
    assert_eq!((f0.width, f0.height), (2, 2));
    assert_eq!(f0.delay_ms, 16, "0ms delay must be clamped to 16ms");
    assert_eq!(&f0.rgba8[0..4], &[255, 0, 0, 255]);

    let f1 = stream.next_frame().unwrap().unwrap();
    assert_eq!(f1.index, 1);
    assert_eq!(f1.delay_ms, 16, "0ms delay must be clamped to 16ms");
    assert_eq!(&f1.rgba8[0..4], &[0, 255, 0, 255]);

    assert!(stream.next_frame().unwrap().is_none());

    stream.reset().unwrap();
    let f0_again = stream.next_frame().unwrap().unwrap();
    assert_eq!(f0_again.index, 0);
    assert_eq!(&f0_again.rgba8[0..4], &[255, 0, 0, 255]);
}

#[test]
fn webp_animation_streams_frames_clamps_delay_and_resets() {
    let dir = TempDir::new("webp_anim");
    let webp_path = dir.write("anim.webp", &build_animated_webp([0, 45]));

    let opener = DefaultAnimationOpener;
    let mut stream = opener.open_animation(&webp_path).unwrap().unwrap();

    assert_eq!(stream.loop_count(), None);

    let f0 = stream.next_frame().unwrap().unwrap();
    assert_eq!(f0.index, 0);
    assert_eq!((f0.width, f0.height), (2, 2));
    assert_eq!(f0.delay_ms, 16);
    assert_eq!(&f0.rgba8[0..4], &[10, 20, 240, 255]);

    let f1 = stream.next_frame().unwrap().unwrap();
    assert_eq!(f1.index, 1);
    assert_eq!(f1.delay_ms, 45);
    assert_eq!(&f1.rgba8[0..4], &[240, 200, 10, 255]);

    assert!(stream.next_frame().unwrap().is_none());

    stream.reset().unwrap();
    let f0_again = stream.next_frame().unwrap().unwrap();
    assert_eq!(f0_again.index, 0);
    assert_eq!(&f0_again.rgba8[0..4], &[10, 20, 240, 255]);
}

#[test]
fn static_images_return_none_from_animation_opener() {
    let opener = DefaultAnimationOpener;
    assert!(
        opener
            .open_animation(&fixture("good/gif/palette_3x2.gif"))
            .unwrap()
            .is_none()
    );
    assert!(
        opener
            .open_animation(&fixture("good/webp/lossless_rgb_3x2.webp"))
            .unwrap()
            .is_none()
    );
    assert!(
        opener
            .open_animation(&fixture("good/png/rgb_3x2.png"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn exif_extractor_reads_jpeg_exif_without_full_decode() {
    let dir = TempDir::new("exif_good");
    let jpeg_bytes = build_jpeg_with_exif(32, 24);
    let jpeg_path = dir.write("camera.jpg", &jpeg_bytes);

    let extractor = ExifMetadataExtractor;
    let meta = extractor.extract(&jpeg_path).unwrap();

    assert_eq!(meta.file_name, "camera.jpg");
    assert_eq!(meta.file_size_bytes, jpeg_bytes.len() as u64);
    assert!(meta.modified_unix_secs.is_some());
    assert_eq!(meta.format, Some(FormatKind::Jpeg));
    assert_eq!((meta.width, meta.height), (Some(32), Some(24)));
    assert_eq!(meta.camera_make.as_deref(), Some("TestCam"));
    assert_eq!(meta.camera_model.as_deref(), Some("RV-X1"));
    assert_eq!(meta.software.as_deref(), Some("RookieViewTest"));
    assert_eq!(meta.taken_at.as_deref(), Some("2026-12-17 15:00:00"));
    assert_eq!(meta.exposure_time.as_deref(), Some("1/125 s"));
    assert_eq!(meta.f_number.as_deref(), Some("f/2.8"));
    assert_eq!(meta.iso, Some(400));
    assert_eq!(meta.focal_length.as_deref(), Some("50 mm"));

    let (lat, lon) = meta.gps_lat_lon.unwrap();
    assert!((lat - 37.775).abs() < 1e-4, "lat={lat}");
    assert!((lon - (-122.42)).abs() < 1e-4, "lon={lon}");
}

#[test]
fn exif_extractor_returns_file_metadata_when_pixel_payload_is_truncated() {
    let dir = TempDir::new("exif_truncated");
    let full_jpeg = build_jpeg_with_exif(40, 30);
    // Locate SOS marker (FF DA) and truncate right after it so scan payload is corrupt/missing.
    let sos_pos = full_jpeg
        .windows(2)
        .position(|w| w == [0xFF, 0xDA])
        .unwrap();
    let truncated = &full_jpeg[..sos_pos + 2];
    let trunc_path = dir.write("truncated.jpg", truncated);

    let extractor = ExifMetadataExtractor;
    let meta = extractor.extract(&trunc_path).unwrap();

    assert_eq!(meta.file_name, "truncated.jpg");
    assert_eq!(meta.file_size_bytes, truncated.len() as u64);
    assert_eq!(meta.format, Some(FormatKind::Jpeg));
    assert_eq!(meta.camera_make.as_deref(), Some("TestCam"));
    assert_eq!(meta.iso, Some(400));

    // Also test a missing file returns Io error
    let missing_err = extractor
        .extract(&dir.path.join("does_not_exist.jpg"))
        .unwrap_err();
    assert!(matches!(missing_err, ImageError::Io(_)));
}

#[test]
fn prefetch_pool_enforces_memory_budget_and_cancels_stale_generations() {
    let dir = TempDir::new("prefetch");
    let make_png = |name: &str, w: u32, h: u32, rgb: [u8; 3]| -> PathBuf {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb(rgb)));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();
        dir.write(name, buf.get_ref())
    };

    // Each 50x50 image decodes to 50 * 50 * 4 = 10,000 bytes RGBA8.
    let p1 = make_png("a.png", 50, 50, [10, 0, 0]);
    let p2 = make_png("b.png", 50, 50, [0, 20, 0]);
    let p3 = make_png("c.png", 50, 50, [0, 0, 30]);
    let p4 = make_png("d.png", 50, 50, [40, 40, 0]);
    let huge = make_png("huge.png", 100, 100, [99, 99, 99]); // 40,000 bytes > budget

    let budget = 22_000; // fits at most 2 of the 10,000-byte images
    let pool = PrefetchPool::new(budget);

    pool.request_neighbors(1, vec![p1, p2, p3, p4]);
    let deadline = Instant::now() + Duration::from_secs(3);
    while pool.cached_count() < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    // Give workers a brief moment to finish remaining queued jobs.
    std::thread::sleep(Duration::from_millis(50));

    assert!(
        pool.cached_bytes() <= budget,
        "cached_bytes {} exceeded budget {budget}",
        pool.cached_bytes()
    );
    assert!(pool.cached_count() <= 2);

    // Request an image larger than the entire budget -> never cached.
    pool.request_neighbors(2, vec![huge.clone()]);
    std::thread::sleep(Duration::from_millis(80));
    assert!(pool.take_if_ready(&huge).is_none());
    assert!(pool.cached_bytes() <= budget);

    // Test cancel_older_than prevents stale generation results from landing.
    let stale = make_png("stale.png", 50, 50, [1, 2, 3]);
    let fresh = make_png("fresh.png", 50, 50, [4, 5, 6]);
    pool.request_neighbors(10, vec![stale.clone()]);
    pool.cancel_older_than(11);
    pool.request_neighbors(11, vec![fresh.clone()]);

    let deadline = Instant::now() + Duration::from_secs(3);
    while pool.take_if_ready(&fresh).is_none() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for fresh prefetch"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(pool.take_if_ready(&stale).is_none());
}

#[test]
fn prefetch_pool_evicts_hot_replaced_file_instead_of_serving_stale_pixels() {
    let dir = TempDir::new("prefetch_hot_replace");
    let make_png = |name: &str, w: u32, h: u32, rgb: [u8; 3]| -> PathBuf {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb(rgb)));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();
        dir.write(name, buf.get_ref())
    };

    let path = make_png("hot.png", 20, 20, [200, 0, 0]);
    let pool = PrefetchPool::new(4 * 4096 * 4096);
    pool.request_neighbors(1, vec![path.clone()]);
    let deadline = Instant::now() + Duration::from_secs(3);
    while pool.cached_count() == 0 {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for initial cache"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(pool.take_if_ready(&path).expect("initial image").width, 20);

    // Refill the cache, then replace the same path with a different-sized image.
    pool.request_neighbors(2, vec![path.clone()]);
    while pool.cached_count() == 0 {
        assert!(Instant::now() < deadline, "timed out waiting for refill");
        std::thread::sleep(Duration::from_millis(10));
    }
    make_png("hot.png", 40, 40, [0, 0, 200]);

    if let Some(cached) = pool.take_if_ready(&path) {
        assert_eq!(
            (cached.width, cached.height),
            (40, 40),
            "hot replacement must never return the stale image"
        );
    } else {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(fresh) = pool.take_if_ready(&path) {
                assert_eq!((fresh.width, fresh.height), (40, 40));
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for requeued replacement decode"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
