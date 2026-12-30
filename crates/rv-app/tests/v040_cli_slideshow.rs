// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 T-5 contracts: `--slideshow` CLI parsing/startup, localized installer slideshow
//! context-menu entries, and shell-registration QA coverage.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rv_core::cli_overrides::SharedCliOverrides;
use rv_core::{
    AppConfig, Command, DocumentList, Effect, EscAction, ImageError, InputProfile,
    NavBoundaryPolicy, ViewerSession,
};

#[path = "../src/cli.rs"]
mod cli;

use cli::{
    ProfileOverride, SlideshowRequest, apply_profile_override, format_image_error_for_log,
    parse_cli_args, resolve_debug_log_active, startup_slideshow_command,
};

const MAIN_SRC: &str = include_str!("../src/main.rs");
const INSTALLER_SRC: &str = include_str!("../../../installer/windows/rookieview.iss");
const QA_SCRIPT_SRC: &str = include_str!("../../../scripts/qa/v011-shell-registration.ps1");

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rookieview-v040-cli-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path)
            .unwrap_or_else(|err| panic!("create temp dir {}: {err}", path.display()));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn copy_fixture_png(dest: &Path) {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../rv-image/tests/fixtures/good/png/rgba_3x2.png");
    fs::copy(&fixture, dest).unwrap_or_else(|err| {
        panic!(
            "copy fixture {} -> {}: {err}",
            fixture.display(),
            dest.display()
        )
    });
}

fn parse(args: &[&str]) -> cli::CliOptions {
    parse_cli_args(args.iter().map(|arg| (*arg).to_owned()))
}

fn find_line<'a>(source: &'a str, needle: &str) -> Option<&'a str> {
    source.lines().find(|line| line.contains(needle))
}

fn required_line<'a>(source: &'a str, needle: &str, context: &str) -> &'a str {
    find_line(source, needle)
        .unwrap_or_else(|| panic!("{context}: missing line containing {needle:?}"))
}

#[test]
fn parse_cli_args_recognizes_slideshow_flag_and_interval() {
    let bare = parse(&["--slideshow"]);
    assert_eq!(bare.slideshow, Some(SlideshowRequest::Persisted));
    assert_eq!(bare.unknown_flag, None);
    assert_eq!(bare.target_path, None);

    let bare_with_dir = parse(&["--slideshow", "album"]);
    assert_eq!(bare_with_dir.slideshow, Some(SlideshowRequest::Persisted));
    assert_eq!(bare_with_dir.target_path, Some(PathBuf::from("album")));
    assert_eq!(bare_with_dir.unknown_flag, None);

    for secs in 1_u8..=9 {
        let arg = format!("--slideshow={secs}");
        let parsed = parse(&[arg.as_str(), "photo.png"]);
        assert_eq!(parsed.slideshow, Some(SlideshowRequest::Interval(secs)));
        assert_eq!(parsed.target_path, Some(PathBuf::from("photo.png")));
        assert_eq!(parsed.unknown_flag, None);
    }

    assert_eq!(
        parse(&["--slideshow=0"]).slideshow,
        Some(SlideshowRequest::Interval(1)),
        "numeric intervals below the supported range clamp to 1"
    );
    assert_eq!(
        parse(&["--slideshow=10"]).slideshow,
        Some(SlideshowRequest::Interval(9)),
        "numeric intervals above the supported range clamp to 9"
    );
    assert_eq!(
        parse(&["--slideshow=999"]).slideshow,
        Some(SlideshowRequest::Interval(9))
    );
    assert_eq!(
        parse(&["--slideshow=2", "--slideshow"]).slideshow,
        Some(SlideshowRequest::Persisted),
        "the last slideshow flag wins"
    );
    assert_eq!(
        parse(&["--slideshow", "--slideshow=7"]).slideshow,
        Some(SlideshowRequest::Interval(7))
    );
}

#[test]
fn parse_cli_args_rejects_non_numeric_slideshow_values_as_unknown() {
    for arg in [
        "--slideshow=abc",
        "--slideshow=",
        "--slideshow=-1",
        "--slideshow=4.5",
        "--slideshow=7s",
    ] {
        let parsed = parse(&[arg, "photo.png"]);
        assert_eq!(parsed.slideshow, None, "{arg} must not start a slideshow");
        assert_eq!(
            parsed.unknown_flag.as_deref(),
            Some(arg),
            "{arg} must be reported as an unknown option"
        );
        assert_eq!(parsed.target_path, Some(PathBuf::from("photo.png")));
    }
}

