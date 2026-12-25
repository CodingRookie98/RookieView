// SPDX-License-Identifier: GPL-3.0-only
//! Bounded binary IPC framing (`RVCH` request v1 / `RVCR` response v1) between `rv-app` and `rv-codec-host`.

use std::fmt;
use std::io::{self, Read, Write};

/// Wire protocol version.
pub const PROTOCOL_VERSION: u16 = 1;
/// Request frame magic header (`RVCH`).
pub const REQUEST_MAGIC: [u8; 4] = *b"RVCH";
/// Response frame magic header (`RVCR`).
pub const RESPONSE_MAGIC: [u8; 4] = *b"RVCR";

/// Maximum request payload bytes (128 MiB).
pub const MAX_REQUEST_PAYLOAD_BYTES: usize = 128 * 1024 * 1024;
/// Maximum response detail string bytes (4 KiB).
pub const MAX_RESPONSE_DETAIL_BYTES: usize = 4096;
/// Maximum response pixel/thumb data bytes (512 MiB).
pub const MAX_RESPONSE_DATA_BYTES: usize = 512 * 1024 * 1024;

const REQUEST_HEADER_LEN: usize = 32;
const RESPONSE_HEADER_LEN: usize = 24;
const READ_CHUNK_BYTES: usize = 64 * 1024;

/// Operation requested by the parent process.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    DecodeFull = 1,
    DecodeThumb = 2,
    ProbeHeader = 3,
    ProbeLibrary = 4,
}

impl RequestKind {
    fn from_u8(value: u8) -> Result<Self, ProtocolError> {
        match value {
            1 => Ok(Self::DecodeFull),
            2 => Ok(Self::DecodeThumb),
            3 => Ok(Self::ProbeHeader),
            4 => Ok(Self::ProbeLibrary),
            _ => Err(ProtocolError::InvalidFrame(format!(
                "unknown request kind: {value}"
            ))),
        }
    }
}

/// Out-of-process request frame (`RVCH`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRequest {
    pub kind: RequestKind,
    pub max_dim: u32,
    pub max_pixels: u64,
    pub max_alloc_bytes: u64,
    pub payload: Vec<u8>,
}

/// Status code returned by `rv-codec-host`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseStatus {
    OkRgba = 0,
    OkJpegThumb = 1,
    OkHeader = 2,
    OkLibraryInfo = 3,
    ErrMissingLibrary = 10,
    ErrTooLarge = 11,
    ErrDecode = 12,
    ErrUnsupported = 13,
}

impl ResponseStatus {
    fn from_u8(value: u8) -> Result<Self, ProtocolError> {
        match value {
            0 => Ok(Self::OkRgba),
            1 => Ok(Self::OkJpegThumb),
            2 => Ok(Self::OkHeader),
            3 => Ok(Self::OkLibraryInfo),
            10 => Ok(Self::ErrMissingLibrary),
            11 => Ok(Self::ErrTooLarge),
            12 => Ok(Self::ErrDecode),
            13 => Ok(Self::ErrUnsupported),
            _ => Err(ProtocolError::InvalidFrame(format!(
                "unknown response status: {value}"
            ))),
        }
    }
}

/// Out-of-process response frame (`RVCR`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostResponse {
    pub status: ResponseStatus,
    pub width: u32,
    pub height: u32,
    pub detail: String,
    pub data: Vec<u8>,
}

/// Framing or transport failure when encoding/decoding IPC messages.
#[derive(Debug)]
pub enum ProtocolError {
    Io(io::Error),
    InvalidFrame(String),
    LimitExceeded(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "IPC I/O error: {err}"),
            Self::InvalidFrame(msg) => write!(f, "invalid IPC frame: {msg}"),
            Self::LimitExceeded(msg) => write!(f, "IPC limit exceeded: {msg}"),
        }
    }
}

impl std::error::Error for ProtocolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::InvalidFrame(_) | Self::LimitExceeded(_) => None,
        }
    }
}

