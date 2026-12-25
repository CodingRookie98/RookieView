// SPDX-License-Identifier: GPL-3.0-only
//! Integration tests for `RawHostDecoder`, `RawMetadataExtractor`, `probe_libraw_status`,
//! BL-009 malformed RAW fixtures, IPC fault isolation, and real synthetic Bayer DNG decoding.

use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rv_app::platform::raw_host::{
    MAX_RAW_FILE_BYTES, RawHostDecoder, RawMetadataExtractor, probe_libraw_status,
};
use rv_app::platform::wic_heif::{HeifRuntimeAvailability, WicHeifDecoder};
use rv_codec_host::{
    CodecHostClient, CodecHostConfig, HostError, HostRequest, RequestKind, ResponseStatus,
};
use rv_core::{FormatKind, ImageDecoder, ImageError, ImageErrorKind, MetadataExtractor};
use rv_image::{DefaultDecoder, ExifMetadataExtractor};

struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "rv_raw_host_test_{label}_{}_{nanos}",
            std::process::id()
        ));
        if let Err(err) = fs::create_dir_all(&path) {
            panic!("failed to create temp dir {}: {err}", path.display());
        }
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn host_binary_name() -> &'static str {
    if cfg!(windows) {
        "rv-codec-host.exe"
    } else {
        "rv-codec-host"
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn ensure_host_binary_built() -> PathBuf {
    static HOST_BIN: OnceLock<PathBuf> = OnceLock::new();
    HOST_BIN
        .get_or_init(|| {
            let profile = if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            };
            let target_root = std::env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| workspace_root().join("target"));
            let candidate = target_root.join(profile).join(host_binary_name());
            if candidate.is_file() {
                return candidate;
            }
            let cargo_bin = std::env::var_os("CARGO")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("cargo"));
            let mut cmd = std::process::Command::new(cargo_bin);
            cmd.current_dir(workspace_root())
                .args(["build", "-p", "rv-codec-host", "--locked"]);
            if !cfg!(debug_assertions) {
                cmd.arg("--release");
            }
            let status = cmd.status();
            match status {
                Ok(st) if st.success() && candidate.is_file() => candidate,
                Ok(st) => panic!(
                    "cargo build -p rv-codec-host failed with status {st} (expected {})",
                    candidate.display()
                ),
                Err(err) => panic!("failed to invoke cargo build for rv-codec-host: {err}"),
            }
        })
        .clone()
}

fn built_libraw_path() -> PathBuf {
    let lib_name = if cfg!(windows) {
        "raw_r.dll"
    } else {
        "libraw_r.so"
    };
    workspace_root()
        .join("target")
        .join("native-libraw")
        .join(lib_name)
}

fn bad_fixture(name: &str) -> PathBuf {
    workspace_root()
        .join("crates")
        .join("rv-image")
        .join("tests")
        .join("fixtures")
        .join("bad")
        .join(name)
}

fn good_png_fixture() -> PathBuf {
    workspace_root()
        .join("crates")
        .join("rv-image")
        .join("tests")
        .join("fixtures")
        .join("good")
        .join("png")
        .join("rgba_3x2.png")
}

fn make_base_decoder() -> Arc<dyn ImageDecoder> {
    Arc::new(WicHeifDecoder::with_availability(
        Arc::new(DefaultDecoder),
        HeifRuntimeAvailability::ExtensionMissing,
    ))
}

