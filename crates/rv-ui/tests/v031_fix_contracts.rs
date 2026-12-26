// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.1 fix contracts: BL-070 lazy modal deferred parent forwarding and immediate
//! FileNavigator teardown, plus BL-073 generation-guarded transient OSD auto-dismiss.
//!
//! GPUI windows cannot open in this headless suite, so these tests pin the exact wiring
//! that prevents nested `EntityMap` leases together with the pure timer state machine.

const MODAL_CONTROLS: &str = include_str!("../src/dialogs/modal_controls.rs");
const FILE_NAV_VIEW: &str = include_str!("../src/dialogs/file_navigator_view.rs");
const FILE_NAV_CHROME: &str = include_str!("../src/dialogs/file_navigator_chrome.rs");
const FILE_NAV_STRIP: &str = include_str!("../src/dialogs/file_navigator_strip.rs");
const SETTINGS_VIEW: &str = include_str!("../src/dialogs/settings_view.rs");
const META_INFO_VIEW: &str = include_str!("../src/dialogs/meta_info_view.rs");
const UPDATE_VIEW: &str = include_str!("../src/dialogs/update_view.rs");
const SHELL: &str = include_str!("../src/shell.rs");
const SHELL_ACTIONS: &str = include_str!("../src/shell_actions.rs");
const SHELL_MODALS: &str = include_str!("../src/shell_modals.rs");
const SHELL_THUMBNAILS: &str = include_str!("../src/shell_thumbnails.rs");
const UI_ACTIONS: &str = include_str!("../src/ui_actions.rs");

/// Slice the brace-balanced code block that starts at `marker`.
fn code_block<'a>(source: &'a str, marker: &str) -> &'a str {
    let start = source
        .find(marker)
        .unwrap_or_else(|| panic!("missing source marker: {marker}"));
    let rest = &source[start..];
    let bytes = rest.as_bytes();
    let mut idx = 0_usize;
    let mut depth = 0_i32;
    let mut started = false;
    while idx < bytes.len() {
        match bytes[idx] {
            b'/' if idx + 1 < bytes.len() && bytes[idx + 1] == b'/' => {
                while idx < bytes.len() && bytes[idx] != b'\n' {
                    idx += 1;
                }
            }
            b'/' if idx + 1 < bytes.len() && bytes[idx + 1] == b'*' => {
                idx += 2;
                while idx + 1 < bytes.len() && !(bytes[idx] == b'*' && bytes[idx + 1] == b'/') {
                    idx += 1;
                }
                idx += 2;
            }
            b'"' => {
                idx += 1;
                while idx < bytes.len() {
                    if bytes[idx] == b'\\' {
                        idx += 2;
                        continue;
                    }
                    if bytes[idx] == b'"' {
                        idx += 1;
                        break;
                    }
                    idx += 1;
                }
            }
            b'\'' => {
                let escaped_char =
                    bytes.get(idx + 1) == Some(&b'\\') && bytes.get(idx + 3) == Some(&b'\'');
                if escaped_char {
                    idx += 4;
                } else if bytes.get(idx + 2) == Some(&b'\'') {
                    idx += 3;
                } else {
                    idx += 1;
                }
            }
            b'{' => {
                depth += 1;
                started = true;
                idx += 1;
            }
            b'}' => {
                depth -= 1;
                idx += 1;
                if started && depth == 0 {
                    return &rest[..idx];
                }
            }
            _ => idx += 1,
        }
    }
    panic!("unbalanced braces for marker: {marker}");
}

fn assert_contains_all(block: &str, name: &str, needles: &[&str]) {
    for needle in needles {
        assert!(
            block.contains(needle),
            "{name} must contain {needle:?}:\n{block}"
        );
    }
}

