// SPDX-License-Identifier: GPL-3.0-only
//! End-to-end process isolation, fault-containment, and LibRaw ABI tests for `rv-codec-host`.

#[cfg(debug_assertions)]
use std::path::{Path, PathBuf};
#[cfg(debug_assertions)]
use std::time::{Duration, Instant};

#[cfg(debug_assertions)]
use rv_codec_host::ResponseStatus;
use rv_codec_host::{CodecHostClient, CodecHostConfig, HostError, HostRequest, RequestKind};

#[cfg(debug_assertions)]
fn host_binary_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_rv-codec-host"))
}

#[cfg(debug_assertions)]
fn built_libraw_path() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lib_name = if cfg!(windows) {
        "raw_r.dll"
    } else {
        "libraw_r.so"
    };
    manifest_dir
        .join("..")
        .join("..")
        .join("target")
        .join("native-libraw")
        .join(lib_name)
}

fn probe_library_request() -> HostRequest {
    HostRequest {
        kind: RequestKind::ProbeLibrary,
        max_dim: 0,
        max_pixels: 0,
        max_alloc_bytes: 0,
        payload: Vec::new(),
    }
}

#[test]
fn missing_host_binary_returns_missing_host_binary() {
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(std::env::temp_dir().join("nonexistent-rv-codec-host-bin")),
        ..CodecHostConfig::default()
    });
    let res = client.execute(&probe_library_request());
    assert!(matches!(res, Err(HostError::MissingHostBinary(_))));
}

#[cfg(debug_assertions)]
#[test]
fn missing_library_returns_missing_library_without_crash() {
    let missing_lib = std::env::temp_dir().join("nonexistent-raw_r-0.22.3.dll");
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_binary_path()),
        library_path_override: Some(missing_lib),
        ..CodecHostConfig::default()
    });
    let res = client.execute(&probe_library_request());
    assert!(matches!(res, Err(HostError::MissingLibrary(_))));
}

#[cfg(debug_assertions)]
#[test]
fn fault_crash_is_contained_as_host_error_crashed() {
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_binary_path()),
        test_fault: Some("crash".to_owned()),
        ..CodecHostConfig::default()
    });
    let res = client.execute(&probe_library_request());
    assert!(matches!(res, Err(HostError::Crashed(_))));
}

#[cfg(debug_assertions)]
#[test]
fn fault_sleep_triggers_short_timeout_and_kills_child() {
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_binary_path()),
        probe_timeout: Duration::from_millis(200),
        test_fault: Some("sleep".to_owned()),
        ..CodecHostConfig::default()
    });
    let started = Instant::now();
    let res = client.execute(&probe_library_request());
    let elapsed = started.elapsed();

    assert_eq!(res, Err(HostError::Timeout));
    assert!(
        elapsed < Duration::from_secs(5),
        "timeout kill took unexpectedly long: {elapsed:?}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn fault_oversize_response_is_rejected_without_oom() {
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_binary_path()),
        test_fault: Some("oversize".to_owned()),
        ..CodecHostConfig::default()
    });
    let res = client.execute(&probe_library_request());
    assert!(matches!(res, Err(HostError::TooLarge(_))));
}

#[cfg(debug_assertions)]
#[test]
fn real_libraw_probe_and_corrupt_decode_do_not_crash() {
    let lib_path = built_libraw_path();
    if !lib_path.is_file() {
        // Optional when LibRaw build step has not populated target/native-libraw yet.
        return;
    }

    let Ok(abs_lib_path) = lib_path.canonicalize() else {
        panic!("failed to canonicalize {}", lib_path.display());
    };
    let client = CodecHostClient::new(CodecHostConfig {
        host_binary: Some(host_binary_path()),
        library_path_override: Some(abs_lib_path),
        ..CodecHostConfig::default()
    });

    let probe_resp = match client.execute(&probe_library_request()) {
        Ok(resp) => resp,
        Err(err) => panic!("ProbeLibrary failed unexpectedly: {err}"),
    };
    assert_eq!(probe_resp.status, ResponseStatus::OkLibraryInfo);
    assert!(
        probe_resp.detail.contains("0.22.3"),
        "expected LibRaw 0.22.3 version string, got {:?}",
        probe_resp.detail
    );

    let corrupt_full = HostRequest {
        kind: RequestKind::DecodeFull,
        max_dim: 16_384,
        max_pixels: 64_000_000,
        max_alloc_bytes: 256 * 1024 * 1024,
        payload: b"not-a-valid-camera-raw-stream-0001".to_vec(),
    };
    let decode_res = client.execute(&corrupt_full);
    assert!(
        matches!(decode_res, Err(HostError::Decode(_))),
        "expected HostError::Decode for corrupt RAW bytes, got {decode_res:?}"
    );

    let empty_thumb = HostRequest {
        kind: RequestKind::DecodeThumb,
        max_dim: 1024,
        max_pixels: 1_048_576,
        max_alloc_bytes: 4 * 1024 * 1024,
        payload: Vec::new(),
    };
    let thumb_res = client.execute(&empty_thumb);
    assert!(
        matches!(thumb_res, Err(HostError::Decode(_))),
        "expected HostError::Decode for empty RAW thumb bytes, got {thumb_res:?}"
    );
}