#[test]
fn parse_cli_args_preserves_existing_flags_double_dash_and_profile_override() {
    let combined = parse(&[
        "--profile=classic",
        "--post-update",
        "--debug-log",
        "--slideshow=4",
        "folder",
    ]);
    assert_eq!(
        combined.profile_override,
        Some(cli::ProfileOverride::Classic)
    );
    assert!(combined.post_update);
    assert!(combined.debug_log);
    assert_eq!(combined.slideshow, Some(SlideshowRequest::Interval(4)));
    assert_eq!(combined.target_path, Some(PathBuf::from("folder")));
    assert_eq!(combined.unknown_flag, None);

    let after_double_dash = parse(&["--", "--slideshow", "--profile=classic"]);
    assert_eq!(after_double_dash.slideshow, None);
    assert_eq!(after_double_dash.profile_override, None);
    assert_eq!(after_double_dash.unknown_flag, None);
    assert_eq!(
        after_double_dash.target_path,
        Some(PathBuf::from("--slideshow"))
    );

    assert!(parse(&["--version"]).show_version);
    assert!(parse(&["-V"]).show_version);
    assert_eq!(parse(&["--bogus"]).unknown_flag.as_deref(), Some("--bogus"));
    let slideshow_then_unknown = parse(&["--slideshow", "--bogus", "file.png"]);
    assert_eq!(
        slideshow_then_unknown.slideshow,
        Some(SlideshowRequest::Persisted)
    );
    assert_eq!(
        slideshow_then_unknown.unknown_flag.as_deref(),
        Some("--bogus")
    );
}

#[test]
fn cli_helpers_preserve_debug_log_redaction_and_profile_override_behavior() {
    assert!(!resolve_debug_log_active(false, false, None));
    assert!(resolve_debug_log_active(false, false, Some(" debug ")));
    let err = ImageError::Unsupported("secret/private/album.png".to_owned());
    let redacted = format_image_error_for_log(&err, false);
    assert!(!redacted.contains("secret") && !redacted.contains("private"));
    assert!(format_image_error_for_log(&err, true).contains("secret"));

    let baseline = AppConfig::default();
    let classic = apply_profile_override(baseline.clone(), Some(ProfileOverride::Classic));
    assert_eq!(classic.input_profile, InputProfile::ClassicZoom);
    assert_eq!(classic.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(classic.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(apply_profile_override(baseline.clone(), None), baseline);
}

#[test]
fn startup_slideshow_command_uses_persisted_interval_for_directories() {
    let dir = TempDir::new("startup-dir");
    copy_fixture_png(&dir.path().join("a.png"));
    copy_fixture_png(&dir.path().join("b.png"));
    let config = AppConfig {
        slideshow_interval_secs: 6,
        ..AppConfig::default()
    };
    let list = DocumentList::from_dir(dir.path())
        .unwrap_or_else(|err| panic!("build directory list {}: {err}", dir.path().display()));
    assert_eq!(list.files().len(), 2);
    let (mut session, initial_effects) =
        ViewerSession::from_document_list_with_config(list, config);
    assert!(
        matches!(initial_effects.first(), Some(Effect::Decode { .. })),
        "opening the folder must keep the first image decode as the first startup effect"
    );
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Persisted), &session),
        Some(Command::SlideshowStart { interval_secs: 6 }),
        "bare --slideshow uses persisted slideshow_interval_secs"
    );

    let command = startup_slideshow_command(Some(SlideshowRequest::Persisted), &session)
        .unwrap_or_else(|| panic!("slideshow command for opened folder"));
    let effects = session.dispatch(command);
    assert!(session.snapshot().playback.slideshow.active);
    assert_eq!(session.snapshot().playback.slideshow.interval_secs, 6);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::ScheduleSlideshowTick { interval_ms: 6000 })),
        "startup slideshow must schedule its tick"
    );
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistConfig)),
        "the persisted interval matching config must not trigger an unnecessary save"
    );
    assert_eq!(session.snapshot().document.files.len(), 2);
    assert!(session.snapshot().document.current_index.is_some());
}