#[test]
fn lazy_child_modals_forward_parent_actions_through_deferred_helper() {
    let helper = code_block(MODAL_CONTROLS, "pub(crate) fn forward_action_to_parent(");
    assert_contains_all(
        helper,
        "forward_action_to_parent",
        &[
            "parent: WeakEntity<ViewerShell>",
            "action: UiAction",
            "window: &Window",
            "cx: &mut App",
            "window.defer(cx, move |window, cx| {",
            "if let Some(parent) = parent.upgrade() {",
            "parent.update(cx, |shell, parent_cx| {",
            "shell.handle_ui_action(action, window, parent_cx);",
        ],
    );
    let defer_at = helper.find("window.defer").expect("defer call");
    let update_at = helper.find("parent.update").expect("parent update");
    assert!(
        defer_at < update_at,
        "parent dispatch must be queued inside window.defer so the child lease is released first"
    );

    for (name, source, marker) in [
        (
            "FileNavigatorView",
            FILE_NAV_VIEW,
            "impl DialogActionHost for FileNavigatorView",
        ),
        (
            "SettingsModalView",
            SETTINGS_VIEW,
            "impl DialogActionHost for SettingsModalView",
        ),
        (
            "MetaInfoModalView",
            META_INFO_VIEW,
            "impl DialogActionHost for MetaInfoModalView",
        ),
        (
            "UpdateModalView",
            UPDATE_VIEW,
            "impl DialogActionHost for UpdateModalView",
        ),
    ] {
        let handler = code_block(source, marker);
        assert!(
            handler.contains("forward_action_to_parent(self.parent.clone(),"),
            "{name} must route parent forwarding through the deferred helper:\n{handler}"
        );
        assert!(
            !handler.contains("handle_ui_action("),
            "{name} must not call parent handle_ui_action synchronously:\n{handler}"
        );
        assert!(
            !handler.contains("parent.update(cx, |shell, parent_cx|"),
            "{name} must not lease the parent for action dispatch while the child is leased:\n{handler}"
        );
    }

    let nav_handler = code_block(FILE_NAV_VIEW, "impl DialogActionHost for FileNavigatorView");
    assert_contains_all(
        nav_handler,
        "FileNavigatorView action handler",
        &[
            "UiAction::SetFileNavView(mode) => self.apply_view_mode(mode, true, cx)",
            "UiAction::SelectFileNavIndex(index) => self.select_local(index, window, cx)",
            "forward_action_to_parent(self.parent.clone(), other, window, cx)",
        ],
    );
    let settings_handler = code_block(SETTINGS_VIEW, "impl DialogActionHost for SettingsModalView");
    assert!(
        settings_handler.contains("self.apply_local_action(&action)")
            && settings_handler.contains("self.mirror_state_to_parent(cx);"),
        "Settings keeps child-owned state local and mirrors it to host ui_state:\n{settings_handler}"
    );
    let meta_handler = code_block(
        META_INFO_VIEW,
        "impl DialogActionHost for MetaInfoModalView",
    );
    assert!(
        meta_handler
            .contains("let local_copy = matches!(action, UiAction::CopyMetaInfoToClipboard);")
            && meta_handler.contains("if local_copy {"),
        "MetaInformation still repaints local copy feedback while forwarding to the parent:\n{meta_handler}"
    );
}