/// Build a minimal valid uncompressed 16-bit RGGB Bayer DNG (TIFF/EP + DNG 1.4 tags).
fn build_synthetic_bayer_dng(width: u32, height: u32) -> Vec<u8> {
    struct TagEntry {
        tag: u16,
        ty: u16,
        count: u32,
        inline_or_data: TagValue,
    }
    enum TagValue {
        Inline([u8; 4]),
        Bytes(Vec<u8>),
    }

    fn u32_inline(v: u32) -> TagValue {
        TagValue::Inline(v.to_le_bytes())
    }
    fn u16_inline(v: u16) -> TagValue {
        let mut buf = [0u8; 4];
        buf[0..2].copy_from_slice(&v.to_le_bytes());
        TagValue::Inline(buf)
    }
    fn u16_pair_inline(a: u16, b: u16) -> TagValue {
        let mut buf = [0u8; 4];
        buf[0..2].copy_from_slice(&a.to_le_bytes());
        buf[2..4].copy_from_slice(&b.to_le_bytes());
        TagValue::Inline(buf)
    }
    fn srational_bytes(values: &[(i32, i32)]) -> Vec<u8> {
        let mut out = Vec::with_capacity(values.len() * 8);
        for &(num, den) in values {
            out.extend_from_slice(&num.to_le_bytes());
            out.extend_from_slice(&den.to_le_bytes());
        }
        out
    }
    fn rational_bytes(values: &[(u32, u32)]) -> Vec<u8> {
        let mut out = Vec::with_capacity(values.len() * 8);
        for &(num, den) in values {
            out.extend_from_slice(&num.to_le_bytes());
            out.extend_from_slice(&den.to_le_bytes());
        }
        out
    }

    let pixel_count = (width as usize) * (height as usize);
    let strip_byte_count = (pixel_count * 2) as u32;
    let mut pixel_bytes = Vec::with_capacity(strip_byte_count as usize);
    for y in 0..height {
        for x in 0..width {
            // RGGB Bayer gradient so demosaiced image has valid non-zero RGB values.
            let val: u16 = match (y % 2, x % 2) {
                (0, 0) => 45_000, // R
                (0, 1) => 32_000, // G
                (1, 0) => 32_000, // G
                _ => 20_000,      // B
            };
            pixel_bytes.extend_from_slice(&val.to_le_bytes());
        }
    }

    let make_ascii = b"RookieView\0".to_vec();
    let model_ascii = b"SyntheticDNG\0".to_vec();
    let unique_model_ascii = b"RookieView SyntheticDNG\0".to_vec();
    let color_matrix = srational_bytes(&[
        (10_000, 10_000),
        (0, 1),
        (0, 1),
        (0, 1),
        (10_000, 10_000),
        (0, 1),
        (0, 1),
        (0, 1),
        (10_000, 10_000),
    ]);
    let as_shot_neutral = rational_bytes(&[(1, 1), (1, 1), (1, 1)]);

    // Placeholder for StripOffsets (tag 273); patched once data offset is known.
    let mut entries = vec![
        TagEntry {
            tag: 254,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(0),
        },
        TagEntry {
            tag: 256,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(width),
        },
        TagEntry {
            tag: 257,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(height),
        },
        TagEntry {
            tag: 258,
            ty: 3,
            count: 1,
            inline_or_data: u16_inline(16),
        },
        TagEntry {
            tag: 259,
            ty: 3,
            count: 1,
            inline_or_data: u16_inline(1),
        },
        TagEntry {
            tag: 262,
            ty: 3,
            count: 1,
            inline_or_data: u16_inline(32_803),
        },
        TagEntry {
            tag: 271,
            ty: 2,
            count: make_ascii.len() as u32,
            inline_or_data: TagValue::Bytes(make_ascii),
        },
        TagEntry {
            tag: 272,
            ty: 2,
            count: model_ascii.len() as u32,
            inline_or_data: TagValue::Bytes(model_ascii),
        },
        TagEntry {
            tag: 273,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(0),
        },
        TagEntry {
            tag: 274,
            ty: 3,
            count: 1,
            inline_or_data: u16_inline(1),
        },
        TagEntry {
            tag: 277,
            ty: 3,
            count: 1,
            inline_or_data: u16_inline(1),
        },
        TagEntry {
            tag: 278,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(height),
        },
        TagEntry {
            tag: 279,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(strip_byte_count),
        },
        TagEntry {
            tag: 33_421,
            ty: 3,
            count: 2,
            inline_or_data: u16_pair_inline(2, 2),
        },
        TagEntry {
            tag: 33_422,
            ty: 1,
            count: 4,
            inline_or_data: TagValue::Inline([0, 1, 1, 2]),
        },
        TagEntry {
            tag: 50_706,
            ty: 1,
            count: 4,
            inline_or_data: TagValue::Inline([1, 4, 0, 0]),
        },
        TagEntry {
            tag: 50_707,
            ty: 1,
            count: 4,
            inline_or_data: TagValue::Inline([1, 1, 0, 0]),
        },
        TagEntry {
            tag: 50_708,
            ty: 2,
            count: unique_model_ascii.len() as u32,
            inline_or_data: TagValue::Bytes(unique_model_ascii),
        },
        TagEntry {
            tag: 50_714,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(0),
        },
        TagEntry {
            tag: 50_717,
            ty: 4,
            count: 1,
            inline_or_data: u32_inline(65_535),
        },
        TagEntry {
            tag: 50_721,
            ty: 10,
            count: 9,
            inline_or_data: TagValue::Bytes(color_matrix),
        },
        TagEntry {
            tag: 50_728,
            ty: 5,
            count: 3,
            inline_or_data: TagValue::Bytes(as_shot_neutral),
        },
    ];

    let ifd_offset = 8u32;
    let ifd_size = 2 + (entries.len() * 12) + 4;
    let mut extra_data = Vec::new();
    let mut resolved_values: Vec<[u8; 4]> = Vec::with_capacity(entries.len());

    let data_base = ifd_offset + (ifd_size as u32);
    for entry in &entries {
        match &entry.inline_or_data {
            TagValue::Inline(bytes) => resolved_values.push(*bytes),
            TagValue::Bytes(blob) => {
                if blob.len() <= 4 {
                    let mut inline = [0u8; 4];
                    inline[..blob.len()].copy_from_slice(blob);
                    resolved_values.push(inline);
                } else {
                    let offset = data_base + (extra_data.len() as u32);
                    extra_data.extend_from_slice(blob);
                    if !extra_data.len().is_multiple_of(2) {
                        extra_data.push(0);
                    }
                    resolved_values.push(offset.to_le_bytes());
                }
            }
        }
    }

    let strip_offset = data_base + (extra_data.len() as u32);
    if let Some(pos) = entries.iter().position(|e| e.tag == 273) {
        resolved_values[pos] = strip_offset.to_le_bytes();
    }

    let mut out = Vec::with_capacity((strip_offset as usize) + pixel_bytes.len());
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&ifd_offset.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());

    for (entry, val_bytes) in entries.iter_mut().zip(resolved_values.iter()) {
        out.extend_from_slice(&entry.tag.to_le_bytes());
        out.extend_from_slice(&entry.ty.to_le_bytes());
        out.extend_from_slice(&entry.count.to_le_bytes());
        out.extend_from_slice(val_bytes);
    }
    out.extend_from_slice(&0u32.to_le_bytes()); // Next IFD = 0
    out.extend_from_slice(&extra_data);
    out.extend_from_slice(&pixel_bytes);
    out
}