impl From<io::Error> for ProtocolError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl HostRequest {
    /// Validate limits and serialize this request as an `RVCH` v1 frame.
    pub fn write_to<W: Write>(&self, writer: &mut W) -> Result<(), ProtocolError> {
        let payload_len = self.payload.len();
        if payload_len > MAX_REQUEST_PAYLOAD_BYTES {
            return Err(ProtocolError::LimitExceeded(format!(
                "request payload length {payload_len} exceeds max {MAX_REQUEST_PAYLOAD_BYTES}"
            )));
        }
        let payload_len_u32 = u32::try_from(payload_len).map_err(|_| {
            ProtocolError::LimitExceeded("request payload length overflows u32".to_owned())
        })?;

        let mut header = [0u8; REQUEST_HEADER_LEN];
        header[0..4].copy_from_slice(&REQUEST_MAGIC);
        header[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        header[6] = self.kind as u8;
        header[7] = 0;
        header[8..12].copy_from_slice(&self.max_dim.to_le_bytes());
        header[12..20].copy_from_slice(&self.max_pixels.to_le_bytes());
        header[20..28].copy_from_slice(&self.max_alloc_bytes.to_le_bytes());
        header[28..32].copy_from_slice(&payload_len_u32.to_le_bytes());

        writer.write_all(&header)?;
        if !self.payload.is_empty() {
            writer.write_all(&self.payload)?;
        }
        writer.flush()?;
        Ok(())
    }

    /// Read and validate an `RVCH` v1 frame from `reader`.
    pub fn read_from<R: Read>(reader: &mut R) -> Result<Self, ProtocolError> {
        let mut header = [0u8; REQUEST_HEADER_LEN];
        reader.read_exact(&mut header)?;

        if header[0..4] != REQUEST_MAGIC {
            return Err(ProtocolError::InvalidFrame(
                "request magic mismatch (expected RVCH)".to_owned(),
            ));
        }
        let version = u16::from_le_bytes([header[4], header[5]]);
        if version != PROTOCOL_VERSION {
            return Err(ProtocolError::InvalidFrame(format!(
                "unsupported request protocol version: {version}"
            )));
        }
        let kind = RequestKind::from_u8(header[6])?;
        if header[7] != 0 {
            return Err(ProtocolError::InvalidFrame(format!(
                "non-zero request reserved byte: {}",
                header[7]
            )));
        }
        let max_dim = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        let max_pixels = u64::from_le_bytes([
            header[12], header[13], header[14], header[15], header[16], header[17], header[18],
            header[19],
        ]);
        let max_alloc_bytes = u64::from_le_bytes([
            header[20], header[21], header[22], header[23], header[24], header[25], header[26],
            header[27],
        ]);
        let payload_len =
            u32::from_le_bytes([header[28], header[29], header[30], header[31]]) as usize;
        if payload_len > MAX_REQUEST_PAYLOAD_BYTES {
            return Err(ProtocolError::LimitExceeded(format!(
                "request payload length {payload_len} exceeds max {MAX_REQUEST_PAYLOAD_BYTES}"
            )));
        }

        let payload = read_bounded_bytes(reader, payload_len)?;
        Ok(Self {
            kind,
            max_dim,
            max_pixels,
            max_alloc_bytes,
            payload,
        })
    }
}

impl HostResponse {
    /// Validate invariants (including `OkRgba` exact byte length) before framing.
    pub fn validate(&self) -> Result<(), ProtocolError> {
        if self.detail.len() > MAX_RESPONSE_DETAIL_BYTES {
            return Err(ProtocolError::LimitExceeded(format!(
                "response detail length {} exceeds max {MAX_RESPONSE_DETAIL_BYTES}",
                self.detail.len()
            )));
        }
        if self.data.len() > MAX_RESPONSE_DATA_BYTES {
            return Err(ProtocolError::LimitExceeded(format!(
                "response data length {} exceeds max {MAX_RESPONSE_DATA_BYTES}",
                self.data.len()
            )));
        }
        validate_rgba_dimensions(self.status, self.width, self.height, self.data.len())
    }

