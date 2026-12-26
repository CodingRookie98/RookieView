// SPDX-License-Identifier: GPL-3.0-only
//! v0.1.3 contracts for delete mode settings, confirmation policy, and commands.

use std::path::PathBuf;

use rv_core::{
    AppConfig, Command, DeleteMode, DocumentList, Effect, ViewerSession, effective_delete_mode,
    requires_delete_confirmation,
};

#[test]
fn delete_defaults_are_recycle_bin_with_confirmation_enabled() {
    assert_eq!(DeleteMode::default(), DeleteMode::RecycleBin);
    let cfg = AppConfig::default();
    assert_eq!(cfg.delete_mode, DeleteMode::RecycleBin);
    assert!(cfg.confirm_delete_to_trash);
}

#[test]
fn effective_mode_and_confirmation_policy_cover_overrides() {
    assert_eq!(
        effective_delete_mode(DeleteMode::RecycleBin, false),
        DeleteMode::RecycleBin
    );
    assert_eq!(
        effective_delete_mode(DeleteMode::RecycleBin, true),
        DeleteMode::Permanent
    );
    assert_eq!(
        effective_delete_mode(DeleteMode::Permanent, false),
        DeleteMode::Permanent
    );
    assert!(requires_delete_confirmation(DeleteMode::Permanent, false));
    assert!(requires_delete_confirmation(DeleteMode::Permanent, true));
    assert!(requires_delete_confirmation(DeleteMode::RecycleBin, true));
    assert!(!requires_delete_confirmation(DeleteMode::RecycleBin, false));
}

#[test]
fn delete_current_emits_effect_for_current_primary_in_single_and_dual_modes() {
    let files = vec![
        PathBuf::from("a.png"),
        PathBuf::from("b.png"),
        PathBuf::from("c.png"),
    ];
    let cfg = AppConfig::default();
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(files.clone(), Some(1)),
        cfg,
    );
    assert_eq!(
        session.dispatch(Command::DeleteCurrent {
            permanent_override: false
        }),
        vec![Effect::DeleteCurrent {
            path: files[1].clone(),
            mode: DeleteMode::RecycleBin,
        }]
    );
    assert_eq!(
        session.dispatch(Command::DeleteCurrent {
            permanent_override: true
        }),
        vec![Effect::DeleteCurrent {
            path: files[1].clone(),
            mode: DeleteMode::Permanent,
        }]
    );

    let dual = rv_core::ReadingMode::DualLtr {
        cover_separate: false,
    };
    session.dispatch(Command::SetReadingMode(dual));
    let primary = session.snapshot().document.current_path.map(PathBuf::from);
    assert_eq!(primary, Some(files[0].clone()));
    assert_eq!(
        session.dispatch(Command::DeleteCurrent {
            permanent_override: false
        }),
        vec![Effect::DeleteCurrent {
            path: files[0].clone(),
            mode: DeleteMode::RecycleBin,
        }]
    );
}

#[test]
fn delete_current_is_a_no_op_without_an_open_image() {
    let mut empty = ViewerSession::with_config(AppConfig::default());
    assert!(
        empty
            .dispatch(Command::DeleteCurrent {
                permanent_override: false
            })
            .is_empty()
    );
    assert!(
        empty
            .dispatch(Command::DeleteCurrent {
                permanent_override: true
            })
            .is_empty()
    );

    let (mut folder, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(Vec::new(), None),
        AppConfig::default(),
    );
    assert!(
        folder
            .dispatch(Command::DeleteCurrent {
                permanent_override: false
            })
            .is_empty()
    );
}

#[test]
fn config_setters_persist_and_change_effective_delete_behavior() {
    let files = vec![PathBuf::from("a.png"), PathBuf::from("b.png")];
    let (mut session, _) = ViewerSession::from_document_list_with_config(
        DocumentList::from_paths(files.clone(), Some(0)),
        AppConfig::default(),
    );
    assert_eq!(
        session.dispatch(Command::SetDeleteMode(DeleteMode::Permanent)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(session.snapshot().config.delete_mode, DeleteMode::Permanent);
    assert_eq!(
        session.dispatch(Command::DeleteCurrent {
            permanent_override: false
        }),
        vec![Effect::DeleteCurrent {
            path: files[0].clone(),
            mode: DeleteMode::Permanent,
        }]
    );
    assert_eq!(
        session.dispatch(Command::SetDeleteMode(DeleteMode::RecycleBin)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.dispatch(Command::SetConfirmDeleteToTrash(false)),
        vec![Effect::PersistConfig]
    );
    assert!(!session.snapshot().config.confirm_delete_to_trash);
    assert!(!session.config().confirm_delete_to_trash);
}
