// SPDX-License-Identifier: GPL-3.0-only
//! Hardened runtime dynamic loading and RAII wrappers for `LibRaw 0.22.3` (`raw_r.dll` / `libraw_r.so`).

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::mem::{size_of, transmute_copy};
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::ptr::null_mut;

use crate::protocol::{
    HostRequest, HostResponse, MAX_RESPONSE_DATA_BYTES, RequestKind, ResponseStatus,
};

const LIBRAW_OPTIONS_NO_DATAERR_CALLBACK: c_uint = 1 << 1;
const LIBRAW_SUCCESS: c_int = 0;
const LIBRAW_NO_THUMBNAIL: c_int = -5;
const LIBRAW_UNSUPPORTED_THUMBNAIL: c_int = -6;
const LIBRAW_REQUEST_FOR_NONEXISTENT_THUMBNAIL: c_int = -9;
const LIBRAW_UNSUFFICIENT_MEMORY: c_int = -100007;
const LIBRAW_TOO_BIG: c_int = -100012;

const LIBRAW_IMAGE_JPEG: c_int = 1;
const LIBRAW_IMAGE_BITMAP: c_int = 2;

const LIBRAW_OUTPUT_COLOR_SRGB: c_int = 1;

/// C ABI header of `libraw_processed_image_t` (`data[1]` immediately follows `data_size`).
#[repr(C)]
pub struct LibRawProcessedImage {
    pub image_type: c_int,
    pub height: u16,
    pub width: u16,
    pub colors: u16,
    pub bits: u16,
    pub data_size: u32,
}

/// Decoded output produced by [`LibRawLibrary`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibRawOutput {
    Rgba {
        width: u32,
        height: u32,
        rgba8: Vec<u8>,
    },
    JpegThumb {
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    },
    Header {
        width: u32,
        height: u32,
    },
    LibraryInfo {
        version: String,
        version_number: i32,
    },
}

type FnVersion = unsafe extern "C" fn() -> *const c_char;
type FnVersionNumber = unsafe extern "C" fn() -> c_int;
type FnStrerror = unsafe extern "C" fn(errorcode: c_int) -> *const c_char;
type FnInit = unsafe extern "C" fn(flags: c_uint) -> *mut c_void;
type FnClose = unsafe extern "C" fn(lr: *mut c_void);
type FnOpenBuffer =
    unsafe extern "C" fn(lr: *mut c_void, buffer: *const c_void, size: usize) -> c_int;
type FnAdjustSizesInfoOnly = unsafe extern "C" fn(lr: *mut c_void) -> c_int;
type FnGetDim = unsafe extern "C" fn(lr: *mut c_void) -> c_int;
type FnSetInt = unsafe extern "C" fn(lr: *mut c_void, value: c_int);
type FnProcess = unsafe extern "C" fn(lr: *mut c_void) -> c_int;
type FnMakeMem =
    unsafe extern "C" fn(lr: *mut c_void, errc: *mut c_int) -> *mut LibRawProcessedImage;
type FnClearMem = unsafe extern "C" fn(img: *mut LibRawProcessedImage);

/// Errors emitted when loading `raw_r.dll` / `libraw_r.so` or binding its C ABI symbols.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryLoadError {
    pub message: String,
}

impl std::fmt::Display for LibraryLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for LibraryLoadError {}

/// Loaded `LibRaw` shared library with verified C API function pointers.
pub struct LibRawLibrary {
    _module: LoadedModule,
    libraw_version: FnVersion,
    libraw_version_number: FnVersionNumber,
    libraw_strerror: FnStrerror,
    libraw_init: FnInit,
    libraw_close: FnClose,
    libraw_open_buffer: FnOpenBuffer,
    libraw_adjust_sizes_info_only: FnAdjustSizesInfoOnly,
    libraw_get_iwidth: FnGetDim,
    libraw_get_iheight: FnGetDim,
    libraw_get_raw_width: FnGetDim,
    libraw_get_raw_height: FnGetDim,
    libraw_set_output_bps: FnSetInt,
    libraw_set_output_color: FnSetInt,
    libraw_unpack: FnProcess,
    libraw_dcraw_process: FnProcess,
    libraw_dcraw_make_mem_image: FnMakeMem,
    libraw_unpack_thumb: FnProcess,
    libraw_dcraw_make_mem_thumb: FnMakeMem,
    libraw_dcraw_clear_mem: FnClearMem,
}

