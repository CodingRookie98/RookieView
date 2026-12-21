// SPDX-License-Identifier: GPL-3.0-only
//! v0.1.3 delete confirmation flow, key mapping, and TrashUnsupported contracts.

use std::path::PathBuf;

use fluent_bundle::FluentValue;
use rv_core::{AppConfig, Command, DeleteFileError, DeleteMode, EscAction, InputProfile};
use rv_ui::InputAction;
use rv_ui::InputRouter;
use rv_ui::delete_flow::{
    DeleteDialog, DeleteOutcome, DeletePlan, DeleteTarget, cancel_delete_dialog,
    classify_delete_result, confirm_delete_dialog, open_delete_dialog,
    open_trash_unsupported_dialog, plan_delete_command, plan_delete_target, toggle_dont_ask_again,
};
use rv_ui::i18n::Translator;
use rv_ui::ui_actions::{ShellUiState, UiModalKind};

fn path() -> PathBuf {
    PathBuf::from("photos/cover.png")
}

fn target(path: PathBuf, mode: DeleteMode) -> DeleteTarget {
    DeleteTarget::detached(path, mode)
}

#[test]
fn delete_and_shift_delete_are_shared_bindings_and_backspace_is_unbound() {
    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let router = InputRouter::new(profile, EscAction::ExitApp);
        assert_eq!(
            router.map_key("delete", false, false, false, false),
            Some(InputAction::Single(Command::DeleteCurrent {
                permanent_override: false
            }))
        );
        assert_eq!(
            router.map_key("Delete", false, false, true, false),
            Some(InputAction::Single(Command::DeleteCurrent {
                permanent_override: true
            }))
        );
        for (ctrl, alt, shift) in [
            (true, false, false),
            (false, true, false),
            (true, false, true),
        ] {
            assert_eq!(
                router.map_key("delete", ctrl, alt, shift, false),
                None,
                "unexpected modified Delete binding ctrl={ctrl} alt={alt} shift={shift}"
            );
        }
        assert_eq!(
            router.map_key("backspace", false, false, false, false),
            None,
            "Backspace must not be bound to delete"
        );
        assert_eq!(router.map_key("backspace", false, false, true, false), None);
    }
}

#[test]
fn delete_request_follows_config_override_and_confirmation_policy() {
    let ui = ShellUiState::default();
    let path = path();
    let defaults = AppConfig::default();
    assert_eq!(defaults.delete_mode, DeleteMode::RecycleBin);
    assert!(defaults.confirm_delete_to_trash);

    assert_eq!(
        plan_delete_command(&ui, Some(&path), &defaults, false),
        DeletePlan::Open(DeleteDialog::Confirm {
            target: target(path.clone(), DeleteMode::RecycleBin),
            dont_ask_again: false,
        })
    );
    assert_eq!(
        plan_delete_command(&ui, Some(&path), &defaults, true),
        DeletePlan::Open(DeleteDialog::Confirm {
            target: target(path.clone(), DeleteMode::Permanent),
            dont_ask_again: false,
        })
    );

    let no_trash_confirm = AppConfig {
        confirm_delete_to_trash: false,
        ..defaults.clone()
    };
    assert_eq!(
        plan_delete_command(&ui, Some(&path), &no_trash_confirm, false),
        DeletePlan::Execute(target(path.clone(), DeleteMode::RecycleBin))
    );
    assert_eq!(
        plan_delete_command(&ui, Some(&path), &no_trash_confirm, true),
        DeletePlan::Open(DeleteDialog::Confirm {
            target: target(path.clone(), DeleteMode::Permanent),
            dont_ask_again: false,
        })
    );

    let permanent = AppConfig {
        delete_mode: DeleteMode::Permanent,
        confirm_delete_to_trash: false,
        ..defaults
    };
    assert_eq!(
        plan_delete_command(&ui, Some(&path), &permanent, false),
        DeletePlan::Open(DeleteDialog::Confirm {
            target: target(path.clone(), DeleteMode::Permanent),
            dont_ask_again: false,
        })
    );
    assert_eq!(
        plan_delete_target(&ui, target(path.clone(), DeleteMode::RecycleBin), false),
        DeletePlan::Execute(target(path, DeleteMode::RecycleBin))
    );
}

#[test]
fn open_modal_or_missing_current_image_ignores_delete_requests() {
    let config = AppConfig::default();
    let path = path();
    for modal in [
        UiModalKind::FileNavigator,
        UiModalKind::About,
        UiModalKind::Settings,
        UiModalKind::Update,
        UiModalKind::WhatsNew,
        UiModalKind::DeleteConfirm,
    ] {
        let ui = ShellUiState {
            active_modal: modal,
            ..ShellUiState::default()
        };
        assert_eq!(
            plan_delete_command(&ui, Some(&path), &config, false),
            DeletePlan::Ignore,
            "{modal:?}"
        );
        assert_eq!(
            plan_delete_target(&ui, target(path.clone(), DeleteMode::RecycleBin), true),
            DeletePlan::Ignore,
            "{modal:?}"
        );
    }
    let ui = ShellUiState::default();
    assert_eq!(
        plan_delete_command(&ui, None, &config, false),
        DeletePlan::Ignore
    );
    assert_eq!(
        plan_delete_target(&ui, target(PathBuf::new(), DeleteMode::RecycleBin), true),
        DeletePlan::Ignore
    );
}