#[test]
fn non_raw_pass_through_never_spawns_codec_host() {
    let failing_client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(std::env::temp_dir().join("nonexistent-rv-codec-host-should-not-run")),
        ..CodecHostConfig::default()
    });
    let decoder = RawHostDecoder::with_client(make_base_decoder(), failing_client.clone());
    let png_path = good_png_fixture();
    let decoded = match decoder.decode_path(&png_path) {
        Ok(img) => img,
        Err(err) => panic!("non-RAW path decode must pass through cleanly: {err}"),
    };
    assert_eq!(decoded.format, FormatKind::Png);
    assert_eq!((decoded.width, decoded.height), (3, 2));

    let png_bytes = match fs::read(&png_path) {
        Ok(bytes) => bytes,
        Err(err) => panic!("failed to read png fixture: {err}"),
    };
    let decoded_bytes = match decoder.decode_bytes(&png_bytes, Some(FormatKind::Png)) {
        Ok(img) => img,
        Err(err) => panic!("non-RAW bytes decode must pass through cleanly: {err}"),
    };
    assert_eq!(decoded_bytes.format, FormatKind::Png);

    let sniffed = match decoder.decode_bytes(&png_bytes, None) {
        Ok(img) => img,
        Err(err) => panic!("sniffed PNG bytes decode must pass through cleanly: {err}"),
    };
    assert_eq!(sniffed.format, FormatKind::Png);

    let metadata_extractor =
        RawMetadataExtractor::with_client(Arc::new(ExifMetadataExtractor), failing_client);
    let meta = match metadata_extractor.extract(&png_path) {
        Ok(meta) => meta,
        Err(err) => panic!("non-RAW metadata extraction must pass through cleanly: {err}"),
    };
    assert_eq!(meta.format, Some(FormatKind::Png));
    assert_eq!((meta.width, meta.height), (Some(3), Some(2)));
}

