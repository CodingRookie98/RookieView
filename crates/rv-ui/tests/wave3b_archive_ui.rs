// SPDX-License-Identifier: GPL-3.0-only
//! Wave 3B archive UI contracts: password dialog state machine, archive titles, read-only
//! boundaries, solid scan progress, error action matrix, FTL symmetry, and line guards.

use std::path::PathBuf;
use std::time::Instant;

use rv_core::{
    ArchiveEntryId, ArchiveErrorKind, ArchiveFormat, ArchiveGroupMode, ArchiveLimits,
    ArchivePassword, Command, DocumentList, DocumentRef, ImageError, ImageErrorKind,
    NaturalSortMode, PasswordScope, ViewerSession,
};
use rv_ui::archive_flow::{
    ArchivePasswordDialog, ArchiveUiError, PasswordKey, SolidScanProgress,
    archive_friendly_save_stem, is_archive_read_only, is_password_error_kind,
};
use rv_ui::chrome::archive_status::{
    archive_context_parent_action, archive_context_visible, archive_error_actions,
    format_solid_progress_text, nested_archive_actions, nested_archive_element_id,
    solid_progress_fraction,
};
use rv_ui::chrome::context_menu::{quick_bar_items, quick_bar_items_for_snapshot};
use rv_ui::error_format::format_image_error_kind;
use rv_ui::i18n::Translator;
use rv_ui::title::format_window_title;
use rv_ui::ui_actions::{ShellUiState, UiModalKind};

fn arch_doc(archive: &str, entry: u64, name: &str) -> DocumentRef {
    DocumentRef::ArchiveMember {
        archive_path: PathBuf::from(archive),
        nested_chain: Vec::new(),
        entry_id: ArchiveEntryId(entry),
        raw_name: name.as_bytes().to_vec(),
        display_name: name.to_owned(),
        logical_parent: "chapter".to_owned(),
        archive_format: ArchiveFormat::Zip,
        size_hint: Some(123),
        modified_unix_secs: Some(1_700_000_000),
        is_encrypted: false,
    }
}

#[test]
fn password_dialog_edits_with_rename_editor_masks_and_redacts_debug() {
    let scope = PasswordScope {
        layer_depth: 0,
        header_only: false,
        entry_id: None,
    };
    let mut dialog =
        ArchivePasswordDialog::new(PathBuf::from("secret.cbz"), ArchiveFormat::Zip, scope, None);
    assert_eq!(
        dialog.prompt_state(),
        rv_core::PasswordPromptState::Required
    );
    assert!(!dialog.is_external_rar());
    assert!(!dialog.can_submit(Instant::now()));

    dialog.insert_text("p@ss 123");
    assert_eq!(dialog.masked_segments(), ("••••••••".to_owned(), 8, 8));
    assert!(dialog.can_submit(Instant::now()));
    assert!(!format!("{dialog:?}").contains("p@ss"));
    assert!(format!("{dialog:?}").contains("REDACTED"));

    // Selection / caret / backspace / select-all and paste routing through RenameEditor.
    dialog.on_key(PasswordKey::select_all());
    assert_eq!(dialog.editor.selection(), (0, 8));
    dialog.on_key(PasswordKey::backspace());
    assert!(!dialog.can_submit(Instant::now()));

    dialog.insert_text("abc");
    dialog.on_key(PasswordKey::home());
    dialog.on_key(PasswordKey::delete_forward());
    let password = dialog
        .begin_submit()
        .expect("non-empty input begins submit");
    assert_eq!(password.as_bytes(), b"bc");
    assert!(!dialog.can_submit(Instant::now()));
    assert!(format!("{password:?}").contains("REDACTED"));
}

