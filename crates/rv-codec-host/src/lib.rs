// SPDX-License-Identifier: GPL-3.0-only
//! Out-of-process isolated native codec host (`LibRaw 0.22.3` dynamic loader + sandboxed IPC).

pub mod libraw_abi;
pub mod protocol;
pub mod sandbox;

pub use libraw_abi::{LibRawLibrary, LibRawOutput};
pub use protocol::{
    HostRequest, HostResponse, MAX_REQUEST_PAYLOAD_BYTES, MAX_RESPONSE_DATA_BYTES,
    MAX_RESPONSE_DETAIL_BYTES, PROTOCOL_VERSION, ProtocolError, RequestKind, ResponseStatus,
};
pub use sandbox::{
    CodecHostClient, CodecHostConfig, DEFAULT_DECODE_FULL_TIMEOUT, DEFAULT_DECODE_THUMB_TIMEOUT,
    DEFAULT_PROBE_TIMEOUT, HostError, SANDBOX_MEMORY_LIMIT_BYTES,
};