#[test]
fn missing_host_or_library_maps_to_raw_plugin_missing() {
    let missing_host = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(std::env::temp_dir().join("missing-rv-codec-host-exe")),
        ..CodecHostConfig::default()
    });
    assert_eq!(probe_libraw_status(&missing_host), "unavailable");

    let decoder_missing_host = RawHostDecoder::with_client(make_base_decoder(), missing_host);
    let err = decoder_missing_host
        .decode_bytes(b"II*\x00\x08\x00\x00\x00", Some(FormatKind::Raw))
        .err();
    assert_eq!(
        err.as_ref().map(ImageError::kind),
        Some(ImageErrorKind::RawPluginMissing)
    );

    #[cfg(debug_assertions)]
    {
        let host_bin = ensure_host_binary_built();
        let missing_lib = CodecHostClient::new(CodecHostConfig {
            host_binary: Some(host_bin),
            library_path_override: Some(std::env::temp_dir().join("missing-raw_r-0.22.3.dll")),
            ..CodecHostConfig::default()
        });
        assert_eq!(probe_libraw_status(&missing_lib), "unavailable");

        let decoder_missing_lib = RawHostDecoder::with_client(make_base_decoder(), missing_lib);
        let err = decoder_missing_lib
            .decode_bytes(b"II*\x00\x08\x00\x00\x00", Some(FormatKind::Raw))
            .err();
        assert_eq!(
            err.as_ref().map(ImageError::kind),
            Some(ImageErrorKind::RawPluginMissing)
        );
    }
}

#[cfg(debug_assertions)]
#[test]
fn raw_host_timeout_crash_and_oversize_response_are_mapped_safely() {
    let host_bin = ensure_host_binary_built();

    let timeout_client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_bin.clone()),
        decode_full_timeout: Duration::from_millis(200),
        test_fault: Some("sleep".to_owned()),
        ..CodecHostConfig::default()
    });
    let timeout_decoder = RawHostDecoder::with_client(make_base_decoder(), timeout_client);
    let timeout_err = timeout_decoder
        .decode_bytes(b"II*\x00\x08\x00\x00\x00", Some(FormatKind::Raw))
        .err();
    assert_eq!(
        timeout_err.as_ref().map(ImageError::kind),
        Some(ImageErrorKind::RawHostTimeout)
    );

    let crash_client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_bin.clone()),
        test_fault: Some("crash".to_owned()),
        ..CodecHostConfig::default()
    });
    let crash_decoder = RawHostDecoder::with_client(make_base_decoder(), crash_client);
    let crash_err = crash_decoder
        .decode_bytes(b"II*\x00\x08\x00\x00\x00", Some(FormatKind::Raw))
        .err();
    assert_eq!(
        crash_err.as_ref().map(ImageError::kind),
        Some(ImageErrorKind::RawHostCrashed)
    );

    let oversize_client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_bin),
        test_fault: Some("oversize".to_owned()),
        ..CodecHostConfig::default()
    });
    let oversize_decoder = RawHostDecoder::with_client(make_base_decoder(), oversize_client);
    let oversize_err = oversize_decoder
        .decode_bytes(b"II*\x00\x08\x00\x00\x00", Some(FormatKind::Raw))
        .err();
    assert!(matches!(oversize_err, Some(ImageError::TooLarge(_))));
}