impl LibRawLibrary {
    /// Load `raw_r.dll` (Windows) or `libraw_r.so` / `libraw_r.so.25` (Unix) from the executable directory.
    pub fn load_default() -> Result<Self, LibraryLoadError> {
        let exe = std::env::current_exe().map_err(|err| LibraryLoadError {
            message: format!("failed to locate current executable: {err}"),
        })?;
        let exe_dir = exe.parent().ok_or_else(|| LibraryLoadError {
            message: "current executable has no parent directory".to_owned(),
        })?;

        for candidate in default_library_candidates(exe_dir) {
            if candidate.is_file() {
                return Self::load_from_path(&candidate);
            }
        }

        let primary = default_library_candidates(exe_dir)
            .into_iter()
            .next()
            .unwrap_or_else(|| exe_dir.to_path_buf());
        Err(LibraryLoadError {
            message: format!(
                "bundled LibRaw dynamic library not found next to executable: {}",
                primary.display()
            ),
        })
    }

    /// Load `LibRaw` from an explicit absolute path without searching `CWD` or `PATH`.
    pub fn load_from_path(path: &Path) -> Result<Self, LibraryLoadError> {
        if !path.is_absolute() {
            return Err(LibraryLoadError {
                message: format!(
                    "refusing to load non-absolute LibRaw path: {}",
                    path.display()
                ),
            });
        }
        if !path.is_file() {
            return Err(LibraryLoadError {
                message: format!("LibRaw dynamic library does not exist: {}", path.display()),
            });
        }

        let module = LoadedModule::open_hardened(path)?;
        Ok(Self {
            libraw_version: module.load_symbol(b"libraw_version\0")?,
            libraw_version_number: module.load_symbol(b"libraw_versionNumber\0")?,
            libraw_strerror: module.load_symbol(b"libraw_strerror\0")?,
            libraw_init: module.load_symbol(b"libraw_init\0")?,
            libraw_close: module.load_symbol(b"libraw_close\0")?,
            libraw_open_buffer: module.load_symbol(b"libraw_open_buffer\0")?,
            libraw_adjust_sizes_info_only: module
                .load_symbol(b"libraw_adjust_sizes_info_only\0")?,
            libraw_get_iwidth: module.load_symbol(b"libraw_get_iwidth\0")?,
            libraw_get_iheight: module.load_symbol(b"libraw_get_iheight\0")?,
            libraw_get_raw_width: module.load_symbol(b"libraw_get_raw_width\0")?,
            libraw_get_raw_height: module.load_symbol(b"libraw_get_raw_height\0")?,
            libraw_set_output_bps: module.load_symbol(b"libraw_set_output_bps\0")?,
            libraw_set_output_color: module.load_symbol(b"libraw_set_output_color\0")?,
            libraw_unpack: module.load_symbol(b"libraw_unpack\0")?,
            libraw_dcraw_process: module.load_symbol(b"libraw_dcraw_process\0")?,
            libraw_dcraw_make_mem_image: module.load_symbol(b"libraw_dcraw_make_mem_image\0")?,
            libraw_unpack_thumb: module.load_symbol(b"libraw_unpack_thumb\0")?,
            libraw_dcraw_make_mem_thumb: module.load_symbol(b"libraw_dcraw_make_mem_thumb\0")?,
            libraw_dcraw_clear_mem: module.load_symbol(b"libraw_dcraw_clear_mem\0")?,
            _module: module,
        })
    }