#[test]
fn file_navigator_close_and_jump_teardown_through_modal_sync() {
    let close_arm = code_block(SHELL_ACTIONS, "UiAction::CloseModal =>");
    assert_contains_all(
        close_arm,
        "CloseModal arm",
        &[
            "self.ui_state.active_modal = UiModalKind::None;",
            "self.sync_modal_views(window, cx);",
        ],
    );
    assert!(
        !close_arm.contains("clear_thumbnail_strip")
            && close_arm
                .find("active_modal = UiModalKind::None")
                .expect("clear active modal")
                < close_arm
                    .find("sync_modal_views(window, cx)")
                    .expect("sync modal views"),
        "CloseModal must drop active_modal before a single sync_modal_views teardown:\n{close_arm}"
    );

    let jump_arm = code_block(SHELL_ACTIONS, "UiAction::ConfirmFileNavJump =>");
    assert_contains_all(
        jump_arm,
        "ConfirmFileNavJump arm",
        &[
            "self.ui_state.active_modal = UiModalKind::None;",
            "self.sync_modal_views(window, cx);",
            "self.dispatch_command(Command::NavJump(idx), window, cx);",
        ],
    );
    assert!(
        !jump_arm.contains("clear_thumbnail_strip")
            && jump_arm
                .find("active_modal = UiModalKind::None")
                .expect("clear active modal")
                < jump_arm
                    .find("sync_modal_views(window, cx)")
                    .expect("sync modal views")
            && jump_arm
                .find("sync_modal_views(window, cx)")
                .expect("sync modal views")
                < jump_arm
                    .find("dispatch_command(Command::NavJump(idx)")
                    .expect("jump dispatch"),
        "Jump must tear down the navigator before dispatching NavJump:\n{jump_arm}"
    );

    let open_arm = code_block(SHELL_ACTIONS, "UiAction::OpenModal(modal) =>");
    assert_contains_all(
        open_arm,
        "OpenModal arm",
        &[
            "self.ui_state.active_modal = modal;",
            "self.sync_modal_views(window, cx);",
        ],
    );
    assert!(
        !open_arm.contains("clear_thumbnail_strip")
            && !SHELL_ACTIONS.contains("clear_thumbnail_strip"),
        "thumbnail teardown must be consolidated into sync_modal_views without redundant child updates"
    );
    assert!(
        !SHELL_THUMBNAILS.contains("fn clear_thumbnail_strip"),
        "the retired clear_thumbnail_strip entry point must not linger"
    );

    let sync = code_block(SHELL_MODALS, "pub(super) fn sync_modal_views");
    assert_contains_all(
        sync,
        "sync_modal_views",
        &[
            "if active != UiModalKind::FileNavigator",
            "self.file_navigator_modal.take()",
            "view.clear_thumbnail_state(window, child_cx);",
            "self.clear_host_thumbnail_state();",
            "self.settings_modal = None;",
            "self.meta_info_modal = None;",
            "self.update_modal = None;",
        ],
    );
    let sync = code_block(SHELL_MODALS, "pub(super) fn sync_modal_views");
    assert!(
        sync.find("self.file_navigator_modal.take()")
            .expect("take entity")
            < sync
                .find("view.clear_thumbnail_state(window, child_cx)")
                .expect("clear child")
            && sync
                .find("view.clear_thumbnail_state(window, child_cx)")
                .expect("clear child")
                < sync
                    .find("self.clear_host_thumbnail_state()")
                    .expect("clear host mirrors"),
        "closing the navigator must clear child thumbnail state and host mirrors exactly once:\n{sync}"
    );

    let host_clear = code_block(SHELL_THUMBNAILS, "pub(super) fn clear_host_thumbnail_state");
    assert_contains_all(
        host_clear,
        "clear_host_thumbnail_state",
        &[
            "self.ui_state.thumbnail_frames.clear();",
            "self.ui_state.thumbnail_failures.clear();",
            "self.ui_state.thumbnail_pool_attached = self.media.thumbnail_pool.is_some();",
        ],
    );

    assert!(
        MODAL_CONTROLS.contains(".on_click(button_click_handler(actions, UiAction::CloseModal))"),
        "clicking the modal backdrop must dispatch CloseModal through DialogActions"
    );
    assert!(
        FILE_NAV_CHROME.contains("\"rv-nav-close\"")
            && FILE_NAV_CHROME.contains("\"rv-nav-cancel\"")
            && FILE_NAV_CHROME.matches("UiAction::CloseModal").count() >= 2,
        "FileNavigator X and Cancel buttons must keep dispatching CloseModal"
    );
    assert!(
        FILE_NAV_CHROME.contains("\"rv-nav-open\"")
            && FILE_NAV_CHROME.contains("UiAction::ConfirmFileNavJump")
            && FILE_NAV_STRIP.contains("UiAction::ConfirmFileNavJump"),
        "FileNavigator Open and strip double-click must keep dispatching ConfirmFileNavJump"
    );
}