    /// Validate invariants and serialize this response as an `RVCR` v1 frame.
    pub fn write_to<W: Write>(&self, writer: &mut W) -> Result<(), ProtocolError> {
        self.validate()?;
        let detail_len_u32 = u32::try_from(self.detail.len()).map_err(|_| {
            ProtocolError::LimitExceeded("response detail length overflows u32".to_owned())
        })?;
        let data_len_u32 = u32::try_from(self.data.len()).map_err(|_| {
            ProtocolError::LimitExceeded("response data length overflows u32".to_owned())
        })?;

        let mut header = [0u8; RESPONSE_HEADER_LEN];
        header[0..4].copy_from_slice(&RESPONSE_MAGIC);
        header[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        header[6] = self.status as u8;
        header[7] = 0;
        header[8..12].copy_from_slice(&self.width.to_le_bytes());
        header[12..16].copy_from_slice(&self.height.to_le_bytes());
        header[16..20].copy_from_slice(&detail_len_u32.to_le_bytes());
        header[20..24].copy_from_slice(&data_len_u32.to_le_bytes());

        writer.write_all(&header)?;
        if !self.detail.is_empty() {
            writer.write_all(self.detail.as_bytes())?;
        }
        if !self.data.is_empty() {
            writer.write_all(&self.data)?;
        }
        writer.flush()?;
        Ok(())
    }

    /// Read and validate an `RVCR` v1 frame from `reader`.
    pub fn read_from<R: Read>(reader: &mut R) -> Result<Self, ProtocolError> {
        let mut header = [0u8; RESPONSE_HEADER_LEN];
        reader.read_exact(&mut header)?;

        if header[0..4] != RESPONSE_MAGIC {
            return Err(ProtocolError::InvalidFrame(
                "response magic mismatch (expected RVCR)".to_owned(),
            ));
        }
        let version = u16::from_le_bytes([header[4], header[5]]);
        if version != PROTOCOL_VERSION {
            return Err(ProtocolError::InvalidFrame(format!(
                "unsupported response protocol version: {version}"
            )));
        }
        let status = ResponseStatus::from_u8(header[6])?;
        if header[7] != 0 {
            return Err(ProtocolError::InvalidFrame(format!(
                "non-zero response reserved byte: {}",
                header[7]
            )));
        }
        let width = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        let height = u32::from_le_bytes([header[12], header[13], header[14], header[15]]);
        let detail_len =
            u32::from_le_bytes([header[16], header[17], header[18], header[19]]) as usize;
        let data_len =
            u32::from_le_bytes([header[20], header[21], header[22], header[23]]) as usize;

        if detail_len > MAX_RESPONSE_DETAIL_BYTES {
            return Err(ProtocolError::LimitExceeded(format!(
                "response detail length {detail_len} exceeds max {MAX_RESPONSE_DETAIL_BYTES}"
            )));
        }
        if data_len > MAX_RESPONSE_DATA_BYTES {
            return Err(ProtocolError::LimitExceeded(format!(
                "response data length {data_len} exceeds max {MAX_RESPONSE_DATA_BYTES}"
            )));
        }
        validate_rgba_dimensions(status, width, height, data_len)?;

        let detail_bytes = read_bounded_bytes(reader, detail_len)?;
        let detail = String::from_utf8(detail_bytes).map_err(|err| {
            ProtocolError::InvalidFrame(format!("response detail is not valid UTF-8: {err}"))
        })?;
        let data = read_bounded_bytes(reader, data_len)?;

        Ok(Self {
            status,
            width,
            height,
            detail,
            data,
        })
    }
}

fn validate_rgba_dimensions(
    status: ResponseStatus,
    width: u32,
    height: u32,
    data_len: usize,
) -> Result<(), ProtocolError> {
    if status != ResponseStatus::OkRgba {
        return Ok(());
    }
    if width == 0 || height == 0 {
        return Err(ProtocolError::InvalidFrame(
            "OkRgba response has zero width or height".to_owned(),
        ));
    }
    let expected = (width as u64)
        .checked_mul(height as u64)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| {
            ProtocolError::LimitExceeded(format!(
                "OkRgba dimensions {width}x{height} overflow byte size"
            ))
        })?;
    if expected != data_len as u64 {
        return Err(ProtocolError::InvalidFrame(format!(
            "OkRgba byte length mismatch: {width}x{height}x4 expects {expected} bytes, got {data_len}"
        )));
    }
    Ok(())
}

/// Read exact `len` bytes incrementally so truncated huge-length frames fail without upfront OOM.
fn read_bounded_bytes<R: Read>(reader: &mut R, len: usize) -> Result<Vec<u8>, ProtocolError> {
    if len == 0 {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut remaining = len;
    let mut buf = [0u8; READ_CHUNK_BYTES];
    while remaining > 0 {
        let to_read = remaining.min(READ_CHUNK_BYTES);
        let chunk = &mut buf[..to_read];
        reader.read_exact(chunk)?;
        out.try_reserve(to_read).map_err(|err| {
            ProtocolError::LimitExceeded(format!(
                "failed to reserve {to_read} bytes for IPC payload: {err}"
            ))
        })?;
        out.extend_from_slice(chunk);
        remaining -= to_read;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn request_round_trip() {
        let req = HostRequest {
            kind: RequestKind::DecodeFull,
            max_dim: 16_384,
            max_pixels: 64_000_000,
            max_alloc_bytes: 256 * 1024 * 1024,
            payload: vec![1, 2, 3, 4, 5],
        };
        let mut buf = Vec::new();
        assert!(req.write_to(&mut buf).is_ok());

        let mut cursor = Cursor::new(buf);
        let decoded = HostRequest::read_from(&mut cursor);
        assert_eq!(decoded.ok(), Some(req));
    }

    #[test]
    fn response_round_trip_ok_rgba() {
        let resp = HostResponse {
            status: ResponseStatus::OkRgba,
            width: 2,
            height: 3,
            detail: "ok".to_owned(),
            data: vec![42u8; 2 * 3 * 4],
        };
        let mut buf = Vec::new();
        assert!(resp.write_to(&mut buf).is_ok());

        let mut cursor = Cursor::new(buf);
        let decoded = HostResponse::read_from(&mut cursor);
        assert_eq!(decoded.ok(), Some(resp));
    }

    #[test]
    fn rejects_bad_magic_and_truncated_frames() {
        let mut bad_magic = Cursor::new(b"BAD!\x01\x00\x01\x00".repeat(4));
        assert!(matches!(
            HostRequest::read_from(&mut bad_magic),
            Err(ProtocolError::InvalidFrame(_))
        ));

        let mut truncated = Cursor::new(b"RVCH\x01\x00\x01\x00".to_vec());
        assert!(matches!(
            HostRequest::read_from(&mut truncated),
            Err(ProtocolError::Io(_))
        ));

        let mut truncated_resp = Cursor::new(b"RVCR\x01\x00\x00".to_vec());
        assert!(matches!(
            HostResponse::read_from(&mut truncated_resp),
            Err(ProtocolError::Io(_))
        ));
    }

    #[test]
    fn rejects_oversized_declared_lengths_without_allocating() {
        let mut frame = Vec::new();
        frame.extend_from_slice(&REQUEST_MAGIC);
        frame.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        frame.push(RequestKind::DecodeFull as u8);
        frame.push(0);
        frame.extend_from_slice(&1024u32.to_le_bytes());
        frame.extend_from_slice(&1_000_000u64.to_le_bytes());
        frame.extend_from_slice(&1_000_000u64.to_le_bytes());
        let too_big = (MAX_REQUEST_PAYLOAD_BYTES as u32) + 1;
        frame.extend_from_slice(&too_big.to_le_bytes());

        let mut cursor = Cursor::new(frame);
        assert!(matches!(
            HostRequest::read_from(&mut cursor),
            Err(ProtocolError::LimitExceeded(_))
        ));

        let mut resp_frame = Vec::new();
        resp_frame.extend_from_slice(&RESPONSE_MAGIC);
        resp_frame.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        resp_frame.push(ResponseStatus::OkJpegThumb as u8);
        resp_frame.push(0);
        resp_frame.extend_from_slice(&10u32.to_le_bytes());
        resp_frame.extend_from_slice(&10u32.to_le_bytes());
        resp_frame.extend_from_slice(&((MAX_RESPONSE_DETAIL_BYTES as u32) + 1).to_le_bytes());
        resp_frame.extend_from_slice(&0u32.to_le_bytes());

        let mut resp_cursor = Cursor::new(resp_frame);
        assert!(matches!(
            HostResponse::read_from(&mut resp_cursor),
            Err(ProtocolError::LimitExceeded(_))
        ));
    }

    #[test]
    fn rejects_ok_rgba_size_mismatch_and_overflow() {
        let bad_resp = HostResponse {
            status: ResponseStatus::OkRgba,
            width: 10,
            height: 10,
            detail: String::new(),
            data: vec![0u8; 4],
        };
        let mut out = Vec::new();
        assert!(matches!(
            bad_resp.write_to(&mut out),
            Err(ProtocolError::InvalidFrame(_))
        ));

        // Craft raw frame claiming 1_073_741_824 x 4 x 4 overflow on read.
        let mut frame = Vec::new();
        frame.extend_from_slice(&RESPONSE_MAGIC);
        frame.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        frame.push(ResponseStatus::OkRgba as u8);
        frame.push(0);
        frame.extend_from_slice(&u32::MAX.to_le_bytes());
        frame.extend_from_slice(&u32::MAX.to_le_bytes());
        frame.extend_from_slice(&0u32.to_le_bytes());
        frame.extend_from_slice(&16u32.to_le_bytes());

        let mut cursor = Cursor::new(frame);
        assert!(matches!(
            HostResponse::read_from(&mut cursor),
            Err(ProtocolError::LimitExceeded(_))
        ));
    }
}