#[test]
fn recycle_bin_confirm_dialog_toggles_dont_ask_and_persists_disable_flag() {
    let mut ui = ShellUiState::default();
    let path = path();
    let expected = target(path, DeleteMode::RecycleBin);
    let dialog = DeleteDialog::Confirm {
        target: expected.clone(),
        dont_ask_again: false,
    };
    assert!(open_delete_dialog(&mut ui, dialog));
    assert_eq!(ui.active_modal, UiModalKind::DeleteConfirm);
    let Some(current) = ui.delete_dialog.as_ref() else {
        panic!("dialog state missing");
    };
    assert!(current.allows_dont_ask());
    assert!(!current.dont_ask_again());

    assert!(toggle_dont_ask_again(&mut ui));
    let Some(current) = ui.delete_dialog.as_ref() else {
        panic!("dialog state missing");
    };
    assert!(current.dont_ask_again());
    assert!(toggle_dont_ask_again(&mut ui));
    assert_eq!(
        ui.delete_dialog.as_ref().map(DeleteDialog::dont_ask_again),
        Some(false)
    );
    assert!(toggle_dont_ask_again(&mut ui));

    let confirmed = confirm_delete_dialog(&mut ui).expect("confirmed");
    assert_eq!(confirmed.target, expected);
    assert!(
        confirmed.disable_trash_confirmation,
        "checked 'don't ask again' must disable future trash confirmations"
    );
    assert_eq!(ui.active_modal, UiModalKind::None);
    assert!(ui.delete_dialog.is_none());
    assert!(confirm_delete_dialog(&mut ui).is_none());
}

#[test]
fn permanent_confirm_has_no_dont_ask_checkbox_and_cancel_changes_nothing() {
    let mut ui = ShellUiState::default();
    let path = path();
    assert!(open_delete_dialog(
        &mut ui,
        DeleteDialog::Confirm {
            target: target(path.clone(), DeleteMode::Permanent),
            dont_ask_again: false,
        }
    ));
    let (allows_dont_ask, dont_ask) = {
        let dialog = ui.delete_dialog.as_ref().expect("dialog");
        (dialog.allows_dont_ask(), dialog.dont_ask_again())
    };
    assert!(!allows_dont_ask);
    assert!(!dont_ask);
    assert!(!toggle_dont_ask_again(&mut ui));
    assert_eq!(
        ui.delete_dialog.as_ref().map(DeleteDialog::dont_ask_again),
        Some(false)
    );

    assert!(cancel_delete_dialog(&mut ui));
    assert_eq!(ui.active_modal, UiModalKind::None);
    assert!(ui.delete_dialog.is_none());
    assert!(confirm_delete_dialog(&mut ui).is_none());
    assert!(!cancel_delete_dialog(&mut ui));

    assert!(open_delete_dialog(
        &mut ui,
        DeleteDialog::Confirm {
            target: target(path.clone(), DeleteMode::Permanent),
            dont_ask_again: false,
        }
    ));
    let confirmed = confirm_delete_dialog(&mut ui).expect("confirmed");
    assert_eq!(confirmed.target, target(path, DeleteMode::Permanent));
    assert!(!confirmed.disable_trash_confirmation);
}