#[test]
fn password_dialog_handles_backoff_wrong_password_and_cancel() {
    let scope = PasswordScope {
        layer_depth: 1,
        header_only: true,
        entry_id: Some(ArchiveEntryId(3)),
    };
    let mut dialog =
        ArchivePasswordDialog::new(PathBuf::from("加密.rar"), ArchiveFormat::Rar, scope, None);
    assert!(dialog.is_external_rar());
    dialog.insert_text("wrong");
    let _ = dialog.begin_submit().expect("begin submit");
    let now = Instant::now();
    dialog.on_rejected(ArchiveErrorKind::WrongPassword, now);
    assert_eq!(dialog.error_kind(), Some(ArchiveErrorKind::WrongPassword));
    assert_eq!(
        dialog.prompt_state(),
        rv_core::PasswordPromptState::Rejected
    );
    assert!(
        dialog.editor.chars().is_empty(),
        "wrong secret must be cleared"
    );
    assert!(!dialog.can_submit(now));
    assert!(
        !dialog.can_submit(now + std::time::Duration::from_millis(100)),
        "backoff must disable submit"
    );
    dialog.insert_text("right");
    assert!(dialog.can_submit(now + std::time::Duration::from_millis(600)));
    dialog.insert_text("right");
    dialog.clear_error();
    assert_eq!(dialog.error_kind(), None);
    dialog.cancel();
    assert_eq!(
        dialog.prompt_state(),
        rv_core::PasswordPromptState::Cancelled
    );
    assert!(dialog.editor.chars().is_empty());
}

#[test]
fn external_rar_warning_is_only_exposed_for_rar_cbr() {
    let scope = PasswordScope::default();
    for (format, expected) in [
        (ArchiveFormat::Zip, false),
        (ArchiveFormat::SevenZ, false),
        (ArchiveFormat::Tar, false),
        (ArchiveFormat::TarGz, false),
        (ArchiveFormat::Rar, true),
    ] {
        let dialog = ArchivePasswordDialog::new(PathBuf::from("a.bin"), format, scope, None);
        assert_eq!(dialog.is_external_rar(), expected, "{format:?}");
    }
}

#[test]
fn archive_ui_error_action_matrix_is_strict() {
    let cases = [
        (ArchiveErrorKind::PasswordRequired, false, true, false),
        (ArchiveErrorKind::WrongPassword, false, true, false),
        (ArchiveErrorKind::EncryptedHeader, false, true, false),
        (ArchiveErrorKind::NestingLimitExceeded, false, false, true),
        (ArchiveErrorKind::BombOrQuotaExceeded, false, true, true),
        (ArchiveErrorKind::UnsafeEntryPath, false, false, false),
        (ArchiveErrorKind::ExternalToolMissing, true, true, false),
        (ArchiveErrorKind::ExternalToolTooOld, true, true, false),
        (
            ArchiveErrorKind::UnsupportedCompression,
            false,
            false,
            false,
        ),
        (
            ArchiveErrorKind::MultiVolumeUnsupported,
            false,
            false,
            false,
        ),
        (ArchiveErrorKind::Corrupt, false, true, false),
    ];
    for (kind, choose_tool, retry, parent) in cases {
        let err = ArchiveUiError::new(kind);
        assert_eq!(err.can_choose_tool, choose_tool, "choose tool for {kind:?}");
        assert_eq!(err.can_retry, retry, "retry for {kind:?}");
        assert_eq!(err.can_go_parent, parent, "parent for {kind:?}");
        let actions = archive_error_actions(&err);
        assert_eq!(
            actions.contains(&rv_ui::chrome::archive_status::ArchiveErrorAction::ChooseExtractor),
            choose_tool
        );
    }
}

