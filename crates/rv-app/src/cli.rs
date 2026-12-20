// SPDX-License-Identifier: GPL-3.0-only
//! CLI parsing and profile overrides extracted from `main.rs`.

use rv_core::{AppConfig, EscAction, ImageError, InputProfile, NavBoundaryPolicy};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileOverride {
    Classic,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CliOptions {
    pub(crate) show_version: bool,
    pub(crate) debug_log: bool,
    pub(crate) post_update: bool,
    pub(crate) profile_override: Option<ProfileOverride>,
    pub(crate) target_path: Option<PathBuf>,
    pub(crate) unknown_flag: Option<String>,
}

pub(crate) fn parse_cli_args<I>(args: I) -> CliOptions
where
    I: IntoIterator<Item = String>,
{
    let mut show_version = false;
    let mut debug_log = false;
    let mut post_update = false;
    let mut profile_override = None;
    let mut target_path = None;
    let mut unknown_flag = None;
    let mut positional_only = false;

    for arg in args {
        if !positional_only {
            if arg == "--" {
                positional_only = true;
                continue;
            }
            if arg == "--version" || arg == "-V" {
                show_version = true;
                continue;
            }
            if arg == "--debug-log" {
                debug_log = true;
                continue;
            }
            if arg == "--post-update" {
                post_update = true;
                continue;
            }
            if arg == "--profile=classic" {
                profile_override = Some(ProfileOverride::Classic);
                continue;
            }
            if arg == "--profile=default" {
                profile_override = Some(ProfileOverride::Default);
                continue;
            }
            if arg.starts_with("--") {
                if unknown_flag.is_none() {
                    unknown_flag = Some(arg);
                }
                continue;
            }
        }
        if target_path.is_none() {
            target_path = Some(PathBuf::from(arg));
        }
    }

    CliOptions {
        show_version,
        debug_log,
        post_update,
        profile_override,
        target_path,
        unknown_flag,
    }
}

pub(crate) fn resolve_debug_log_active(
    cfg_debug: bool,
    cli_debug: bool,
    rv_log_env: Option<&str>,
) -> bool {
    cfg_debug
        || cli_debug
        || rv_log_env.is_some_and(|val| {
            let trimmed = val.trim();
            trimmed.eq_ignore_ascii_case("debug") || trimmed.eq_ignore_ascii_case("trace")
        })
}

pub(crate) fn format_image_error_for_log(err: &ImageError, debug_log: bool) -> String {
    if debug_log {
        return err.to_string();
    }
    match err {
        ImageError::Io(io_err) => format!("io error ({:?})", io_err.kind()),
        ImageError::Unsupported(_) => "unsupported image format".to_owned(),
        ImageError::Decode(msg) => format!("decode error: {msg}"),
        ImageError::TooLarge(msg) => format!("image too large: {msg}"),
        ImageError::Cancelled => "decode cancelled".to_owned(),
    }
}

pub(crate) fn apply_profile_override(
    mut cfg: AppConfig,
    override_kind: Option<ProfileOverride>,
) -> AppConfig {
    match override_kind {
        Some(ProfileOverride::Classic) => {
            cfg.input_profile = InputProfile::ClassicZoom;
            cfg.esc_action = EscAction::ExitFullscreenOnly;
            cfg.nav_boundary = NavBoundaryPolicy::Wrap;
        }
        Some(ProfileOverride::Default) => {
            cfg.input_profile = InputProfile::BandiViewDefault;
            cfg.esc_action = EscAction::ExitApp;
            cfg.nav_boundary = NavBoundaryPolicy::StopWithHint;
        }
        None => {}
    }
    cfg
}