#[test]
fn transient_osd_hints_auto_dismiss_with_generation_guard() {
    assert!(
        UI_ACTIONS.contains(
            "pub(crate) const OSD_AUTO_DISMISS_DELAY: Duration = Duration::from_millis(2200);"
        ),
        "transient OSD lifetime must match the 2200ms UI toast window"
    );
    let refresh_commands = code_block(UI_ACTIONS, "pub(crate) fn command_refreshes_osd(");
    assert_contains_all(
        refresh_commands,
        "command_refreshes_osd",
        &[
            "Command::SetReadingMode(_)",
            "Command::ToggleCoverSeparate",
            "Command::ViewZoomAt { .. }",
            "Command::ViewZoomFine { .. }",
            "Command::ViewZoomTo(_)",
            "Command::SlideshowStart { .. }",
            "Command::SlideshowStop",
            "Command::CopyToPhotoFolder(_)",
        ],
    );
    assert_contains_all(
        UI_ACTIONS,
        "ui_actions OSD state machine",
        &[
            "pub(crate) fn arm_osd_dismiss(",
            "pub(crate) fn observe_osd_hint(",
            "pub(crate) fn take_osd_dismiss_deadline(",
            "OsdDismissTransition::Arm",
            "OsdDismissTransition::Cancel",
        ],
    );

    assert_contains_all(
        SHELL,
        "ViewerShell OSD timer fields",
        &[
            "osd_generation: u64,",
            "osd_dismiss_armed: bool,",
            "osd_dismiss_task: Option<Task<()>>,",
            "osd_generation: 0,",
            "osd_dismiss_armed: false,",
            "osd_dismiss_task: None,",
        ],
    );
    let show_osd_arm = code_block(SHELL, "Effect::ShowOsd(_) =>");
    assert_contains_all(
        show_osd_arm,
        "Effect::ShowOsd arm",
        &["self.refresh_osd_dismiss(cx);", "cx.notify();"],
    );
    let dispatch = code_block(SHELL, "pub(crate) fn dispatch_command(");
    assert_contains_all(
        dispatch,
        "dispatch_command",
        &[
            "command_refreshes_osd(&cmd)",
            "self.session.snapshot().osd_hint.is_some()",
            "self.refresh_osd_dismiss(cx);",
            "self.sync_osd_dismiss(cx);",
        ],
    );

    let lifecycle = code_block(SHELL_THUMBNAILS, "pub(super) fn sync_resource_lifecycle(");
    assert!(
        lifecycle.contains("self.sync_osd_dismiss(cx);"),
        "render lifecycle reconciliation must cancel stale timers and arm untracked hints:\n{lifecycle}"
    );

    let refresh_fn = code_block(SHELL_ACTIONS, "pub(super) fn refresh_osd_dismiss(");
    assert_contains_all(
        refresh_fn,
        "refresh_osd_dismiss",
        &[
            "arm_osd_dismiss(",
            "&mut self.osd_generation",
            "&mut self.osd_dismiss_armed",
            "self.spawn_osd_dismiss_task(generation, cx);",
        ],
    );
    let sync_fn = code_block(SHELL_ACTIONS, "pub(super) fn sync_osd_dismiss(");
    assert_contains_all(
        sync_fn,
        "sync_osd_dismiss",
        &[
            "observe_osd_hint(",
            "&mut self.osd_generation",
            "&mut self.osd_dismiss_armed",
            "self.session.snapshot().osd_hint.is_some()",
            "OsdDismissTransition::Arm(generation)",
            "self.spawn_osd_dismiss_task(generation, cx);",
            "OsdDismissTransition::Cancel",
            "self.osd_dismiss_task = None;",
        ],
    );
    let spawn_fn = code_block(SHELL_ACTIONS, "fn spawn_osd_dismiss_task(");
    assert_contains_all(
        spawn_fn,
        "spawn_osd_dismiss_task",
        &[
            "cx.background_executor()",
            ".timer(OSD_AUTO_DISMISS_DELAY)",
            "self.osd_dismiss_task = Some(task);",
            "view.handle_osd_dismiss_deadline(generation, cx)",
        ],
    );
    let deadline_fn = code_block(SHELL_ACTIONS, "fn handle_osd_dismiss_deadline(");
    assert_contains_all(
        deadline_fn,
        "handle_osd_dismiss_deadline",
        &[
            "take_osd_dismiss_deadline(",
            "&mut self.osd_generation",
            "&mut self.osd_dismiss_armed",
            "self.session.clear_osd_hint();",
            "self.osd_dismiss_task = None;",
            "cx.notify();",
        ],
    );
    assert!(
        deadline_fn
            .find("take_osd_dismiss_deadline(")
            .expect("generation guard")
            < deadline_fn
                .find("self.session.clear_osd_hint();")
                .expect("clear hint")
            && deadline_fn
                .find("self.session.clear_osd_hint();")
                .expect("clear hint")
                < deadline_fn.find("cx.notify();").expect("repaint"),
        "a stale deadline must return before clearing the hint or repainting:\n{deadline_fn}"
    );
}