#[test]
fn archive_title_uses_breadcrumb_and_never_leaks_internal_separator() {
    let docs = vec![
        arch_doc("合集.cbz", 1, "001.jpg"),
        arch_doc("合集.cbz", 2, "002.jpg"),
    ];
    let (mut session, _effects) =
        ViewerSession::from_document_list(DocumentList::from_documents(docs, None));
    let title = format_window_title(&session.snapshot(), "0.6.0");
    assert!(title.contains("合集.cbz"), "{title}");
    assert!(title.contains("chapter"), "{title}");
    assert!(title.contains("001.jpg"), "{title}");
    assert!(
        title.contains("[1/2]"),
        "archive position must remain visible: {title}"
    );
    assert!(
        !title.contains("::"),
        "must not expose fake separator: {title}"
    );

    // Deep nested breadcrumb fallback: title_path carries outer › inner › entry.
    let nested = DocumentRef::ArchiveMember {
        archive_path: PathBuf::from("合集.cbz"),
        nested_chain: vec![ArchiveEntryId(9)],
        entry_id: ArchiveEntryId(11),
        raw_name: b"001.jpg".to_vec(),
        display_name: "001.jpg".to_owned(),
        logical_parent: "章节.cb7".to_owned(),
        archive_format: ArchiveFormat::Zip,
        size_hint: None,
        modified_unix_secs: None,
        is_encrypted: false,
    };
    let (mut session2, _) =
        ViewerSession::from_document_list(DocumentList::from_documents(vec![nested], None));
    let nested_title = format_window_title(&session2.snapshot(), "0.6.0");
    assert!(nested_title.contains("合集.cbz"), "{nested_title}");
    assert!(nested_title.contains("章节.cb7"), "{nested_title}");
    assert!(nested_title.contains("001.jpg"), "{nested_title}");
    assert!(nested_title.contains("[1/1]"), "{nested_title}");

    // Disk regression: keep existing ../ behavior.
    let disk_list = DocumentList::from_paths(
        vec![PathBuf::from("album/a.png"), PathBuf::from("album/b.png")],
        Some(1),
    );
    let (disk_session, _) = ViewerSession::from_document_list(disk_list);
    assert_eq!(
        format_window_title(&disk_session.snapshot(), "0.1.0"),
        "album › b.png [2/2] — RookieView 0.1.0"
    );

    // Startup error regression.
    let err_session = ViewerSession::from_startup_error(ImageError::Unsupported("bad".to_owned()));
    assert!(
        format_window_title(&err_session.snapshot(), "0.6.0").starts_with("RookieView error: ")
    );

    // Save stem strips archive separators.
    let save_doc = arch_doc("archive.cbz", 1, "dir/sub/001.jpg");
    let (save_session, _) =
        ViewerSession::from_document_list(DocumentList::from_documents(vec![save_doc], None));
    let snap = save_session.snapshot();
    let stem = archive_friendly_save_stem(&snap).expect("friendly stem");
    assert!(!stem.contains("::"), "{stem}");
    assert!(!stem.contains('/') && !stem.contains('\\'), "{stem}");
    assert_eq!(
        rv_ui::capture::suggest_visible_save_name(&snap),
        format!("{stem}-visible.png")
    );
    let _ = session.dispatch(Command::NavNext);
    let _ = session2.dispatch(Command::NavNext);
}

#[test]
fn archive_read_only_boundary_disables_write_actions_and_preserves_pixels() {
    let docs = vec![arch_doc("book.cbz", 1, "001.jpg")];
    let (session, _) = ViewerSession::from_document_list(DocumentList::from_documents(docs, None));
    let snap = session.snapshot();
    assert!(is_archive_read_only(&snap));
    let state = ShellUiState::default();
    let all = quick_bar_items_for_snapshot(&snap);
    let rename = all
        .iter()
        .find(|item| item.id == "rv-cm-q-rename")
        .expect("rename item");
    assert!(rename.action.is_none(), "rename must be disabled");
    assert!(
        all.iter()
            .any(|i| i.id == "rv-cm-q-copy" && i.action.is_some()),
        "pixel copy must remain enabled"
    );
    assert!(
        all.iter()
            .any(|i| i.id == "rv-cm-q-save" && i.action.is_some()),
        "visible save must remain enabled"
    );
    let _ = state;

    // Disk files keep write actions enabled.
    let disk_list = DocumentList::from_paths(vec![PathBuf::from("album/a.png")], Some(0));
    let (mut disk_session, _) = ViewerSession::from_document_list(disk_list);
    let disk_snap = disk_session.snapshot();
    assert!(!is_archive_read_only(&disk_snap));
    assert_eq!(
        quick_bar_items_for_snapshot(&disk_snap).len(),
        quick_bar_items(disk_snap.document.current_path).len()
    );
    assert!(
        quick_bar_items(disk_snap.document.current_path)
            .iter()
            .find(|item| item.id == "rv-cm-q-rename")
            .is_some_and(|item| item.action.is_some())
    );
    let _ = disk_session.dispatch(Command::NavNext);
}

#[test]
fn solid_progress_supports_known_total_and_indeterminate_without_fake_percent() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let known = SolidScanProgress {
        done: 12,
        total: Some(40),
    };
    let known_text = format_solid_progress_text(&known, &en);
    assert!(known_text.contains("12/40"), "{known_text}");
    assert!(
        !known_text.contains('%'),
        "must not fake percent: {known_text}"
    );
    let known_fraction = solid_progress_fraction(&known).expect("known fraction");
    assert!((known_fraction - 0.3).abs() < 0.001);

    let unknown = SolidScanProgress {
        done: 7,
        total: None,
    };
    let unknown_en = format_solid_progress_text(&unknown, &en);
    let unknown_zh = format_solid_progress_text(&unknown, &zh);
    assert!(unknown_en.contains("7"), "{unknown_en}");
    assert!(!unknown_en.contains('%'), "{unknown_en}");
    assert!(unknown_zh.contains('7'), "{unknown_zh}");
    assert!(solid_progress_fraction(&unknown).is_none());
    assert!(!unknown_en.contains("total"), "{unknown_en}");
}

