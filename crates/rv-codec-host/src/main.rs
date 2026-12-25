// SPDX-License-Identifier: GPL-3.0-only
//! Out-of-process isolated `rv-codec-host` binary entrypoint.

use std::io::{self, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use rv_codec_host::libraw_abi::LibRawLibrary;
use rv_codec_host::protocol::{HostRequest, HostResponse, ProtocolError, ResponseStatus};

#[cfg(unix)]
use rv_codec_host::SANDBOX_MEMORY_LIMIT_BYTES;

fn main() -> ExitCode {
    #[cfg(unix)]
    apply_unix_rlimits();

    let options = match parse_args() {
        Ok(opts) => opts,
        Err(msg) => {
            let _ = writeln!(io::stderr(), "{msg}");
            return ExitCode::from(2);
        }
    };

    #[cfg(debug_assertions)]
    if let Some(fault) = options.test_fault.as_deref() {
        match fault {
            "crash" => std::process::abort(),
            "sleep" => {
                std::thread::sleep(std::time::Duration::from_secs(30));
                return ExitCode::SUCCESS;
            }
            "oversize" => {
                emit_oversize_test_frame();
                return ExitCode::SUCCESS;
            }
            other => {
                let _ = writeln!(io::stderr(), "unknown --test-fault mode: {other}");
                return ExitCode::from(2);
            }
        }
    }

    run_ipc_loop(&options)
}

struct CliOptions {
    #[cfg(debug_assertions)]
    library_path: Option<PathBuf>,
    #[cfg(debug_assertions)]
    test_fault: Option<String>,
}

#[cfg(debug_assertions)]
fn parse_args() -> Result<CliOptions, String> {
    let mut library_path: Option<PathBuf> = None;
    let mut test_fault: Option<String> = None;

    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let arg_str = arg.to_string_lossy();
        if arg_str == "--library-path" {
            let Some(value) = args.next() else {
                return Err("--library-path requires an absolute path argument".to_owned());
            };
            library_path = Some(PathBuf::from(value));
            continue;
        }
        if let Some(value) = arg_str.strip_prefix("--test-fault=") {
            test_fault = Some(value.to_owned());
            continue;
        }
        return Err(format!("unrecognized argument: {arg_str}"));
    }

    Ok(CliOptions {
        library_path,
        test_fault,
    })
}

#[cfg(not(debug_assertions))]
fn parse_args() -> Result<CliOptions, String> {
    let _ = std::marker::PhantomData::<PathBuf>;
    if let Some(arg) = std::env::args_os().nth(1) {
        return Err(format!("unrecognized argument: {}", arg.to_string_lossy()));
    }
    Ok(CliOptions {})
}

fn run_ipc_loop(options: &CliOptions) -> ExitCode {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());

    let mut loaded_lib: Option<Result<LibRawLibrary, String>> = None;

    loop {
        let request = match HostRequest::read_from(&mut reader) {
            Ok(req) => req,
            Err(ProtocolError::Io(err)) if err.kind() == io::ErrorKind::UnexpectedEof => {
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                let resp = HostResponse {
                    status: ResponseStatus::ErrDecode,
                    width: 0,
                    height: 0,
                    detail: err.to_string(),
                    data: Vec::new(),
                };
                let _ = resp.write_to(&mut writer);
                return ExitCode::from(1);
            }
        };

        let lib_result = loaded_lib.get_or_insert_with(|| load_library(options));
        let response = match lib_result {
            Ok(lib) => lib.handle_request(&request),
            Err(err_msg) => HostResponse {
                status: ResponseStatus::ErrMissingLibrary,
                width: 0,
                height: 0,
                detail: err_msg.clone(),
                data: Vec::new(),
            },
        };

        if let Err(err) = response.write_to(&mut writer) {
            let _ = writeln!(io::stderr(), "failed to write IPC response: {err}");
            return ExitCode::from(1);
        }
    }
}

fn load_library(options: &CliOptions) -> Result<LibRawLibrary, String> {
    #[cfg(debug_assertions)]
    if let Some(explicit_path) = &options.library_path {
        return LibRawLibrary::load_from_path(explicit_path).map_err(|err| err.to_string());
    }
    let _ = options;
    LibRawLibrary::load_default().map_err(|err| err.to_string())
}

#[cfg(debug_assertions)]
fn emit_oversize_test_frame() {
    use rv_codec_host::protocol::{PROTOCOL_VERSION, RESPONSE_MAGIC};

    // Emit a malformed RVCR frame claiming 20000x20000 RGBA8 (1.6 GiB) without allocating it.
    let mut header = [0u8; 24];
    header[0..4].copy_from_slice(&RESPONSE_MAGIC);
    header[4..6].copy_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    header[6] = ResponseStatus::OkRgba as u8;
    header[7] = 0;
    header[8..12].copy_from_slice(&20_000u32.to_le_bytes());
    header[12..16].copy_from_slice(&20_000u32.to_le_bytes());
    header[16..20].copy_from_slice(&0u32.to_le_bytes());
    header[20..24].copy_from_slice(&(1_600_000_000u32).to_le_bytes());

    let mut out = io::stdout().lock();
    let _ = out.write_all(&header);
    let _ = out.flush();
}

#[cfg(unix)]
fn apply_unix_rlimits() {
    fn clamp_rlimit(resource: libc::__rlimit_resource_t, desired: libc::rlim_t) {
        let mut current = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `current` is valid stack storage for `getrlimit`.
        if unsafe { libc::getrlimit(resource, &mut current) } != 0 {
            return;
        }
        let target_max = if current.rlim_max == libc::RLIM_INFINITY {
            desired
        } else {
            current.rlim_max.min(desired)
        };
        let target_cur = target_max;
        let next = libc::rlimit {
            rlim_cur: target_cur,
            rlim_max: target_max,
        };
        // SAFETY: `next` is a valid initialized `rlimit` struct with `rlim_cur <= rlim_max`.
        unsafe {
            libc::setrlimit(resource, &next);
        }
    }

    clamp_rlimit(libc::RLIMIT_CORE, 0);
    clamp_rlimit(libc::RLIMIT_AS, SANDBOX_MEMORY_LIMIT_BYTES as libc::rlim_t);
}
