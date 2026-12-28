// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.1 BL-079 rename robustness contract tests: reserved names, extension-change warning,
//! non-blocking dialog confirmation, and localized warning wiring.

use std::path::PathBuf;

use rv_core::RenameFilenameError;
use rv_ui::i18n::Translator;
use rv_ui::rename_flow::{
    RenameDialog, RenameKeyOutcome, apply_rename_key, rename_extension_changed,
};

fn open_dialog(path: &str) -> RenameDialog {
    match RenameDialog::new(PathBuf::from(path), Vec::new()) {
        Some(dialog) => dialog,
        None => panic!("expected RenameDialog for {path}"),
    }
}

#[test]
fn rename_extension_changed_detects_real_changes_and_ignores_case_only_extension_edits() {
    for (original, proposed) in [
        ("photo.jpg", "photo.jpg"),
        ("photo.jpg", "renamed.jpg"),
        ("photo.jpg", "Photo.JPG"),
        ("photo.JPG", "photo.jpg"),
        ("archive.tar.gz", "renamed.tar.gz"),
        ("archive.tar.gz", "archive.tar.GZ"),
        ("photo", "renamed"),
        (".hidden", ".other"),
        ("图像.jpg", "新图像.JPG"),
    ] {
        assert!(
            !rename_extension_changed(original, proposed),
            "expected no extension change for {original:?} -> {proposed:?}"
        );
    }

    for (original, proposed) in [
        ("photo.jpg", "photo.png"),
        ("photo.jpg", "photo.jpeg"),
        ("photo.JPG", "photo.PNG"),
        ("photo.jpg", "photo"),
        ("photo", "photo.png"),
        ("archive.tar.gz", "archive.tar.png"),
        (".hidden", ".hidden.png"),
        (".hidden.png", ".hidden"),
        ("图像.jpg", "新图像.webp"),
    ] {
        assert!(
            rename_extension_changed(original, proposed),
            "expected extension change for {original:?} -> {proposed:?}"
        );
    }
}

#[test]
fn rename_dialog_extension_change_warns_without_blocking_confirm() {
    let mut dialog = open_dialog("album/photo.jpg");
    assert!(!dialog.extension_changed());
    assert!(!dialog.can_confirm());

    // Replacing only the pre-selected stem keeps the extension unchanged.
    assert_eq!(
        apply_rename_key(&mut dialog, "a", false, false, false, Some("sunset"), None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "sunset.jpg");
    assert!(dialog.is_valid());
    assert!(dialog.can_confirm());
    assert!(!dialog.extension_changed());

    // Select all and replace with a different extension: valid and confirmable, but flagged.
    assert_eq!(
        apply_rename_key(&mut dialog, "a", true, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(
        apply_rename_key(
            &mut dialog,
            "v",
            true,
            false,
            false,
            None,
            Some("sunset.png")
        ),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.new_name(), "sunset.png");
    assert_eq!(dialog.validation(), Ok(()));
    assert!(dialog.is_valid());
    assert!(
        dialog.can_confirm(),
        "extension change warning must remain non-blocking"
    );
    assert!(dialog.extension_changed());

    // Case-only extension change clears the warning while remaining confirmable.
    assert_eq!(
        apply_rename_key(&mut dialog, "a", true, false, false, None, None),
        RenameKeyOutcome::Edited
    );
    assert_eq!(
        apply_rename_key(
            &mut dialog,
            "v",
            true,
            false,
            false,
            None,
            Some("Photo.JPG")
        ),
        RenameKeyOutcome::Edited
    );
    assert_eq!(dialog.validation(), Ok(()));
    assert!(dialog.can_confirm());
    assert!(!dialog.extension_changed());
}

#[test]
fn rename_dialog_blocks_extended_windows_reserved_device_names() {
    let mut dialog = open_dialog("album/photo.jpg");
    for reserved in [
        "CONIN$",
        "conin$.png",
        "CONOUT$",
        "ConOut$ .png",
        "COM\u{00B9}",
        "com\u{00B2}.png",
        "COM\u{00B3} .jpg",
        "LPT\u{00B9}.png",
        "lpt\u{00B2}",
        "LPT\u{00B3}.webp",
    ] {
        let _ = apply_rename_key(&mut dialog, "a", true, false, false, None, None);
        let _ = apply_rename_key(&mut dialog, "v", true, false, false, None, Some(reserved));
        assert_eq!(
            dialog.validation(),
            Err(RenameFilenameError::ReservedDeviceName),
            "expected reserved device error for {reserved:?}"
        );
        assert!(!dialog.is_valid());
        assert!(!dialog.can_confirm());
    }
}

#[test]
fn rename_dialog_extension_warning_is_localized_and_wired_in_modal() {
    for locale in ["en", "zh-CN"] {
        let tr = Translator::new(locale);
        let msg = tr.t("rename-dialog-extension-warning");
        assert!(
            !msg.is_empty() && msg != "rename-dialog-extension-warning",
            "missing localized rename-dialog-extension-warning in {locale}: {msg:?}"
        );
        assert!(
            !msg.contains('\u{2068}') && !msg.contains('\u{2069}'),
            "BiDi isolate leaked in {locale}: {msg:?}"
        );
    }

    let modal_src = include_str!("../src/dialogs/rename.rs");
    for needle in [
        "rename_extension_changed",
        "rename-dialog-extension-warning",
        "rv-rename-ext-warning",
        "dialog.validation().is_ok()",
        "dialog.can_confirm()",
    ] {
        assert!(
            modal_src.contains(needle),
            "dialogs/rename.rs missing expected BL-079 wiring {needle:?}"
        );
    }
}