    /// Return `libraw_version()` string.
    pub fn version_string(&self) -> String {
        // SAFETY: `libraw_version` returns a static null-terminated ASCII string owned by LibRaw.
        let ptr = unsafe { (self.libraw_version)() };
        if ptr.is_null() {
            return String::new();
        }
        // SAFETY: pointer is non-null and null-terminated per LibRaw C API.
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    /// Return `libraw_versionNumber()`.
    pub fn version_number(&self) -> i32 {
        // SAFETY: `libraw_versionNumber` takes no arguments and returns an integer constant.
        unsafe { (self.libraw_version_number)() }
    }

    /// Execute one [`HostRequest`] against this loaded `LibRaw` library.
    pub fn handle_request(&self, req: &HostRequest) -> HostResponse {
        match req.kind {
            RequestKind::ProbeLibrary => {
                let version = self.version_string();
                let ver_num = self.version_number();
                HostResponse {
                    status: ResponseStatus::OkLibraryInfo,
                    width: 0,
                    height: 0,
                    detail: version,
                    data: ver_num.to_le_bytes().to_vec(),
                }
            }
            RequestKind::ProbeHeader => self.probe_header(
                &req.payload,
                req.max_dim,
                req.max_pixels,
                req.max_alloc_bytes,
            ),
            RequestKind::DecodeFull => self.decode_full(
                &req.payload,
                req.max_dim,
                req.max_pixels,
                req.max_alloc_bytes,
            ),
            RequestKind::DecodeThumb => self.decode_thumb(
                &req.payload,
                req.max_dim,
                req.max_pixels,
                req.max_alloc_bytes,
            ),
        }
    }

    /// Probe image dimensions without unpacking pixel buffers.
    pub fn probe_header(
        &self,
        payload: &[u8],
        max_dim: u32,
        max_pixels: u64,
        max_alloc_bytes: u64,
    ) -> HostResponse {
        let session = match self.open_and_adjust(payload) {
            Ok(session) => session,
            Err(resp) => return resp,
        };
        let (width, height) =
            match self.checked_i_dimensions(&session, max_dim, max_pixels, max_alloc_bytes) {
                Ok(dims) => dims,
                Err(resp) => return resp,
            };
        HostResponse {
            status: ResponseStatus::OkHeader,
            width,
            height,
            detail: String::new(),
            data: Vec::new(),
        }
    }

    /// Decode full 8-bit sRGB image and convert to tightly packed RGBA8 (`alpha = 255`).
    pub fn decode_full(
        &self,
        payload: &[u8],
        max_dim: u32,
        max_pixels: u64,
        max_alloc_bytes: u64,
    ) -> HostResponse {
        // Do NOT call `libraw_adjust_sizes_info_only` before `libraw_unpack`: it sets
        // `LIBRAW_PROGRESS_FUJI_ROTATE`, causing `libraw_unpack` to fail with `LIBRAW_OUT_OF_ORDER_CALL`.
        let session = match self.open_buffer_only(payload) {
            Ok(session) => session,
            Err(resp) => return resp,
        };
        if let Err(resp) =
            self.checked_pre_unpack_dimensions(&session, max_dim, max_pixels, max_alloc_bytes)
        {
            return resp;
        }

        // SAFETY: `session.raw` is a valid initialized `libraw_data_t*`.
        unsafe {
            (self.libraw_set_output_bps)(session.raw, 8);
            (self.libraw_set_output_color)(session.raw, LIBRAW_OUTPUT_COLOR_SRGB);
        }

        // SAFETY: `session.raw` is opened and sized; we enforce dimension limits above before unpacking.
        let unpack_rc = unsafe { (self.libraw_unpack)(session.raw) };
        if unpack_rc != LIBRAW_SUCCESS {
            return self.map_libraw_error("libraw_unpack", unpack_rc);
        }

        // SAFETY: `libraw_unpack` succeeded.
        let proc_rc = unsafe { (self.libraw_dcraw_process)(session.raw) };
        if proc_rc != LIBRAW_SUCCESS {
            return self.map_libraw_error("libraw_dcraw_process", proc_rc);
        }

        let mut errc: c_int = 0;
        // SAFETY: `libraw_dcraw_process` succeeded and `errc` points to valid stack storage.
        let img_ptr = unsafe { (self.libraw_dcraw_make_mem_image)(session.raw, &mut errc) };
        if img_ptr.is_null() {
            return self.map_libraw_error("libraw_dcraw_make_mem_image", errc);
        }
        let guard = ProcessedImageGuard {
            lib: self,
            ptr: img_ptr,
        };

        self.processed_bitmap_to_rgba(&guard, max_dim, max_pixels, max_alloc_bytes)
    }

    /// Decode embedded thumbnail first (JPEG fast path or bitmap -> RGBA8), falling back to full decode.
    pub fn decode_thumb(
        &self,
        payload: &[u8],
        max_dim: u32,
        max_pixels: u64,
        max_alloc_bytes: u64,
    ) -> HostResponse {
        let session = match self.open_buffer_only(payload) {
            Ok(session) => session,
            Err(resp) => return resp,
        };

        // SAFETY: `session.raw` is opened and valid.
        let thumb_rc = unsafe { (self.libraw_unpack_thumb)(session.raw) };
        if thumb_rc == LIBRAW_NO_THUMBNAIL
            || thumb_rc == LIBRAW_UNSUPPORTED_THUMBNAIL
            || thumb_rc == LIBRAW_REQUEST_FOR_NONEXISTENT_THUMBNAIL
        {
            drop(session);
            return self.decode_full(payload, max_dim, max_pixels, max_alloc_bytes);
        }
        if thumb_rc != LIBRAW_SUCCESS {
            return self.map_libraw_error("libraw_unpack_thumb", thumb_rc);
        }

        let mut errc: c_int = 0;
        // SAFETY: `libraw_unpack_thumb` succeeded and `errc` is valid stack storage.
        let thumb_ptr = unsafe { (self.libraw_dcraw_make_mem_thumb)(session.raw, &mut errc) };
        if thumb_ptr.is_null() {
            if errc == LIBRAW_NO_THUMBNAIL
                || errc == LIBRAW_UNSUPPORTED_THUMBNAIL
                || errc == LIBRAW_REQUEST_FOR_NONEXISTENT_THUMBNAIL
            {
                drop(session);
                return self.decode_full(payload, max_dim, max_pixels, max_alloc_bytes);
            }
            return self.map_libraw_error("libraw_dcraw_make_mem_thumb", errc);
        }
        let guard = ProcessedImageGuard {
            lib: self,
            ptr: thumb_ptr,
        };

        // SAFETY: `guard.ptr` is non-null and initialized by LibRaw until `Drop`.
        let header = unsafe { &*guard.ptr };
        if header.image_type == LIBRAW_IMAGE_JPEG {
            let byte_len = header.data_size as usize;
            if byte_len == 0 {
                return error_response(
                    ResponseStatus::ErrDecode,
                    "embedded LibRaw JPEG thumbnail is empty",
                );
            }
            if byte_len > MAX_RESPONSE_DATA_BYTES
                || (max_alloc_bytes > 0 && (byte_len as u64) > max_alloc_bytes)
            {
                return error_response(
                    ResponseStatus::ErrTooLarge,
                    format!("embedded JPEG thumbnail size {byte_len} bytes exceeds limit"),
                );
            }
            // SAFETY: LibRaw guarantees `data` begins immediately after `LibRawProcessedImage` with `data_size` bytes.
            let bytes = unsafe { processed_image_bytes(guard.ptr, byte_len) };
            return HostResponse {
                status: ResponseStatus::OkJpegThumb,
                width: u32::from(header.width),
                height: u32::from(header.height),
                detail: String::new(),
                data: bytes.to_vec(),
            };
        }

        if header.image_type == LIBRAW_IMAGE_BITMAP {
            return self.processed_bitmap_to_rgba(&guard, max_dim, max_pixels, max_alloc_bytes);
        }

        drop(guard);
        drop(session);
        self.decode_full(payload, max_dim, max_pixels, max_alloc_bytes)
    }

    fn open_buffer_only(&self, payload: &[u8]) -> Result<LibRawSession<'_>, HostResponse> {
        if payload.is_empty() {
            return Err(error_response(
                ResponseStatus::ErrDecode,
                "RAW input payload is empty",
            ));
        }
        // SAFETY: `libraw_init` allocates a fresh `libraw_data_t*` or returns null on OOM.
        let raw = unsafe { (self.libraw_init)(LIBRAW_OPTIONS_NO_DATAERR_CALLBACK) };
        if raw.is_null() {
            return Err(error_response(
                ResponseStatus::ErrTooLarge,
                "libraw_init failed (out of memory)",
            ));
        }
        let session = LibRawSession { lib: self, raw };

        // SAFETY: `session.raw` is valid and `payload` slice is valid for `payload.len()` bytes.
        let open_rc = unsafe {
            (self.libraw_open_buffer)(session.raw, payload.as_ptr().cast(), payload.len())
        };
        if open_rc != LIBRAW_SUCCESS {
            return Err(self.map_libraw_error("libraw_open_buffer", open_rc));
        }

        Ok(session)
    }

