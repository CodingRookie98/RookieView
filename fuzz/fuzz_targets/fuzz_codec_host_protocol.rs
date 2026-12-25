// SPDX-License-Identifier: GPL-3.0-only
//! Fuzz target covering `rv-codec-host` binary IPC request/response frame parsing (`RVCH`/`RVCR`).

#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use rv_codec_host::{HostRequest, HostResponse};

fuzz_target!(|data: &[u8]| {
    let mut req_cursor = Cursor::new(data);
    if let Ok(req) = HostRequest::read_from(&mut req_cursor) {
        let mut roundtrip = Vec::new();
        let _ = req.write_to(&mut roundtrip);
    }

    let mut resp_cursor = Cursor::new(data);
    if let Ok(resp) = HostResponse::read_from(&mut resp_cursor) {
        let _ = resp.validate();
        let mut roundtrip = Vec::new();
        let _ = resp.write_to(&mut roundtrip);
    }
});
