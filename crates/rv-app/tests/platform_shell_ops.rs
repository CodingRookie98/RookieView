// SPDX-License-Identifier: GPL-3.0-only
//! Platform shell/file operation contracts migrated from rv-ui: exclusive copy permission
//! preservation, read-only cleanup, non-overwriting move, concurrency, and sibling discovery.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{SystemTime, UNIX_EPOCH};

use rv_app::platform::clipboard::{
    ClipboardError, ClipboardTool, copy_image_to_clipboard, resolve_linux_clipboard_tool,
};
use rv_app::platform::shell_ops::{
    ExternalEditorError, MoveFileError, RenameFileError, copy_file_exclusive, copy_file_to_dir,
    find_sibling_image_folder, launch_external_editor, move_file_without_overwrite,
    remove_readonly_tolerant, rename_file,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "rookieview-platform-shell-ops-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap_or_else(|err| panic!("create temp dir: {err}"));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

// ---------------------------------------------------------------------------
// v0.4.0 T-2: clipboard image export, rename_file and external editor launch.
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
fn rgba_sample() -> Vec<u8> {
    vec![
        255, 0, 0, 255, // top-left opaque red
        0, 255, 0, 128, // top-right translucent green
        0, 0, 255, 0, // bottom-left transparent blue
        255, 255, 255, 255, // bottom-right opaque white
    ]
}

fn write_fake_tool(path: &Path) {
    fs::write(path, b"#!/bin/sh\nexit 0\n").unwrap_or_else(|err| panic!("write tool: {err}"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)
            .unwrap_or_else(|err| panic!("tool metadata: {err}"))
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap_or_else(|err| panic!("chmod tool: {err}"));
    }
}

#[test]
fn resolve_linux_clipboard_tool_prefers_wayland_then_x11_and_falls_back() {
    use std::ffi::OsStr;

    let dir = TempDir::new("clipboard-tool-resolution");
    let empty_dir = dir.path().join("empty");
    let wayland_dir = dir.path().join("wayland-bin");
    let x11_dir = dir.path().join("x11-bin");
    for path in [&empty_dir, &wayland_dir, &x11_dir] {
        fs::create_dir_all(path).unwrap_or_else(|err| panic!("create bin dir: {err}"));
    }
    write_fake_tool(&wayland_dir.join("wl-copy"));
    write_fake_tool(&x11_dir.join("xclip"));

    let empty_path = std::env::join_paths([&empty_dir]).expect("join empty PATH");
    let wayland_path = std::env::join_paths([&wayland_dir]).expect("join wayland PATH");
    let x11_path = std::env::join_paths([&x11_dir]).expect("join x11 PATH");
    let both_path = std::env::join_paths([&wayland_dir, &x11_dir]).expect("join both PATH");
    let wayland = OsStr::new("wayland-0");

    assert_eq!(ClipboardTool::WlCopy.program(), "wl-copy");
    assert_eq!(ClipboardTool::WlCopy.args(), &["--type", "image/png"]);
    assert_eq!(ClipboardTool::Xclip.program(), "xclip");
    assert_eq!(
        ClipboardTool::Xclip.args(),
        &["-selection", "clipboard", "-t", "image/png", "-i"]
    );

    assert_eq!(
        resolve_linux_clipboard_tool(Some(wayland), Some(empty_path.as_os_str())),
        Err(ClipboardError::NoClipboardTool)
    );
    assert_eq!(
        resolve_linux_clipboard_tool(None, Some(empty_path.as_os_str())),
        Err(ClipboardError::NoClipboardTool)
    );
    let missing_tool_message = ClipboardError::NoClipboardTool.to_string().to_lowercase();
    assert!(
        missing_tool_message.contains("wl-copy") && missing_tool_message.contains("xclip"),
        "structured error must name both clipboard tools: {missing_tool_message}"
    );

    assert_eq!(
        resolve_linux_clipboard_tool(Some(wayland), Some(wayland_path.as_os_str())),
        Ok(ClipboardTool::WlCopy)
    );
    assert_eq!(
        resolve_linux_clipboard_tool(None, Some(x11_path.as_os_str())),
        Ok(ClipboardTool::Xclip)
    );
    assert_eq!(
        resolve_linux_clipboard_tool(Some(wayland), Some(&both_path)),
        Ok(ClipboardTool::WlCopy),
        "Wayland sessions prefer wl-copy"
    );
    assert_eq!(
        resolve_linux_clipboard_tool(None, Some(&both_path)),
        Ok(ClipboardTool::Xclip),
        "X11 sessions prefer xclip"
    );
    assert_eq!(
        resolve_linux_clipboard_tool(Some(OsStr::new("")), Some(&both_path)),
        Ok(ClipboardTool::Xclip),
        "an empty WAYLAND_DISPLAY is treated as X11"
    );
    assert_eq!(
        resolve_linux_clipboard_tool(
            Some(OsStr::new("wayland-0")),
            Some(wayland_path.as_os_str())
        ),
        Ok(ClipboardTool::WlCopy),
        "wl-copy is used when it is on PATH in a Wayland session"
    );

    let tool_failed = ClipboardError::ToolFailed {
        tool: "xclip",
        status: Some(1),
        stderr: "Error: Can't open display: (null)".to_owned(),
    };
    let message = tool_failed.to_string();
    assert!(message.contains("xclip"), "{message}");
    assert!(message.contains("Can't open display"), "{message}");
}

#[test]
fn copy_image_to_clipboard_rejects_invalid_rgba_before_touching_clipboard() {
    let err = copy_image_to_clipboard(0, 0, &[]).expect_err("zero dimensions must fail");
    assert!(matches!(err, ClipboardError::InvalidImage(_)), "{err:?}");
    let err = copy_image_to_clipboard(2, 2, &[0u8; 15]).expect_err("short buffer must fail");
    assert!(matches!(err, ClipboardError::InvalidImage(_)), "{err:?}");
    let message = err.to_string().to_lowercase();
    assert!(
        message.contains("rgba") || message.contains("buffer") || message.contains("length"),
        "invalid image error should be clear: {message}"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn windows_copy_image_to_clipboard_publishes_png_and_cf_dib() {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    let pixels = rgba_sample();
    copy_image_to_clipboard(2, 2, &pixels).expect("copy RGBA8 image to Windows clipboard");

    let png_name = [b'P' as u16, b'N' as u16, b'G' as u16, 0];
    let png_format = unsafe { RegisterClipboardFormatW(png_name.as_ptr()) };
    assert_ne!(png_format, 0, "PNG clipboard format must be registered");
    const CF_DIB_FORMAT: u32 = 8;

    let mut opened = false;
    for _ in 0..40 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(opened, "clipboard must be openable for readback");

    let read_format = |format: u32| -> Option<Vec<u8>> {
        let handle = unsafe { GetClipboardData(format) };
        if handle.is_null() {
            return None;
        }
        let locked = unsafe { GlobalLock(handle) };
        if locked.is_null() {
            return None;
        }
        let len = unsafe { GlobalSize(handle) };
        let bytes = if len == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(locked.cast::<u8>(), len) }.to_vec()
        };
        let _ = unsafe { GlobalUnlock(handle) };
        Some(bytes)
    };
    let has_dib = unsafe { IsClipboardFormatAvailable(CF_DIB_FORMAT) } != 0;
    let has_png = unsafe { IsClipboardFormatAvailable(png_format) } != 0;
    let dib_bytes = read_format(CF_DIB_FORMAT);
    let png_bytes = read_format(png_format);
    let _ = unsafe { EmptyClipboard() };
    unsafe {
        CloseClipboard();
    }

    assert!(has_png, "registered PNG clipboard format must be present");
    assert!(has_dib, "CF_DIB clipboard format must be present");

    let png_bytes = png_bytes.expect("PNG clipboard data handle");
    let decoded_png = rv_image::decode_bytes(&png_bytes, Some(rv_core::FormatKind::Png))
        .expect("clipboard PNG must decode");
    assert_eq!((decoded_png.width, decoded_png.height), (2, 2));
    assert_eq!(decoded_png.as_rgba8(), Some(pixels.as_slice()));

    let dib_bytes = dib_bytes.expect("CF_DIB clipboard data handle");
    assert_eq!(dib_bytes.len(), 40 + 16);
    assert_eq!(
        u32::from_le_bytes(dib_bytes[0..4].try_into().expect("biSize")),
        40
    );
    assert_eq!(
        i32::from_le_bytes(dib_bytes[4..8].try_into().expect("biWidth")),
        2
    );
    assert_eq!(
        i32::from_le_bytes(dib_bytes[8..12].try_into().expect("biHeight")),
        2
    );
    assert_eq!(
        u16::from_le_bytes(dib_bytes[12..14].try_into().expect("biPlanes")),
        1
    );
    assert_eq!(
        u16::from_le_bytes(dib_bytes[14..16].try_into().expect("biBitCount")),
        32
    );
    assert_eq!(
        u32::from_le_bytes(dib_bytes[16..20].try_into().expect("biCompression")),
        0
    );
    assert_eq!(
        u32::from_le_bytes(dib_bytes[20..24].try_into().expect("biSizeImage")),
        16
    );
    assert_eq!(
        &dib_bytes[40..],
        &[
            255, 0, 0, 0, 255, 255, 255, 255, 0, 0, 255, 255, 0, 255, 0, 128
        ],
        "CF_DIB must be bottom-up BGRA with alpha"
    );
}

#[test]
fn rename_file_moves_to_new_bare_name_in_same_parent() {
    let dir = TempDir::new("rename-ok");
    let src = dir.path().join("old.png");
    fs::write(&src, b"payload").expect("write source");
    let target = rename_file(&src, "new.png").expect("rename to new bare name");
    assert_eq!(target, dir.path().join("new.png"));
    assert!(!src.exists(), "old path must disappear after rename");
    assert_eq!(fs::read(&target).expect("read renamed file"), b"payload");
    let same = rename_file(&target, "new.png").expect("same-name rename is a no-op");
    assert_eq!(same, target);
    assert_eq!(fs::read(&target).expect("read same-name file"), b"payload");
}

#[test]
fn rename_file_refuses_overwriting_a_distinct_existing_file() {
    let dir = TempDir::new("rename-collision");
    let src = dir.path().join("source.png");
    let existing = dir.path().join("existing.png");
    fs::write(&src, b"source-payload").expect("write source");
    fs::write(&existing, b"existing-payload").expect("write existing");
    let err = rename_file(&src, "existing.png").expect_err("must not overwrite distinct target");
    assert!(
        matches!(&err, RenameFileError::TargetExists(path) if path == &existing),
        "unexpected error: {err:?}"
    );
    assert!(err.to_string().to_lowercase().contains("exist"), "{err}");
    assert_eq!(fs::read(&src).expect("read source"), b"source-payload");
    assert_eq!(
        fs::read(&existing).expect("read existing"),
        b"existing-payload"
    );
}

#[test]
fn rename_file_rejects_invalid_names_and_traversal_without_touching_files() {
    let root = TempDir::new("rename-invalid");
    let album = root.path().join("album");
    fs::create_dir_all(&album).expect("create album");
    let src = album.join("photo.png");
    fs::write(&src, b"payload").expect("write source");

    for bad in [
        "",
        ".",
        "..",
        "../escaped.png",
        "..\\escaped.png",
        "sub/nested.png",
        "sub\\nested.png",
        "CON",
        "nul.jpg",
        "CONIN$",
        "conin$.png",
        "CONOUT$ .jpg",
        "COM\u{00B9}",
        "com\u{00B2}.png",
        "COM\u{00B3} .jpg",
        "LPT\u{00B9}.png",
        "lpt\u{00B2}",
        "LPT\u{00B3} .webp",
        "bad:name.png",
        "trailing.",
        "trailing ",
    ] {
        let err = match rename_file(&src, bad) {
            Ok(path) => panic!("bad name {bad:?} must be rejected, got {path:?}"),
            Err(err) => err,
        };
        assert!(
            matches!(err, RenameFileError::InvalidName(_)),
            "bad name {bad:?}: {err:?}"
        );
        assert_eq!(fs::read(&src).expect("source intact"), b"payload");
    }
    assert!(!root.path().join("escaped.png").exists());
    assert!(!album.join("sub").exists());
    let mut names: Vec<String> = fs::read_dir(&album)
        .expect("read album")
        .map(|entry| {
            entry
                .expect("album entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, vec!["photo.png".to_owned()]);
}

#[test]
fn rename_file_missing_source_reports_io_error_without_creating_target() {
    let dir = TempDir::new("rename-missing");
    let missing = dir.path().join("missing.png");
    let err = rename_file(&missing, "renamed.png").expect_err("missing source must fail");
    assert!(matches!(err, RenameFileError::Io { .. }), "{err:?}");
    assert!(!dir.path().join("renamed.png").exists());
    let same_name = rename_file(&missing, "missing.png")
        .expect_err("same-name rename of a missing source must also fail");
    assert!(
        matches!(same_name, RenameFileError::Io { .. }),
        "{same_name:?}"
    );
}

#[cfg(target_os = "windows")]
#[test]
fn windows_rename_file_allows_case_only_rename_and_refuses_case_insensitive_collision() {
    let dir = TempDir::new("rename-case-only");
    let src = dir.path().join("photo.jpg");
    fs::write(&src, b"case-payload").expect("write source");

    let renamed = rename_file(&src, "Photo.JPG").expect("case-only rename must succeed");
    assert_eq!(renamed, dir.path().join("Photo.JPG"));
    assert_eq!(fs::read(&renamed).expect("read renamed"), b"case-payload");
    let names: Vec<String> = fs::read_dir(dir.path())
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        names,
        vec!["Photo.JPG".to_owned()],
        "on-disk casing changes"
    );

    let other = dir.path().join("Other.jpg");
    fs::write(&other, b"other-payload").expect("write distinct other file");
    let err = rename_file(&renamed, "OTHER.JPG")
        .expect_err("must not overwrite a distinct case-insensitive target");
    assert!(
        matches!(&err, RenameFileError::TargetExists(path) if path == &dir.path().join("OTHER.JPG")),
        "unexpected error: {err:?}"
    );
    assert_eq!(fs::read(&renamed).expect("source intact"), b"case-payload");
    assert_eq!(
        fs::read(&other).expect("distinct target intact"),
        b"other-payload"
    );

    // Pre-existing legacy predictable staging names must never be clobbered by case-only renames.
    let legacy_staging = dir
        .path()
        .join(format!(".rv-rename-PHOTO.jpg.{}.0.tmp", std::process::id()));
    if let Err(err) = fs::write(&legacy_staging, b"decoy-staging") {
        panic!("write decoy staging: {err}");
    }
    let renamed_again = match rename_file(&renamed, "PHOTO.jpg") {
        Ok(path) => path,
        Err(err) => panic!("second case-only rename must succeed: {err:?}"),
    };
    assert_eq!(renamed_again, dir.path().join("PHOTO.jpg"));
    assert_eq!(
        fs::read(&renamed_again).ok().as_deref(),
        Some(b"case-payload".as_slice())
    );
    assert_eq!(
        fs::read(&legacy_staging).ok().as_deref(),
        Some(b"decoy-staging".as_slice()),
        "legacy predictable staging filename must remain untouched"
    );
}

#[test]
fn launch_external_editor_rejects_empty_missing_and_directory_editors() {
    let dir = TempDir::new("editor-errors");
    let image = dir.path().join("image.png");
    fs::write(&image, b"img").expect("write image");

    let empty = launch_external_editor(Path::new(""), &image)
        .expect_err("empty editor path must be rejected");
    assert!(
        matches!(empty, ExternalEditorError::InvalidEditor(_)),
        "{empty:?}"
    );

    let missing = dir.path().join("missing-editor.exe");
    let err = launch_external_editor(&missing, &image).expect_err("missing editor must fail");
    assert!(
        matches!(&err, ExternalEditorError::InvalidEditor(path) if path == &missing),
        "unexpected error: {err:?}"
    );
    assert!(err.to_string().to_lowercase().contains("editor"), "{err}");

    let directory_editor =
        launch_external_editor(dir.path(), &image).expect_err("directory editor must fail");
    assert!(
        matches!(directory_editor, ExternalEditorError::InvalidEditor(_)),
        "{directory_editor:?}"
    );
}

#[test]
fn launch_external_editor_spawns_existing_executable_without_shell_metachar_expansion() {
    let dir = TempDir::new("editor-spawn");
    let metachar_name = "photo & echo injected ^ %PATH% (1).png";
    let image = dir.path().join(metachar_name);
    fs::write(&image, b"img").expect("write image");
    let editor = std::env::current_exe().expect("current test executable");
    launch_external_editor(&editor, &image).expect("existing executable should spawn");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![metachar_name.to_owned()],
        "shell metacharacters in the image path must not create side-effect files"
    );
}

#[cfg(unix)]
#[test]
fn launch_external_editor_passes_image_path_as_one_unmodified_argument() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("editor-argv");
    let captured = dir.path().join("captured-argv.txt");
    let image = dir.path().join("photo & $(touch nope).png");
    fs::write(&image, b"img").expect("write image");
    let script = dir.path().join("fake-editor.sh");
    let script_body = format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", captured.display());
    fs::write(&script, script_body).expect("write fake editor script");
    let mut permissions = fs::metadata(&script)
        .expect("script metadata")
        .permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&script, permissions).expect("make script executable");

    launch_external_editor(&script, &image).expect("script editor should spawn");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while !captured.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let recorded = fs::read_to_string(&captured).expect("editor wrote captured argv");
    assert_eq!(recorded, image.to_string_lossy());
    assert!(
        !dir.path().join("nope").exists(),
        "metacharacters in the image path must not be evaluated by a shell"
    );
}