    fn open_and_adjust(&self, payload: &[u8]) -> Result<LibRawSession<'_>, HostResponse> {
        let session = self.open_buffer_only(payload)?;

        // SAFETY: `open_buffer` succeeded; info-only size adjustment is used only by `probe_header`.
        let adjust_rc = unsafe { (self.libraw_adjust_sizes_info_only)(session.raw) };
        if adjust_rc != LIBRAW_SUCCESS {
            return Err(self.map_libraw_error("libraw_adjust_sizes_info_only", adjust_rc));
        }

        Ok(session)
    }

    fn checked_i_dimensions(
        &self,
        session: &LibRawSession<'_>,
        max_dim: u32,
        max_pixels: u64,
        max_alloc_bytes: u64,
    ) -> Result<(u32, u32), HostResponse> {
        // SAFETY: `session.raw` has passed `open_buffer` and `adjust_sizes_info_only`.
        let i_w = unsafe { (self.libraw_get_iwidth)(session.raw) };
        // SAFETY: same as above.
        let i_h = unsafe { (self.libraw_get_iheight)(session.raw) };
        if i_w <= 0 || i_h <= 0 {
            return Err(error_response(
                ResponseStatus::ErrDecode,
                format!("LibRaw reported invalid dimensions {i_w}x{i_h}"),
            ));
        }
        let width = i_w as u32;
        let height = i_h as u32;
        check_dimension_limits(width, height, max_dim, max_pixels, max_alloc_bytes)?;
        Ok((width, height))
    }

    fn checked_pre_unpack_dimensions(
        &self,
        session: &LibRawSession<'_>,
        max_dim: u32,
        max_pixels: u64,
        max_alloc_bytes: u64,
    ) -> Result<(u32, u32), HostResponse> {
        // SAFETY: `session.raw` has passed `open_buffer`.
        let i_w = unsafe { (self.libraw_get_iwidth)(session.raw) };
        // SAFETY: same as above.
        let i_h = unsafe { (self.libraw_get_iheight)(session.raw) };
        // SAFETY: same as above.
        let raw_w = unsafe { (self.libraw_get_raw_width)(session.raw) };
        // SAFETY: same as above.
        let raw_h = unsafe { (self.libraw_get_raw_height)(session.raw) };
        let (check_w, check_h) = combine_pre_unpack_dimensions(i_w, i_h, raw_w, raw_h)?;
        check_dimension_limits(check_w, check_h, max_dim, max_pixels, max_alloc_bytes)?;
        Ok((check_w, check_h))
    }

    fn processed_bitmap_to_rgba(
        &self,
        guard: &ProcessedImageGuard<'_>,
        max_dim: u32,
        max_pixels: u64,
        max_alloc_bytes: u64,
    ) -> HostResponse {
        // SAFETY: `guard.ptr` is non-null until `guard` drops.
        let header = unsafe { &*guard.ptr };
        if header.image_type != LIBRAW_IMAGE_BITMAP {
            return error_response(
                ResponseStatus::ErrUnsupported,
                format!(
                    "unsupported LibRaw processed image type: {}",
                    header.image_type
                ),
            );
        }
        if header.bits != 8 {
            return error_response(
                ResponseStatus::ErrUnsupported,
                format!("unsupported LibRaw output bit depth: {}", header.bits),
            );
        }
        let width = u32::from(header.width);
        let height = u32::from(header.height);
        if width == 0 || height == 0 {
            return error_response(
                ResponseStatus::ErrDecode,
                format!("LibRaw output bitmap has zero dimensions {width}x{height}"),
            );
        }
        if let Err(resp) =
            check_dimension_limits(width, height, max_dim, max_pixels, max_alloc_bytes)
        {
            return resp;
        }

        let colors = usize::from(header.colors);
        if colors != 1 && colors != 3 && colors != 4 {
            return error_response(
                ResponseStatus::ErrUnsupported,
                format!("unsupported LibRaw channel count: {colors}"),
            );
        }

        let Some(pixel_count) = (width as usize).checked_mul(height as usize) else {
            return error_response(ResponseStatus::ErrTooLarge, "pixel count overflow");
        };
        let Some(expected_src_bytes) = pixel_count.checked_mul(colors) else {
            return error_response(ResponseStatus::ErrTooLarge, "source buffer size overflow");
        };
        let Some(rgba_len) = pixel_count.checked_mul(4) else {
            return error_response(ResponseStatus::ErrTooLarge, "RGBA buffer size overflow");
        };

        if (header.data_size as usize) < expected_src_bytes {
            return error_response(
                ResponseStatus::ErrDecode,
                format!(
                    "LibRaw bitmap truncated: expected {expected_src_bytes} bytes, got {}",
                    header.data_size
                ),
            );
        }

        // SAFETY: `header.data_size >= expected_src_bytes` is verified above.
        let src = unsafe { processed_image_bytes(guard.ptr, expected_src_bytes) };
        let mut rgba8 = Vec::new();
        if rgba8.try_reserve_exact(rgba_len).is_err() {
            return error_response(
                ResponseStatus::ErrTooLarge,
                format!("failed to allocate {rgba_len} bytes for RGBA8 output"),
            );
        }

        match colors {
            1 => {
                for &g in src {
                    rgba8.extend_from_slice(&[g, g, g, 255]);
                }
            }
            3 => {
                for px in src.as_chunks::<3>().0 {
                    rgba8.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            4 => {
                for px in src.as_chunks::<4>().0 {
                    rgba8.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            _ => {
                return error_response(
                    ResponseStatus::ErrUnsupported,
                    format!("unsupported LibRaw channel count: {colors}"),
                );
            }
        }

        HostResponse {
            status: ResponseStatus::OkRgba,
            width,
            height,
            detail: String::new(),
            data: rgba8,
        }
    }

    fn map_libraw_error(&self, stage: &str, code: c_int) -> HostResponse {
        // SAFETY: `libraw_strerror` returns a static null-terminated string or null.
        let msg_ptr = unsafe { (self.libraw_strerror)(code) };
        let err_desc = if msg_ptr.is_null() {
            format!("error code {code}")
        } else {
            // SAFETY: non-null static C string from LibRaw.
            unsafe { CStr::from_ptr(msg_ptr) }
                .to_string_lossy()
                .into_owned()
        };

        let status = if code == LIBRAW_TOO_BIG || code == LIBRAW_UNSUFFICIENT_MEMORY {
            ResponseStatus::ErrTooLarge
        } else {
            ResponseStatus::ErrDecode
        };
        error_response(status, format!("{stage} failed ({code}): {err_desc}"))
    }
}

struct LibRawSession<'lib> {
    lib: &'lib LibRawLibrary,
    raw: *mut c_void,
}

impl Drop for LibRawSession<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: `self.raw` was created by `libraw_init` and is closed exactly once on drop.
            unsafe { (self.lib.libraw_close)(self.raw) };
        }
    }
}