#[test]
fn startup_slideshow_command_uses_persisted_interval_for_files_and_explicit_interval_persists() {
    let dir = TempDir::new("startup-file");
    let image = dir.path().join("b.png");
    copy_fixture_png(&image);
    let config = AppConfig {
        slideshow_interval_secs: 6,
        ..AppConfig::default()
    };
    let list = DocumentList::from_file(&image)
        .unwrap_or_else(|err| panic!("build file list {}: {err}", image.display()));
    let (mut session, initial_effects) =
        ViewerSession::from_document_list_with_config(list, config);
    assert!(matches!(
        initial_effects.first(),
        Some(Effect::Decode { .. })
    ));
    assert_eq!(
        session.snapshot().document.current_path,
        Some(image.as_path())
    );
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Persisted), &session),
        Some(Command::SlideshowStart { interval_secs: 6 })
    );

    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Interval(7)), &session),
        Some(Command::SlideshowStart { interval_secs: 7 }),
        "--slideshow=N selects the explicit interval"
    );
    let command = startup_slideshow_command(Some(SlideshowRequest::Interval(7)), &session)
        .unwrap_or_else(|| panic!("explicit slideshow command"));
    let effects = session.dispatch(command);
    assert!(session.snapshot().playback.slideshow.active);
    assert_eq!(session.snapshot().playback.slideshow.interval_secs, 7);
    assert_eq!(session.config().slideshow_interval_secs, 7);
    assert_eq!(session.config_for_persistence().slideshow_interval_secs, 7);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::ScheduleSlideshowTick { interval_ms: 7000 }))
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistConfig))
    );
    assert_eq!(
        session.snapshot().document.current_path,
        Some(image.as_path())
    );
}

#[test]
fn startup_slideshow_interval_persists_without_leaking_cli_profile_override() {
    let dir = TempDir::new("profile-isolation");
    copy_fixture_png(&dir.path().join("a.png"));
    let baseline = AppConfig {
        input_profile: InputProfile::BandiViewDefault,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::StopWithHint,
        slideshow_interval_secs: 3,
        ..AppConfig::default()
    };
    let effective = apply_profile_override(baseline.clone(), Some(ProfileOverride::Classic));
    assert_eq!(effective.input_profile, InputProfile::ClassicZoom);
    let shared = SharedCliOverrides::new(&baseline, &effective);
    let list = DocumentList::from_dir(dir.path()).unwrap_or_else(|err| panic!("list: {err}"));
    let (session, _) = ViewerSession::from_document_list_with_config(list, effective);
    let mut session = session.with_shared_cli_profile_overrides(&shared);
    assert!(session.has_cli_profile_overrides());

    let command = startup_slideshow_command(Some(SlideshowRequest::Interval(7)), &session)
        .unwrap_or_else(|| panic!("slideshow command with profile override"));
    let effects = session.dispatch(command);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistConfig))
    );
    assert_eq!(session.config().slideshow_interval_secs, 7);
    assert_eq!(session.config().input_profile, InputProfile::ClassicZoom);

    let persisted = session.config_for_persistence();
    assert_eq!(persisted.slideshow_interval_secs, 7);
    assert_eq!(
        persisted.input_profile, baseline.input_profile,
        "--slideshow persistence must not leak the temporary --profile override"
    );
    assert_eq!(persisted.esc_action, baseline.esc_action);
    assert_eq!(persisted.nav_boundary, baseline.nav_boundary);
}