#[test]
fn trash_unsupported_dialog_confirms_one_step_permanent_delete_without_nesting() {
    let mut ui = ShellUiState::default();
    let path = path();
    let original = DeleteTarget {
        path: path.clone(),
        mode: DeleteMode::RecycleBin,
        ordered_files: vec![path.clone(), PathBuf::from("photos/next.png")],
        current_index: 0,
        source_dir: PathBuf::from("photos"),
        linked_companions: Vec::new(),
    };
    assert!(open_trash_unsupported_dialog(
        &mut ui,
        original.clone(),
        "the Recycle Bin is not available on this location".to_owned(),
    ));
    assert_eq!(ui.active_modal, UiModalKind::DeleteConfirm);
    let Some(dialog) = ui.delete_dialog.as_ref() else {
        panic!("dialog missing");
    };
    assert!(matches!(dialog, DeleteDialog::TrashUnsupported { .. }));
    assert!(!dialog.allows_dont_ask());
    assert_eq!(dialog.mode(), DeleteMode::Permanent);
    assert!(!toggle_dont_ask_again(&mut ui));

    let confirmed = confirm_delete_dialog(&mut ui).expect("one-step permanent confirmation");
    assert_eq!(confirmed.target.path, path);
    assert_eq!(confirmed.target.mode, DeleteMode::Permanent);
    assert_eq!(
        confirmed.target.ordered_files, original.ordered_files,
        "list snapshot must survive the TrashUnsupported fallback question"
    );
    assert_eq!(confirmed.target.current_index, original.current_index);
    assert_eq!(confirmed.target.source_dir, original.source_dir);
    assert!(!confirmed.disable_trash_confirmation);
    assert_eq!(ui.active_modal, UiModalKind::None);
    assert!(ui.delete_dialog.is_none());

    // A TrashUnsupported choice dialog cannot interrupt another open modal.
    let mut busy = ShellUiState {
        active_modal: UiModalKind::Settings,
        ..ShellUiState::default()
    };
    assert!(!open_trash_unsupported_dialog(
        &mut busy,
        original,
        "reason".to_owned()
    ));
    assert_eq!(busy.active_modal, UiModalKind::Settings);
    assert!(busy.delete_dialog.is_none());
}

#[test]
fn confirmed_target_keeps_captured_list_context_until_user_accepts() {
    let mut ui = ShellUiState::default();
    let a = PathBuf::from("photos/a.png");
    let b = PathBuf::from("photos/b.png");
    let c = PathBuf::from("photos/c.png");
    let captured = DeleteTarget {
        path: a.clone(),
        mode: DeleteMode::RecycleBin,
        ordered_files: vec![a, b, c],
        current_index: 0,
        source_dir: PathBuf::from("photos"),
        linked_companions: Vec::new(),
    };
    let DeletePlan::Open(dialog) = plan_delete_target(&ui, captured.clone(), true) else {
        panic!("expected confirmation dialog");
    };
    assert!(open_delete_dialog(&mut ui, dialog));
    let confirmed = confirm_delete_dialog(&mut ui).expect("confirmed");
    assert_eq!(
        confirmed.target, captured,
        "confirmation must execute the list/index snapshot captured at request time"
    );
    assert!(!confirmed.disable_trash_confirmation);
}

#[test]
fn delete_results_keep_trash_failures_explicit_and_never_auto_downgrade() {
    let path = path();
    let unsupported = classify_delete_result(
        path.clone(),
        DeleteMode::RecycleBin,
        Err(DeleteFileError::TrashUnsupported {
            reason: "drive has no Recycle Bin".to_owned(),
        }),
    );
    assert_eq!(
        unsupported,
        DeleteOutcome::TrashUnsupported {
            path: path.clone(),
            reason: "drive has no Recycle Bin".to_owned(),
        }
    );
    assert!(!matches!(unsupported, DeleteOutcome::Success { .. }));

    let failed = classify_delete_result(
        path.clone(),
        DeleteMode::Permanent,
        Err(DeleteFileError::Io {
            kind: std::io::ErrorKind::PermissionDenied,
            message: "access denied".to_owned(),
        }),
    );
    assert_eq!(
        failed,
        DeleteOutcome::Failed {
            path: path.clone(),
            mode: DeleteMode::Permanent,
            message: "access denied".to_owned(),
        }
    );
    assert_eq!(
        classify_delete_result(path.clone(), DeleteMode::Permanent, Ok(())),
        DeleteOutcome::Success {
            path,
            mode: DeleteMode::Permanent,
        }
    );
}

#[test]
fn delete_ftl_keys_resolve_with_interpolation_in_en_and_zh_cn() {
    let keys = [
        "ctx-delete",
        "delete-dialog-title-trash",
        "delete-dialog-title-permanent",
        "delete-dialog-message-trash",
        "delete-dialog-message-permanent",
        "delete-dialog-dont-ask",
        "delete-dialog-confirm-trash",
        "delete-dialog-confirm-permanent",
        "delete-dialog-trash-unsupported-title",
        "delete-dialog-trash-unsupported-message",
        "delete-moved-to-trash-toast",
        "delete-permanently-toast",
        "settings-delete-mode-label",
        "settings-delete-mode-recycle",
        "settings-delete-mode-permanent",
        "settings-confirm-delete-to-trash",
        "settings-confirm-delete-permanent-note",
    ];
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        for key in keys {
            let value = tr.t(key);
            assert_ne!(value, key, "unresolved {key} in {code}");
            assert!(!value.trim().is_empty(), "empty {key} in {code}");
        }
        let file_line = tr.t_args(
            "delete-dialog-file-line",
            &[("name", FluentValue::from("cover.png"))],
        );
        assert!(file_line.contains("cover.png"), "{file_line}");
        let failed = tr.t_args(
            "delete-failed-toast",
            &[("error", FluentValue::from("access denied"))],
        );
        assert!(failed.contains("access denied"), "{failed}");
    }
}