struct ProcessedImageGuard<'lib> {
    lib: &'lib LibRawLibrary,
    ptr: *mut LibRawProcessedImage,
}

impl Drop for ProcessedImageGuard<'_> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: `self.ptr` was allocated by `libraw_dcraw_make_mem_{image,thumb}` and freed once.
            unsafe { (self.lib.libraw_dcraw_clear_mem)(self.ptr) };
        }
    }
}

/// # Safety
/// `ptr` must be a valid non-null `LibRawProcessedImage*` with at least `byte_len` bytes following the header.
unsafe fn processed_image_bytes<'a>(ptr: *const LibRawProcessedImage, byte_len: usize) -> &'a [u8] {
    // SAFETY: `data[0]` begins immediately after the 16-byte `LibRawProcessedImage` header.
    let data_ptr = unsafe { (ptr.cast::<u8>()).add(size_of::<LibRawProcessedImage>()) };
    // SAFETY: caller verified `header.data_size >= byte_len`.
    unsafe { std::slice::from_raw_parts(data_ptr, byte_len) }
}

fn combine_pre_unpack_dimensions(
    i_w: c_int,
    i_h: c_int,
    raw_w: c_int,
    raw_h: c_int,
) -> Result<(u32, u32), HostResponse> {
    if i_w <= 0 || i_h <= 0 {
        return Err(error_response(
            ResponseStatus::ErrDecode,
            format!("LibRaw reported invalid dimensions {i_w}x{i_h}"),
        ));
    }
    let width = (i_w as u32).max(u32::try_from(raw_w).unwrap_or(0));
    let height = (i_h as u32).max(u32::try_from(raw_h).unwrap_or(0));
    Ok((width, height))
}