#[test]
fn startup_slideshow_command_skips_empty_or_failed_sessions_and_clamps() {
    let config = AppConfig::default();
    let empty = ViewerSession::with_config(config.clone());
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Persisted), &empty),
        None,
        "--slideshow without a target must not start a slideshow"
    );
    let failed = ViewerSession::from_startup_error(ImageError::Unsupported("bad".to_owned()));
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Persisted), &failed),
        None,
        "an unopenable target must not start a slideshow"
    );
    let empty_dir = TempDir::new("empty-dir");
    let empty_list = DocumentList::from_dir(empty_dir.path())
        .unwrap_or_else(|err| panic!("build empty directory list: {err}"));
    let (empty_dir_session, _) =
        ViewerSession::from_document_list_with_config(empty_list, config.clone());
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Persisted), &empty_dir_session),
        None,
        "a directory without supported images must not start a slideshow"
    );

    let dir = TempDir::new("clamp");
    copy_fixture_png(&dir.path().join("a.png"));
    let list = DocumentList::from_dir(dir.path()).unwrap_or_else(|err| panic!("list: {err}"));
    let (session, _) = ViewerSession::from_document_list_with_config(list, config);
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Interval(0)), &session),
        Some(Command::SlideshowStart { interval_secs: 1 })
    );
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Interval(42)), &session),
        Some(Command::SlideshowStart { interval_secs: 9 })
    );
    assert_eq!(startup_slideshow_command(None, &session), None);
    let low = AppConfig {
        slideshow_interval_secs: 0,
        ..AppConfig::default()
    };
    let list = DocumentList::from_dir(dir.path()).unwrap_or_else(|err| panic!("list: {err}"));
    let (low_session, _) = ViewerSession::from_document_list_with_config(list, low);
    assert_eq!(
        startup_slideshow_command(Some(SlideshowRequest::Persisted), &low_session),
        Some(Command::SlideshowStart { interval_secs: 1 }),
        "persisted intervals are defensively clamped too"
    );
}

#[test]
fn main_wires_slideshow_startup_through_shell_handle_ui_action() {
    for needle in [
        "use rv_ui::UiAction;",
        "startup_slideshow_command,",
        "startup_slideshow_command(slideshow, &session)",
        "window.defer(cx, move |window, cx| {",
        "handle_ui_action(UiAction::Dispatch(command), window, cx)",
        "cli.slideshow,",
    ] {
        assert!(
            MAIN_SRC.contains(needle),
            "main.rs must wire startup slideshow through ViewerShell: missing {needle:?}"
        );
    }
    let dispatch_pos = MAIN_SRC
        .find("handle_ui_action(UiAction::Dispatch(command), window, cx)")
        .unwrap_or_else(|| panic!("slideshow dispatch missing"));
    let view_pos = MAIN_SRC[..dispatch_pos]
        .rfind("ViewerShell::new")
        .unwrap_or_else(|| panic!("ViewerShell::new must precede slideshow dispatch"));
    assert!(
        view_pos < dispatch_pos,
        "startup slideshow must dispatch after the shell is constructed"
    );
}