#[test]
fn noop_host_platform_reports_unavailable_v040_services() {
    use rv_ui::shell::{HostPlatform, NoopHostPlatform};

    let host = NoopHostPlatform;
    assert!(
        HostPlatform::copy_image_to_clipboard(&host, 1, 1, &[0u8; 4])
            .expect_err("noop clipboard must be unavailable")
            .to_lowercase()
            .contains("clipboard")
    );
    assert!(
        HostPlatform::rename_file(&host, Path::new("a.png"), "b.png")
            .expect_err("noop rename must be unavailable")
            .to_lowercase()
            .contains("rename")
    );
    assert!(
        HostPlatform::launch_external_editor(&host, Path::new("editor.exe"), Path::new("a.png"))
            .expect_err("noop external editor must be unavailable")
            .to_lowercase()
            .contains("editor")
    );
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn set_readonly(path: &Path, readonly: bool) {
    let mut permissions = fs::metadata(path)
        .unwrap_or_else(|err| panic!("metadata: {err}"))
        .permissions();
    permissions.set_readonly(readonly);
    fs::set_permissions(path, permissions).unwrap_or_else(|err| panic!("set readonly: {err}"));
}

#[test]
fn copy_file_exclusive_preserves_read_only_attribute_and_contents() {
    let dir = TempDir::new("readonly");
    let src = dir.path().join("src.bin");
    let target = dir.path().join("dest.bin");
    fs::write(&src, b"payload").expect("write src");
    set_readonly(&src, true);

    copy_file_exclusive(&src, &target).expect("copy");
    assert_eq!(fs::read(&target).expect("read target"), b"payload");
    assert!(
        fs::metadata(&target)
            .expect("target meta")
            .permissions()
            .readonly(),
        "copied file must retain the source read-only attribute"
    );

    remove_readonly_tolerant(&target).expect("cleanup target");
    remove_readonly_tolerant(&src).expect("cleanup src");
}

#[test]
fn copy_file_exclusive_keeps_writable_source_writable() {
    let dir = TempDir::new("writable");
    let src = dir.path().join("src.bin");
    let target = dir.path().join("dest.bin");
    fs::write(&src, b"payload").expect("write src");

    copy_file_exclusive(&src, &target).expect("copy");
    assert!(
        !fs::metadata(&target)
            .expect("target meta")
            .permissions()
            .readonly(),
        "copied file must stay writable when the source is writable"
    );
}

#[test]
fn copy_file_exclusive_creates_new_target_and_preserves_source() {
    let dir = TempDir::new("copy-ok");
    let src = dir.path().join("src.png");
    let target = dir.path().join("target.png");
    fs::write(&src, b"payload").expect("write src");
    copy_file_exclusive(&src, &target).expect("exclusive copy should succeed");
    assert_eq!(fs::read(&src).expect("read src"), b"payload");
    assert_eq!(fs::read(&target).expect("read target"), b"payload");
}

#[test]
fn copy_file_exclusive_refuses_existing_target_without_overwrite() {
    let dir = TempDir::new("copy-exists");
    let src = dir.path().join("src.png");
    let target = dir.path().join("target.png");
    fs::write(&src, b"source-payload").expect("write src");
    fs::write(&target, b"existing-payload").expect("write target");
    let err = copy_file_exclusive(&src, &target).expect_err("existing target must be refused");
    assert!(
        matches!(err, MoveFileError::TargetExists(ref path) if path == &target),
        "unexpected error: {err:?}"
    );
    assert_eq!(fs::read(&src).expect("read src"), b"source-payload");
    assert_eq!(fs::read(&target).expect("read target"), b"existing-payload");
}

#[test]
fn copy_file_exclusive_missing_source_does_not_create_target() {
    let dir = TempDir::new("copy-missing");
    let src = dir.path().join("missing.png");
    let target = dir.path().join("target.png");
    let err = copy_file_exclusive(&src, &target).expect_err("missing source must fail");
    assert!(
        matches!(err, MoveFileError::Io { .. }),
        "unexpected error: {err:?}"
    );
    assert!(!target.exists(), "failed copy must not leave a target file");
}

#[test]
fn remove_readonly_tolerant_clears_read_only_source_attribute_and_deletes_it() {
    let dir = TempDir::new("readonly-cleanup");
    let src = dir.path().join("readonly-source.png");
    fs::write(&src, b"payload").expect("write src");
    set_readonly(&src, true);
    assert!(
        fs::metadata(&src)
            .expect("src meta")
            .permissions()
            .readonly()
    );

    remove_readonly_tolerant(&src).expect("read-only source must be cleanup-tolerant");
    assert!(
        !src.exists(),
        "read-only source must be removed after cleanup"
    );
}

#[test]
fn copy_file_to_dir_creates_missing_destination_and_returns_target() {
    let dir = TempDir::new("copy-to-dir");
    let src = dir.path().join("photo.png");
    let dest_dir = dir.path().join("nested").join("dest");
    fs::write(&src, b"payload-bytes").expect("write src");

    let copied = copy_file_to_dir(&src, &dest_dir).expect("copy to dir should succeed");
    assert_eq!(copied, dest_dir.join("photo.png"));
    assert!(
        dest_dir.is_dir(),
        "destination directory must be auto-created"
    );
    assert_eq!(fs::read(&copied).expect("read copied"), b"payload-bytes");
    assert_eq!(fs::read(&src).expect("read src"), b"payload-bytes");
}

#[test]
fn find_sibling_image_folder_walks_natural_order_and_skips_empty_dirs() {
    let dir = TempDir::new("siblings");
    let album_a = dir.path().join("album-2");
    let album_b = dir.path().join("album-10");
    let empty = dir.path().join("album-11");
    fs::create_dir_all(&album_a).expect("create album-2");
    fs::create_dir_all(&album_b).expect("create album-10");
    fs::create_dir_all(&empty).expect("create album-11");
    let current = album_a.join("current.png");
    fs::write(&current, b"png").expect("write current");
    fs::write(album_b.join("other.png"), b"png").expect("write sibling image");

    assert_eq!(
        find_sibling_image_folder(&current, true),
        Some(album_b.clone()),
        "natural sort must walk album-2 -> album-10 and skip the empty album-11"
    );
    assert_eq!(find_sibling_image_folder(&current, false), None);
    let from_b = album_b.join("other.png");
    assert_eq!(find_sibling_image_folder(&from_b, false), Some(album_a));
    assert_eq!(
        find_sibling_image_folder(&from_b, true),
        None,
        "empty sibling directories must be skipped"
    );
}

#[test]
fn move_file_without_overwrite_moves_successfully_and_creates_destination() {
    let dir = TempDir::new("move-success");
    let src_dir = dir.path().join("src");
    let dest_dir = dir.path().join("nested").join("dest");
    fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
    let src = src_dir.join("photo.png");
    fs::write(&src, b"payload-bytes").unwrap_or_else(|err| panic!("write src: {err}"));

    let moved = move_file_without_overwrite(&src, &dest_dir)
        .unwrap_or_else(|err| panic!("move should succeed: {err}"));
    assert_eq!(moved, dest_dir.join("photo.png"));
    assert!(
        !src.exists(),
        "source must disappear after a successful move"
    );
    assert_eq!(
        fs::read(&moved).unwrap_or_else(|err| panic!("read moved: {err}")),
        b"payload-bytes"
    );
    assert!(
        dest_dir.is_dir(),
        "destination directory must be auto-created"
    );
}

#[test]
fn move_file_without_overwrite_refuses_existing_target_and_preserves_source() {
    let dir = TempDir::new("move-exists");
    let src_dir = dir.path().join("src");
    let dest_dir = dir.path().join("dest");
    fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
    fs::create_dir_all(&dest_dir).unwrap_or_else(|err| panic!("create dest dir: {err}"));
    let src = src_dir.join("photo.png");
    let existing = dest_dir.join("photo.png");
    fs::write(&src, b"source-content").unwrap_or_else(|err| panic!("write src: {err}"));
    fs::write(&existing, b"existing-content").unwrap_or_else(|err| panic!("write existing: {err}"));

    let err = match move_file_without_overwrite(&src, &dest_dir) {
        Ok(path) => panic!("expected target-exists error, got {path:?}"),
        Err(err) => err,
    };
    assert!(
        matches!(err, MoveFileError::TargetExists(_)),
        "unexpected error: {err:?}"
    );
    assert!(
        err.to_string().to_lowercase().contains("exists"),
        "error should explain collision: {err}"
    );
    assert!(
        src.exists(),
        "source must be preserved when destination exists"
    );
    assert_eq!(
        fs::read(&src).unwrap_or_else(|err| panic!("read src: {err}")),
        b"source-content"
    );
    assert_eq!(
        fs::read(&existing).unwrap_or_else(|err| panic!("read existing: {err}")),
        b"existing-content"
    );
}

#[test]
fn move_file_without_overwrite_reports_missing_source_as_io_error() {
    let dir = TempDir::new("move-missing");
    let src = dir.path().join("missing.png");
    let dest_dir = dir.path().join("dest");
    let err = match move_file_without_overwrite(&src, &dest_dir) {
        Ok(path) => panic!("expected io error, got {path:?}"),
        Err(err) => err,
    };
    assert!(
        matches!(err, MoveFileError::Io { .. }),
        "unexpected error: {err:?}"
    );
    assert!(!dest_dir.join("missing.png").exists());
}

#[test]
fn concurrent_moves_to_the_same_target_never_overwrite_and_keep_loser_sources() {
    const MOVERS: usize = 8;
    let dir = TempDir::new("move-race");
    let dest_dir = dir.path().join("dest");
    fs::create_dir_all(&dest_dir).unwrap_or_else(|err| panic!("create dest dir: {err}"));
    let mut sources = Vec::new();
    for index in 0..MOVERS {
        let src_dir = dir.path().join(format!("src-{index}"));
        fs::create_dir_all(&src_dir).unwrap_or_else(|err| panic!("create src dir: {err}"));
        let src = src_dir.join("photo.png");
        let payload = format!("payload-{index}");
        fs::write(&src, payload.as_bytes()).unwrap_or_else(|err| panic!("write src: {err}"));
        sources.push((src, payload));
    }
    let barrier = Arc::new(Barrier::new(MOVERS));
    let mut handles = Vec::new();
    for (src, payload) in sources.clone() {
        let dest_dir = dest_dir.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            let result = move_file_without_overwrite(&src, &dest_dir);
            (payload, result)
        }));
    }
    let mut winners = Vec::new();
    let mut loser_count = 0_usize;
    for handle in handles {
        let (payload, result) = handle
            .join()
            .unwrap_or_else(|_| panic!("mover thread panicked"));
        match result {
            Ok(path) => {
                assert_eq!(path, dest_dir.join("photo.png"));
                winners.push(payload);
            }
            Err(MoveFileError::TargetExists(_)) => loser_count += 1,
            Err(other) => panic!("unexpected concurrent move error: {other:?}"),
        }
    }
    assert_eq!(winners.len(), 1, "exactly one concurrent mover must win");
    assert_eq!(loser_count, MOVERS - 1);
    let target = dest_dir.join("photo.png");
    let target_content =
        fs::read_to_string(&target).unwrap_or_else(|err| panic!("read winning target: {err}"));
    assert_eq!(target_content, winners[0]);
    for (src, payload) in sources {
        if payload == winners[0] {
            assert!(!src.exists(), "winner source must be removed");
        } else {
            assert_eq!(
                fs::read_to_string(&src).unwrap_or_else(|err| panic!("read loser source: {err}")),
                payload,
                "loser source must be preserved byte-for-byte"
            );
        }
    }
}