fn check_dimension_limits(
    width: u32,
    height: u32,
    max_dim: u32,
    max_pixels: u64,
    max_alloc_bytes: u64,
) -> Result<(), HostResponse> {
    if max_dim > 0 && (width > max_dim || height > max_dim) {
        return Err(error_response(
            ResponseStatus::ErrTooLarge,
            format!("image dimensions {width}x{height} exceed max dimension {max_dim}"),
        ));
    }
    let Some(pixels) = (width as u64).checked_mul(height as u64) else {
        return Err(error_response(
            ResponseStatus::ErrTooLarge,
            format!("image dimensions {width}x{height} overflow pixel count"),
        ));
    };
    if max_pixels > 0 && pixels > max_pixels {
        return Err(error_response(
            ResponseStatus::ErrTooLarge,
            format!("image pixel count {pixels} exceeds max pixels {max_pixels}"),
        ));
    }
    let Some(rgba_bytes) = pixels.checked_mul(4) else {
        return Err(error_response(
            ResponseStatus::ErrTooLarge,
            format!("image dimensions {width}x{height} overflow RGBA byte count"),
        ));
    };
    if rgba_bytes > MAX_RESPONSE_DATA_BYTES as u64
        || (max_alloc_bytes > 0 && rgba_bytes > max_alloc_bytes)
    {
        return Err(error_response(
            ResponseStatus::ErrTooLarge,
            format!("decoded RGBA size {rgba_bytes} bytes exceeds allocation limit"),
        ));
    }
    Ok(())
}