#[test]
fn ftl_archive_ui_keys_are_bilingual_symmetric() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    let args_ok: &[(&str, fluent_bundle::FluentValue<'_>)] =
        &[("done", "3".into()), ("total", "9".into())];
    for (key, is_args) in [
        ("archive-password-title-unlock", false),
        ("archive-password-title-input", false),
        ("archive-password-label-outer", false),
        ("archive-password-label-inner", false),
        ("archive-password-encrypted-header", false),
        ("archive-password-wrong", false),
        ("archive-password-required", false),
        ("archive-password-hint", false),
        ("archive-password-rar-args-warning", false),
        ("archive-password-submit", false),
        ("archive-solid-scanning-known", true),
        ("archive-solid-scanning-unknown", true),
        ("archive-error-title", false),
        ("archive-error-choose-extractor", false),
        ("archive-error-retry", false),
        ("archive-error-parent", false),
        ("archive-error-cancel", false),
        ("archive-context-nested", false),
        ("archive-settings-extractor-heading", false),
        ("archive-settings-extractor-auto", false),
        ("archive-settings-extractor-current", true),
        ("archive-settings-extractor-choose", false),
        ("archive-settings-extractor-clear", false),
        ("archive-settings-extractor-refresh", false),
        ("archive-settings-extractor-hint", false),
        ("archive-settings-extractor-unavailable", false),
        ("archive-read-only-toast", false),
        ("panel-section-sort-collation", false),
        ("panel-sort-collation-unicode", false),
        ("panel-sort-collation-explorer", false),
        ("panel-section-sort-group-scope", false),
        ("panel-sort-group-folders", false),
        ("panel-sort-group-archives", false),
        ("panel-sort-group-mixed", false),
        ("archive-open-unsupported", false),
    ] {
        let (en_text, zh_text) = if is_args {
            (en.t_args(key, args_ok), zh.t_args(key, args_ok))
        } else {
            (en.t(key), zh.t(key))
        };
        assert!(!en_text.trim().is_empty(), "en empty for {key}");
        assert!(!zh_text.trim().is_empty(), "zh empty for {key}");
        assert!(
            !en_text.starts_with(key),
            "en unresolved key {key}: {en_text}"
        );
        assert!(
            !zh_text.starts_with(key),
            "zh unresolved key {key}: {zh_text}"
        );
        assert_ne!(en_text, zh_text, "zh must differ from en for {key}");
    }
    for kind in [
        ArchiveErrorKind::PasswordRequired,
        ArchiveErrorKind::WrongPassword,
        ArchiveErrorKind::EncryptedHeader,
        ArchiveErrorKind::NestingLimitExceeded,
        ArchiveErrorKind::BombOrQuotaExceeded,
        ArchiveErrorKind::UnsafeEntryPath,
        ArchiveErrorKind::ExternalToolMissing,
        ArchiveErrorKind::ExternalToolTooOld,
        ArchiveErrorKind::UnsupportedCompression,
        ArchiveErrorKind::MultiVolumeUnsupported,
        ArchiveErrorKind::Corrupt,
    ] {
        let en_text = format_image_error_kind(kind.into_image_error_kind(), &en);
        let zh_text = format_image_error_kind(kind.into_image_error_kind(), &zh);
        assert_eq!(
            rv_ui::error_format::format_archive_error_kind(kind, &en),
            en_text
        );
        assert_eq!(
            rv_ui::error_format::format_archive_error_kind(kind, &zh),
            zh_text
        );
        assert!(!en_text.starts_with("error-kind-"));
        assert!(!zh_text.starts_with("error-kind-"));
        assert_ne!(en_text, zh_text);
    }
}

trait IntoImageErrorKind {
    fn into_image_error_kind(self) -> ImageErrorKind;
}

impl IntoImageErrorKind for ArchiveErrorKind {
    fn into_image_error_kind(self) -> ImageErrorKind {
        ImageError::Archive(self, String::new()).kind()
    }
}

#[test]
fn rv_ui_stays_free_of_rv_archive_and_serde_dependencies() {
    let cargo = include_str!("../Cargo.toml");
    assert!(
        !cargo.contains("rv-archive"),
        "rv-ui must not depend on rv-archive"
    );
    assert!(!cargo.contains("serde"), "rv-ui must not depend on serde");
    let lib = include_str!("../src/lib.rs");
    assert!(lib.contains("#![forbid(unsafe_code)]"));
}

#[test]
fn archive_formats_and_sorting_enums_have_ui_panel_keys() {
    let ui = ShellUiState::default();
    assert_eq!(ui.active_modal, UiModalKind::None);
    assert_eq!(NaturalSortMode::default(), NaturalSortMode::ExplorerLogical);
    assert_ne!(NaturalSortMode::Unicode, NaturalSortMode::ExplorerLogical);
    assert_eq!(
        ArchiveGroupMode::default(),
        ArchiveGroupMode::FoldersAndArchivesFirst
    );
    let _ = (ArchiveLimits::default(), ui.archive.passwords.len());
}

#[test]
fn clear_session_secrets_bumps_open_seq_and_clears_navigation_state() {
    use rv_ui::archive_flow::{ArchiveStackFrame, PendingArchiveOpen};
    let mut ui = ShellUiState::default();
    let initial_seq = ui.archive.open_seq;
    ui.archive.archive_path = Some(PathBuf::from("book.cbz"));
    ui.archive.format = Some(ArchiveFormat::Zip);
    ui.archive.nested_chain = vec![rv_core::ArchiveEntryId(1)];
    ui.archive.pending_open = Some(PendingArchiveOpen {
        archive_path: PathBuf::from("next.cbz"),
        format: ArchiveFormat::Zip,
        nested_chain: vec![rv_core::ArchiveEntryId(2)],
    });
    ui.archive.pending_parent_frame = Some(ArchiveStackFrame {
        archive_path: PathBuf::from("book.cbz"),
        format: ArchiveFormat::Zip,
        nested_chain: Vec::new(),
        nested_archives: Vec::new(),
    });
    ui.archive.pending_pop_parent = true;
    ui.archive.open_stack.push(ArchiveStackFrame {
        archive_path: PathBuf::from("book.cbz"),
        format: ArchiveFormat::Zip,
        nested_chain: Vec::new(),
        nested_archives: Vec::new(),
    });
    ui.archive
        .push_password(ArchivePassword::new(b"secret".to_vec()));

    ui.archive.clear_session_secrets();

    assert_eq!(ui.archive.open_seq, initial_seq.wrapping_add(1));
    assert!(ui.archive.archive_path.is_none());
    assert!(ui.archive.format.is_none());
    assert!(ui.archive.nested_chain.is_empty());
    assert!(ui.archive.pending_open.is_none());
    assert!(ui.archive.pending_parent_frame.is_none());
    assert!(!ui.archive.pending_pop_parent);
    assert!(ui.archive.open_stack.is_empty());
    assert!(ui.archive.passwords.is_empty());
}

fn nested_entry(id: u64, name: &str) -> rv_core::ArchiveEntryRef {
    rv_core::ArchiveEntryRef {
        id: ArchiveEntryId(id),
        raw_name: name.as_bytes().to_vec(),
        display_name: name.to_owned(),
        logical_parent: String::new(),
        format: None,
        archive_format: Some(ArchiveFormat::SevenZ),
        size: Some(64),
        modified_unix_secs: None,
        is_encrypted: false,
    }
}

#[test]
fn archive_context_strip_helpers_gate_go_up_and_nested_pills() {
    let mut ui = ShellUiState::default();
    assert!(!archive_context_visible(&ui));
    assert!(archive_context_parent_action(&ui).is_none());
    assert!(nested_archive_actions(&ui).is_empty());

    // Nested archives at the top level: visible with pills, no Go Up.
    ui.archive.archive_path = Some(PathBuf::from("outer.cbz"));
    ui.archive.nested_archives = vec![
        nested_entry(41, "inner_a.cb7"),
        nested_entry(42, "inner_b.cbz"),
    ];
    assert!(archive_context_visible(&ui));
    assert!(archive_context_parent_action(&ui).is_none());
    assert_eq!(
        nested_archive_actions(&ui),
        vec![
            (
                ArchiveEntryId(41),
                rv_ui::ui_actions::UiAction::OpenNestedArchive(ArchiveEntryId(41))
            ),
            (
                ArchiveEntryId(42),
                rv_ui::ui_actions::UiAction::OpenNestedArchive(ArchiveEntryId(42))
            ),
        ]
    );
    assert_ne!(
        nested_archive_element_id(ArchiveEntryId(41)),
        nested_archive_element_id(ArchiveEntryId(42))
    );
    assert_eq!(
        nested_archive_element_id(ArchiveEntryId(41)),
        "rv-cm-ar-nested-41"
    );

    // Inside a nested archive: Go Up is offered even when the layer has no further children.
    ui.archive.nested_archives.clear();
    ui.archive.nested_chain = vec![ArchiveEntryId(41)];
    assert!(archive_context_visible(&ui));
    assert_eq!(
        archive_context_parent_action(&ui),
        Some(rv_ui::ui_actions::UiAction::NavigateArchiveParent)
    );

    // No archive open: strip stays hidden even if stale data remains.
    ui.archive.archive_path = None;
    assert!(!archive_context_visible(&ui));
}

#[test]
fn archive_context_sources_emit_parent_and_nested_archive_actions() {
    let status = include_str!("../src/chrome/archive_status.rs");
    for needle in [
        "UiAction::NavigateArchiveParent",
        "UiAction::OpenNestedArchive",
        "fn render_archive_context_strip(",
        "archive-context-nested",
        "archive-error-parent",
        "archive_context_parent_action",
        "nested_archive_actions",
        "nested_archive_element_id",
        "rv-archive-context-strip",
    ] {
        assert!(
            status.contains(needle),
            "archive_status.rs missing {needle:?}"
        );
    }
    let menu = include_str!("../src/chrome/context_menu.rs");
    for needle in [
        "archive_menu_rows",
        "crate::chrome::archive_status::archive_context_parent_action(ui)",
        "nested_archive_actions",
        "nested_archive_element_id",
        "rv-cm-ar-up",
        ".children(archive_menu_rows(ui, tr, palette, cx))",
    ] {
        assert!(menu.contains(needle), "context_menu.rs missing {needle:?}");
    }
    // The nested actions helper (which builds `UiAction::OpenNestedArchive`) lives in
    // archive_status.rs; the menu routes through it.
    assert!(status.contains("UiAction::OpenNestedArchive(entry.id)"));
}

#[test]
fn password_error_kind_matches_whole_archive_taxonomy() {
    for kind in [
        ArchiveErrorKind::PasswordRequired,
        ArchiveErrorKind::WrongPassword,
        ArchiveErrorKind::EncryptedHeader,
    ] {
        assert!(
            is_password_error_kind(kind),
            "{kind:?} must open the password modal"
        );
    }
    for kind in [
        ArchiveErrorKind::NestingLimitExceeded,
        ArchiveErrorKind::BombOrQuotaExceeded,
        ArchiveErrorKind::UnsafeEntryPath,
        ArchiveErrorKind::ExternalToolMissing,
        ArchiveErrorKind::ExternalToolTooOld,
        ArchiveErrorKind::UnsupportedCompression,
        ArchiveErrorKind::MultiVolumeUnsupported,
        ArchiveErrorKind::Corrupt,
    ] {
        assert!(
            !is_password_error_kind(kind),
            "{kind:?} must use the guided error panel"
        );
    }
}

#[test]
fn startup_archive_pipeline_and_wrong_password_feedback_are_wired() {
    // Wrong-password feedback: a dialog created for WrongPassword must start rejected with
    // backoff, while PasswordRequired/EncryptedHeader stay fresh.
    let scope = PasswordScope::default();
    let empty =
        ArchivePasswordDialog::new(PathBuf::from("book.cbz"), ArchiveFormat::Zip, scope, None);
    assert!(
        !empty.can_submit(Instant::now()),
        "empty input cannot submit"
    );
    let mut fresh =
        ArchivePasswordDialog::new(PathBuf::from("book.cbz"), ArchiveFormat::Zip, scope, None);
    assert_eq!(fresh.error_kind(), None);
    fresh.insert_text("secret");
    assert!(
        fresh.can_submit(Instant::now()),
        "a fresh dialog has no backoff or error"
    );
    let now = Instant::now();
    let mut rejected =
        ArchivePasswordDialog::new(PathBuf::from("book.cbz"), ArchiveFormat::Zip, scope, None);
    rejected.on_rejected(ArchiveErrorKind::WrongPassword, now);
    assert_eq!(rejected.error_kind(), Some(ArchiveErrorKind::WrongPassword));
    rejected.insert_text("secret");
    assert!(
        !rejected.can_submit(now),
        "backoff must block immediate submit"
    );
    assert!(rejected.can_submit(now + std::time::Duration::from_millis(600)));
    assert!(fresh.can_submit(now + std::time::Duration::from_millis(600)));

    // Modal source contract: only the WrongPassword branch calls on_rejected on the new dialog.
    let modal = include_str!("../src/shell_archive_modal.rs");
    for needle in [
        "if kind == ArchiveErrorKind::WrongPassword {",
        "dialog.on_rejected(kind, Instant::now());",
        "header_only: kind == ArchiveErrorKind::EncryptedHeader,",
        "fn show_archive_password_dialog(",
        "pub(super) fn fail_archive_open(",
    ] {
        assert!(
            modal.contains(needle),
            "shell_archive_modal.rs missing {needle:?}"
        );
    }
    let modal_body = modal
        .split("pub(super) fn show_archive_password_dialog(")
        .nth(1)
        .expect("show_archive_password_dialog body");
    let guard_pos = modal_body
        .find("if kind == ArchiveErrorKind::WrongPassword {")
        .expect("wrong-password guard");
    let rejected_pos = modal_body
        .find("dialog.on_rejected(kind, Instant::now());")
        .expect("on_rejected call");
    assert!(guard_pos < rejected_pos);
    assert_eq!(
        modal_body.matches("on_rejected(").count(),
        1,
        "only the WrongPassword branch may mark the fresh dialog as rejected"
    );

    // Startup pipeline contract: main.rs defers the shell archive open; the shell exposes the
    // guided runtime entry point and keeps the guided error/keyboard paths.
    let main_src = include_str!("../../rv-app/src/main.rs");
    assert!(
        main_src.contains("shell.open_startup_archive(archive_path, archive_format, window, cx);")
    );
    assert!(main_src.contains("fn startup_archive_target("));
    let runtime = include_str!("../src/shell_decode_runtime.rs");
    for needle in [
        "pub fn open_startup_archive(",
        "self.open_archive_path(path, format, Vec::new(), Some(window), cx);",
    ] {
        assert!(
            runtime.contains(needle),
            "shell_decode_runtime.rs missing {needle:?}"
        );
    }
    let archive = include_str!("../src/shell_archive.rs");
    for needle in [
        "self.fail_archive_open(path, format, kind);",
        "archive_kind_for_error(&err)",
        "fn finish_archive_open(",
        "fn reconcile_archive_decode_failure(",
    ] {
        assert!(
            archive.contains(needle),
            "shell_archive.rs missing {needle:?}"
        );
    }
    let status = include_str!("../src/chrome/archive_status.rs");
    assert!(status.contains("render_archive_error_panel"));
    assert!(status.contains("archive_error_actions"));
}

#[test]
fn archive_member_documents_carry_outer_container_format_not_inner_listing_format() {
    // Regression (CUA-03b): `DocumentRef::ArchiveMember.archive_path` is the outer host
    // container, so its `archive_format` must be the outer format passed to
    // `list_archive_for_ui`. `listing.format` is the last listed layer (inner archive);
    // storing it sent `SevenZ` for a ZIP -> 7Z chain into `read_entry_bytes`, which opens
    // the outer ZIP with the 7z backend and fails with `7z header marker is truncated`.
    let modal = include_str!("../src/shell_archive_modal.rs");
    assert!(
        modal.contains("archive_format: format,"),
        "UI archive members must use the outer container format"
    );
    assert!(
        !modal.contains("archive_format: listing.format"),
        "listing.format is the inner layer and must never seed a document's outer format"
    );
    let app_service = include_str!("../../rv-app/src/archive_service.rs");
    assert!(
        app_service.contains("archive_format: format,"),
        "ArchiveService archive members must use the outer container format"
    );
    assert!(
        !app_service.contains("archive_format: listing.format"),
        "ArchiveService must not seed documents with the inner listing format"
    );
}

#[test]
fn sort_menu_label_is_localized_as_sort_in_both_locales() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    assert_eq!(en.t("menu-group"), "Sort");
    assert_eq!(zh.t("menu-group"), "排序");
}