#[test]
fn installer_adds_localized_slideshow_subcommands_for_every_extension_and_directories() {
    for line in [
        "english.StartSlideshowInRookieView=Start slideshow in RookieView",
        "chinesesimplified.StartSlideshowInRookieView=用 RookieView 幻灯片播放",
    ] {
        assert!(
            INSTALLER_SRC.contains(line),
            "installer custom messages must contain {line:?}"
        );
    }

    let prefix = r#"Subkey: "Software\Classes\SystemFileAssociations\."#;
    let mut extensions = BTreeSet::new();
    for line in INSTALLER_SRC.lines() {
        if let Some(start) = line.find(prefix) {
            let rest = &line[start + prefix.len()..];
            if let Some(end) = rest.find(r#"\shell\RookieView"#) {
                extensions.insert(rest[..end].to_owned());
            }
        }
    }
    let archive_exts: BTreeSet<String> = ["zip", "cbz", "7z", "cb7", "tar", "tgz"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        extensions.len(),
        53,
        "installer must keep all 47 image aliases plus 6 native built-in archive extensions"
    );
    for excluded in ["rar", "cbr", "gz"] {
        assert!(
            !extensions.contains(excluded),
            "installer must not register .{excluded}"
        );
    }

    for ext in &extensions {
        let open_label = format!(
            r#"Subkey: "Software\Classes\SystemFileAssociations\.{ext}\shell\RookieView\shell\open";"#
        );
        required_line(INSTALLER_SRC, &open_label, "existing open subcommand");
        let slideshow_label = format!(
            r#"Subkey: "Software\Classes\SystemFileAssociations\.{ext}\shell\RookieView\shell\slideshow";"#
        );
        if archive_exts.contains(ext) {
            assert!(
                find_line(INSTALLER_SRC, &slideshow_label).is_none(),
                "native archive .{ext} must not register slideshow subcommand"
            );
            continue;
        }
        let label_line =
            required_line(INSTALLER_SRC, &slideshow_label, "extension slideshow label");
        assert!(label_line.contains(r#"ValueData: "{cm:StartSlideshowInRookieView}""#));
        assert!(label_line.contains("Flags: uninsdeletekey"));
        assert!(label_line.contains("Tasks: contextmenu"));
        let slideshow_command = format!(
            r#"Subkey: "Software\Classes\SystemFileAssociations\.{ext}\shell\RookieView\shell\slideshow\command";"#
        );
        let command_line = required_line(
            INSTALLER_SRC,
            &slideshow_command,
            "extension slideshow command",
        );
        assert!(
            command_line.contains(r#"ValueData: """{app}\rookieview.exe"" --slideshow ""%1""""#)
        );
        assert!(command_line.contains("Flags: uninsdeletekey"));
        assert!(command_line.contains("Tasks: contextmenu"));
        assert!(!command_line.contains("Tasks: associations"));
    }

    let directory_label = required_line(
        INSTALLER_SRC,
        r#"Subkey: "Software\Classes\Directory\shell\RookieView\shell\slideshow";"#,
        "directory slideshow label",
    );
    assert!(directory_label.contains(r#"ValueData: "{cm:StartSlideshowInRookieView}""#));
    assert!(directory_label.contains("Flags: uninsdeletekey"));
    assert!(directory_label.contains("Tasks: contextmenu"));
    let directory_command = required_line(
        INSTALLER_SRC,
        r#"Subkey: "Software\Classes\Directory\shell\RookieView\shell\slideshow\command";"#,
        "directory slideshow command",
    );
    assert!(
        directory_command.contains(r#"ValueData: """{app}\rookieview.exe"" --slideshow ""%1""""#)
    );
    assert!(directory_command.contains("Flags: uninsdeletekey"));
    assert!(directory_command.contains("Tasks: contextmenu"));
    required_line(
        INSTALLER_SRC,
        r#"Subkey: "Software\Classes\Directory\shell\RookieView\shell\browse";"#,
        "existing directory browse subcommand",
    );
    assert!(!INSTALLER_SRC.contains("IExplorerCommand"));
    assert!(!INSTALLER_SRC.contains("rv_shell.dll"));
}

#[test]
fn qa_script_asserts_open_browse_and_slideshow_subcommands_and_clean_uninstall() {
    assert!(
        QA_SCRIPT_SRC.bytes().all(|byte| byte < 0x80),
        "QA script must stay ASCII-only for Windows PowerShell 5.1"
    );
    for needle in [
        "$SlideshowLabelEnglish = 'Start slideshow in RookieView'",
        "$SlideshowLabelChinese = [System.Text.RegularExpressions.Regex]::Unescape('\\u7528 RookieView \\u5e7b\\u706f\\u7247\\u64ad\\u653e')",
        "$ExpectedSlideshowCommand = '\"' + $ExpectedExe + '\" --slideshow \"%1\"'",
        "($ctxKey + '\\shell\\slideshow')",
        "($ctxKey + '\\shell\\slideshow\\command')",
        "Context Slideshow label",
        "Context Slideshow command",
        "@($SlideshowLabelEnglish, $SlideshowLabelChinese)",
        "@($ExpectedSlideshowCommand)",
        "($dirKey + '\\shell\\slideshow')",
        "($dirKey + '\\shell\\slideshow\\command')",
        "Directory Slideshow label",
        "Directory Slideshow command",
        "uninstall SystemFileAssociations slideshow ",
        "uninstall SystemFileAssociations open ",
        "uninstall Directory slideshow",
        "uninstall Directory browse",
        "$ObservedLabels['slideshowLabel']",
        "$ObservedLabels['directorySlideshowLabel']",
    ] {
        assert!(
            QA_SCRIPT_SRC.contains(needle),
            "QA script must cover slideshow/open/browse registration and uninstall: missing {needle:?}"
        );
    }
    assert!(
        QA_SCRIPT_SRC.contains("Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($ctxKey + '\\shell\\open') -ValueName '' -ExpectedAny @($OpenLabelEnglish, $OpenLabelChinese)"),
        "existing open label assertion must remain"
    );
    assert!(
        QA_SCRIPT_SRC.contains("Test-StringValue -Failures $failures -Root $script:Hkcu -SubKey ($dirKey + '\\shell\\browse') -ValueName '' -ExpectedAny @($BrowseLabelEnglish, $BrowseLabelChinese)"),
        "existing browse label assertion must remain"
    );
}