fn error_response(status: ResponseStatus, detail: impl Into<String>) -> HostResponse {
    HostResponse {
        status,
        width: 0,
        height: 0,
        detail: detail.into(),
        data: Vec::new(),
    }
}

fn default_library_candidates(exe_dir: &Path) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        vec![exe_dir.join("raw_r.dll")]
    }
    #[cfg(unix)]
    {
        vec![exe_dir.join("libraw_r.so"), exe_dir.join("libraw_r.so.25")]
    }
}

#[cfg(windows)]
struct LoadedModule {
    handle: windows_sys::Win32::Foundation::HMODULE,
}

#[cfg(windows)]
impl LoadedModule {
    fn open_hardened(path: &Path) -> Result<Self, LibraryLoadError> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::LibraryLoader::{
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        };

        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);

        // SAFETY: `wide` is null-terminated UTF-16; flags restrict search to DLL directory and System32.
        let handle = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if handle.is_null() {
            // SAFETY: `GetLastError` reads thread-local last-error code.
            let code = unsafe { GetLastError() };
            return Err(LibraryLoadError {
                message: format!(
                    "LoadLibraryExW failed for {} (Win32 error {code})",
                    path.display()
                ),
            });
        }
        Ok(Self { handle })
    }

    fn load_symbol<T: Copy>(&self, name_nul: &'static [u8]) -> Result<T, LibraryLoadError> {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;

        debug_assert_eq!(size_of::<T>(), size_of::<*const c_void>());
        // SAFETY: `self.handle` is valid and `name_nul` is null-terminated ASCII.
        let proc = unsafe { GetProcAddress(self.handle, name_nul.as_ptr()) };
        let Some(proc_fn) = proc else {
            // SAFETY: `GetLastError` reads thread-local last-error code.
            let code = unsafe { GetLastError() };
            let sym = String::from_utf8_lossy(&name_nul[..name_nul.len().saturating_sub(1)]);
            return Err(LibraryLoadError {
                message: format!("missing LibRaw symbol `{sym}` (Win32 error {code})"),
            });
        };
        let raw_ptr = proc_fn as *const c_void;
        // SAFETY: caller ensures `T` is the exact `extern "C" fn` signature for `name_nul`.
        Ok(unsafe { transmute_copy(&raw_ptr) })
    }
}

#[cfg(windows)]
impl Drop for LoadedModule {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::FreeLibrary;
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was opened by `LoadLibraryExW` and is freed once.
            unsafe {
                FreeLibrary(self.handle);
            }
        }
    }
}

#[cfg(unix)]
struct LoadedModule {
    handle: *mut c_void,
}