#[test]
fn oversized_raw_file_returns_too_large_without_spawning_host() {
    let dir = TempTestDir::new("oversize");
    let big_dng = dir.path().join("too_big.dng");
    let mut file = match File::create(&big_dng) {
        Ok(file) => file,
        Err(err) => panic!("failed to create {}: {err}", big_dng.display()),
    };
    if let Err(err) = file.seek(SeekFrom::Start(MAX_RAW_FILE_BYTES)) {
        panic!("seek failed: {err}");
    }
    if let Err(err) = file.write_all(&[0u8]) {
        panic!("write failed: {err}");
    }
    drop(file);

    let nonexistent_host = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(std::env::temp_dir().join("should-not-spawn-on-oversize")),
        ..CodecHostConfig::default()
    });
    let decoder = RawHostDecoder::with_client(make_base_decoder(), nonexistent_host);
    let err = decoder.decode_path(&big_dng).err();
    assert!(
        matches!(err, Some(ImageError::TooLarge(_))),
        "expected TooLarge for >128 MiB RAW file, got {err:?}"
    );
}

#[test]
fn malformed_raw_fixtures_return_safe_errors_and_preserve_metadata() {
    let empty_path = bad_fixture("empty.dng");
    let truncated_path = bad_fixture("truncated.cr2");
    let fake_path = bad_fixture("fake_text.dng");
    for p in [&empty_path, &truncated_path, &fake_path] {
        assert!(p.is_file(), "missing bad RAW fixture: {}", p.display());
    }

    let host_bin = ensure_host_binary_built();
    let lib_path = built_libraw_path();
    #[cfg(debug_assertions)]
    let client = if lib_path.is_file() {
        let Ok(abs_lib) = lib_path.canonicalize() else {
            panic!("failed to canonicalize {}", lib_path.display());
        };
        CodecHostClient::new(CodecHostConfig {
            host_binary: Some(host_bin),
            library_path_override: Some(abs_lib),
            ..CodecHostConfig::default()
        })
    } else {
        CodecHostClient::new(CodecHostConfig {
            host_binary: Some(host_bin),
            ..CodecHostConfig::default()
        })
    };
    #[cfg(not(debug_assertions))]
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_bin),
        ..CodecHostConfig::default()
    });

    let decoder = RawHostDecoder::with_client(make_base_decoder(), client.clone());
    let empty_err = decoder.decode_path(&empty_path).err();
    assert!(
        matches!(empty_err, Some(ImageError::Decode(_))),
        "empty.dng must return Decode, got {empty_err:?}"
    );

    if lib_path.is_file() {
        for bad in [&truncated_path, &fake_path] {
            let err = decoder.decode_path(bad).err();
            assert!(
                matches!(err, Some(ImageError::Decode(_) | ImageError::TooLarge(_))),
                "{} must return Decode or TooLarge, got {err:?}",
                bad.display()
            );
        }
    }

    let extractor = RawMetadataExtractor::with_client(Arc::new(ExifMetadataExtractor), client);
    for bad in [&empty_path, &truncated_path, &fake_path] {
        let meta = match extractor.extract(bad) {
            Ok(meta) => meta,
            Err(err) => panic!("metadata extract on {} must not fail: {err}", bad.display()),
        };
        assert_eq!(meta.format, Some(FormatKind::Raw));
    }
}

