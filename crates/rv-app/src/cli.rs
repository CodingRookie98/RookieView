// SPDX-License-Identifier: GPL-3.0-only
//! CLI parsing and profile overrides extracted from `main.rs`.

use rv_core::{
    AppConfig, Command, EscAction, ImageError, InputProfile, NavBoundaryPolicy, ViewerSession,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileOverride {
    Classic,
    Default,
}

/// Slideshow activation requested on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlideshowRequest {
    /// `--slideshow`: use the persisted `slideshow_interval_secs`.
    Persisted,
    /// `--slideshow=<1..9>`: explicit interval for this launch, clamped to `1..=9`.
    Interval(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CliOptions {
    pub(crate) show_version: bool,
    pub(crate) debug_log: bool,
    pub(crate) post_update: bool,
    pub(crate) profile_override: Option<ProfileOverride>,
    pub(crate) slideshow: Option<SlideshowRequest>,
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
    let mut slideshow = None;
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
            if arg == "--slideshow" {
                slideshow = Some(SlideshowRequest::Persisted);
                continue;
            }
            if let Some(value) = arg.strip_prefix("--slideshow=") {
                match parse_slideshow_interval(value) {
                    Some(interval) => slideshow = Some(SlideshowRequest::Interval(interval)),
                    None => {
                        if unknown_flag.is_none() {
                            unknown_flag = Some(arg);
                        }
                    }
                }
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
        slideshow,
        target_path,
        unknown_flag,
    }
}

/// Parse the value after `--slideshow=` as a numeric seconds interval clamped to `1..=9`.
fn parse_slideshow_interval(value: &str) -> Option<u8> {
    value.parse::<u32>().ok().map(|secs| secs.clamp(1, 9) as u8)
}

/// Decide whether this launch should dispatch `SlideshowStart` once the startup document has
/// been attached to `session`.
///
/// A bare `--slideshow` uses the persisted `slideshow_interval_secs`; an explicit
/// `--slideshow=<N>` is defensively clamped to `1..=9`. Empty sessions, directories without
/// supported images, and unopenable startup targets never start a slideshow. The returned
/// command is meant to be dispatched through `ViewerShell::handle_ui_action` so the normal
/// OSD/timer coordination runs exactly as it does for the toolbar panel and Ctrl+1..9.
pub(crate) fn startup_slideshow_command(
    request: Option<SlideshowRequest>,
    session: &ViewerSession,
) -> Option<Command> {
    let request = request?;
    let snapshot = session.snapshot();
    if snapshot.startup_error.is_some() || snapshot.document.current_index.is_none() {
        return None;
    }
    let interval_secs = match request {
        SlideshowRequest::Persisted => session.config().slideshow_interval_secs.clamp(1, 9),
        SlideshowRequest::Interval(secs) => secs.clamp(1, 9),
    };
    Some(Command::SlideshowStart { interval_secs })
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
        ImageError::Archive(kind, detail) => format!("archive error ({kind:?}): {detail}"),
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