#[cfg(unix)]
impl LoadedModule {
    fn open_hardened(path: &Path) -> Result<Self, LibraryLoadError> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| LibraryLoadError {
            message: format!("path contains interior NUL byte: {}", path.display()),
        })?;
        // SAFETY: `c_path` is a valid null-terminated path string; `RTLD_NOW | RTLD_LOCAL` isolates symbols.
        let handle = unsafe { libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            // SAFETY: `dlerror` returns a thread-local C string describing the last dlopen failure.
            let err_ptr = unsafe { libc::dlerror() };
            let detail = if err_ptr.is_null() {
                "unknown dlopen error".to_owned()
            } else {
                // SAFETY: non-null C string from `dlerror`.
                unsafe { CStr::from_ptr(err_ptr) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(LibraryLoadError {
                message: format!("dlopen failed for {}: {detail}", path.display()),
            });
        }
        Ok(Self { handle })
    }

    fn load_symbol<T: Copy>(&self, name_nul: &'static [u8]) -> Result<T, LibraryLoadError> {
        debug_assert_eq!(size_of::<T>(), size_of::<*const c_void>());
        // SAFETY: `self.handle` is valid and `name_nul` is null-terminated ASCII.
        let ptr = unsafe { libc::dlsym(self.handle, name_nul.as_ptr().cast()) };
        if ptr.is_null() {
            let sym = String::from_utf8_lossy(&name_nul[..name_nul.len().saturating_sub(1)]);
            return Err(LibraryLoadError {
                message: format!("missing LibRaw symbol `{sym}`"),
            });
        }
        let raw_ptr = ptr as *const c_void;
        // SAFETY: caller ensures `T` is the exact `extern "C" fn` signature for `name_nul`.
        Ok(unsafe { transmute_copy(&raw_ptr) })
    }
}

#[cfg(unix)]
impl Drop for LoadedModule {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was opened by `dlopen` and is closed once.
            unsafe {
                libc::dlclose(self.handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of};

    #[test]
    fn processed_image_c_layout_matches_libraw_types_h() {
        assert_eq!(size_of::<LibRawProcessedImage>(), 16);
        assert_eq!(align_of::<LibRawProcessedImage>(), 4);
        assert_eq!(offset_of!(LibRawProcessedImage, image_type), 0);
        assert_eq!(offset_of!(LibRawProcessedImage, height), 4);
        assert_eq!(offset_of!(LibRawProcessedImage, width), 6);
        assert_eq!(offset_of!(LibRawProcessedImage, colors), 8);
        assert_eq!(offset_of!(LibRawProcessedImage, bits), 10);
        assert_eq!(offset_of!(LibRawProcessedImage, data_size), 12);
    }

    #[test]
    fn rejects_relative_and_missing_library_paths() {
        let rel = LibRawLibrary::load_from_path(Path::new("raw_r.dll"));
        assert!(rel.is_err());

        let missing_path = std::env::temp_dir().join("nonexistent-rv-libraw-0.22.3.dll");
        let missing = LibRawLibrary::load_from_path(&missing_path);
        assert!(missing.is_err());
    }

    #[test]
    fn dimension_limits_reject_overflow_and_oversize() {
        assert!(check_dimension_limits(8000, 8000, 4096, 0, 0).is_err());
        assert!(check_dimension_limits(4000, 4000, 0, 10_000_000, 0).is_err());
        assert!(check_dimension_limits(4000, 4000, 0, 0, 16 * 1024 * 1024).is_err());
        assert!(check_dimension_limits(u32::MAX, u32::MAX, 0, 0, 0).is_err());
        assert!(check_dimension_limits(100, 100, 1024, 1_000_000, 1_000_000).is_ok());
    }

    #[test]
    fn pre_unpack_dimensions_take_max_of_i_and_raw_sizes_for_limit_checks() {
        assert!(combine_pre_unpack_dimensions(0, 100, 100, 100).is_err());
        assert!(combine_pre_unpack_dimensions(100, -1, 100, 100).is_err());
        assert_eq!(
            combine_pre_unpack_dimensions(4000, 3000, 4128, 3096),
            Ok((4128, 3096))
        );
        assert_eq!(
            combine_pre_unpack_dimensions(6000, 4000, 0, 0),
            Ok((6000, 4000))
        );
        let (w, h) = match combine_pre_unpack_dimensions(4000, 3000, 17_000, 3096) {
            Ok(dims) => dims,
            Err(err) => panic!("unexpected error: {err:?}"),
        };
        assert_eq!(
            check_dimension_limits(w, h, 16_384, 50_000_000, 512 * 1024 * 1024)
                .map_err(|r| r.status),
            Err(ResponseStatus::ErrTooLarge)
        );
    }
}