#[cfg(debug_assertions)]
#[test]
fn real_synthetic_bayer_dng_decodes_end_to_end_and_extracts_metadata() {
    let lib_path = built_libraw_path();
    if !lib_path.is_file() {
        eprintln!(
            "skipping real DNG decode test because {} is not built",
            lib_path.display()
        );
        return;
    }
    let Ok(abs_lib) = lib_path.canonicalize() else {
        panic!("failed to canonicalize {}", lib_path.display());
    };
    let host_bin = ensure_host_binary_built();
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_bin),
        library_path_override: Some(abs_lib),
        ..CodecHostConfig::default()
    });

    let status = probe_libraw_status(&client);
    eprintln!("real_synthetic_bayer_dng: libraw_status={status}");
    assert!(
        status.contains("LibRaw") && status.contains("0.22.3") && status.contains("isolated"),
        "unexpected LibRaw status: {status}"
    );

    let dir = TempTestDir::new("synthetic_dng");
    let dng_path = dir.path().join("synthetic_64x64.dng");
    let dng_bytes = build_synthetic_bayer_dng(64, 64);
    if let Err(err) = fs::write(&dng_path, &dng_bytes) {
        panic!("failed to write {}: {err}", dng_path.display());
    }

    let decoder = RawHostDecoder::with_client(make_base_decoder(), client.clone());
    let decoded = match decoder.decode_path(&dng_path) {
        Ok(img) => img,
        Err(err) => panic!("synthetic DNG decode_path failed: {err}"),
    };
    assert_eq!(decoded.format, FormatKind::Raw);
    assert_eq!((decoded.width, decoded.height), (64, 64));
    assert_eq!(decoded.byte_len(), 64 * 64 * 4);
    assert!(
        decoded
            .as_rgba8()
            .is_some_and(|pixels| pixels.iter().any(|&b| b > 0))
    );

    let decoded_from_bytes = match decoder.decode_bytes(&dng_bytes, Some(FormatKind::Raw)) {
        Ok(img) => img,
        Err(err) => panic!("synthetic DNG decode_bytes failed: {err}"),
    };
    assert_eq!(decoded_from_bytes.format, FormatKind::Raw);
    assert_eq!(
        (decoded_from_bytes.width, decoded_from_bytes.height),
        (64, 64)
    );

    let extractor =
        RawMetadataExtractor::with_client(Arc::new(ExifMetadataExtractor), client.clone());
    let meta = match extractor.extract(&dng_path) {
        Ok(meta) => meta,
        Err(err) => panic!("synthetic DNG metadata extract failed: {err}"),
    };
    assert_eq!(meta.format, Some(FormatKind::Raw));
    assert_eq!((meta.width, meta.height), (Some(64), Some(64)));
    assert_eq!(meta.camera_make.as_deref(), Some("RookieView"));
    assert_eq!(meta.camera_model.as_deref(), Some("SyntheticDNG"));

    // Verify DecodeThumb fallback (open_buffer_only -> decode_full), ProbeHeader (open_and_adjust),
    // and pre-unpack dimension limit enforcement (ErrTooLarge without unpacking).
    let thumb_resp = match client.execute(&HostRequest {
        kind: RequestKind::DecodeThumb,
        max_dim: 8_192,
        max_pixels: 16_000_000,
        max_alloc_bytes: 256 * 1024 * 1024,
        payload: dng_bytes.clone(),
    }) {
        Ok(resp) => resp,
        Err(err) => panic!("synthetic DNG DecodeThumb fallback failed: {err}"),
    };
    assert_eq!(thumb_resp.status, ResponseStatus::OkRgba);
    assert_eq!((thumb_resp.width, thumb_resp.height), (64, 64));

    let probe_resp = match client.execute(&HostRequest {
        kind: RequestKind::ProbeHeader,
        max_dim: 16_384,
        max_pixels: 50_000_000,
        max_alloc_bytes: 512 * 1024 * 1024,
        payload: dng_bytes.clone(),
    }) {
        Ok(resp) => resp,
        Err(err) => panic!("synthetic DNG ProbeHeader failed: {err}"),
    };
    assert_eq!(probe_resp.status, ResponseStatus::OkHeader);
    assert_eq!((probe_resp.width, probe_resp.height), (64, 64));

    let precheck_reject = client.execute(&HostRequest {
        kind: RequestKind::DecodeFull,
        max_dim: 32,
        max_pixels: 50_000_000,
        max_alloc_bytes: 512 * 1024 * 1024,
        payload: dng_bytes,
    });
    assert!(
        matches!(precheck_reject, Err(HostError::TooLarge(_))),
        "expected pre-unpack TooLarge for 64x64 with max_dim=32, got {precheck_reject:?}"
    );
    eprintln!(
        "real_synthetic_bayer_dng: decoded {}x{} RGBA8 ({} bytes) ok",
        decoded.width,
        decoded.height,
        decoded.byte_len()
    );
}
