// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 round-2 repair headless contracts: Settings child action forwarding.

const SETTINGS_VIEW: &str = include_str!("../src/dialogs/settings_view.rs");
const MODAL_CONTROLS: &str = include_str!("../src/dialogs/modal_controls.rs");
const SHELL_ACTIONS: &str = include_str!("../src/shell_actions.rs");

#[test]
fn settings_child_forwards_state_actions_to_parent_and_host_mirrors_ui_state() {
    assert!(
        SETTINGS_VIEW.contains("forward_action_to_parent(self.parent.clone(), action, window, cx)")
            && MODAL_CONTROLS.contains("window.defer(cx, move |window, cx| {")
            && MODAL_CONTROLS.contains("shell.handle_ui_action(action, window, parent_cx)"),
        "SettingsModalView must forward actions to the parent host through the deferred helper"
    );
    assert!(
        SETTINGS_VIEW.contains("mirror_settings_state_to_ui_state("),
        "Settings child-owned state must mirror into parent ui_state"
    );
    assert!(
        SETTINGS_VIEW.contains("self.mirror_state_to_parent(cx);"),
        "every child-owned state change must mirror before returning"
    );
    assert!(
        SETTINGS_VIEW.contains(
            "fn reopen_lifecycle_restores_host_ui_state_after_settings_actions_round_trip()"
        ),
        "reopen lifecycle regression test must remain present"
    );
    assert!(
        !SETTINGS_VIEW
            .contains("UiAction::SetSettingsSection(section) => self.set_section(section, cx)"),
        "child must not handle SetSettingsSection locally without updating ui_state"
    );
    assert!(
        !SETTINGS_VIEW
            .contains("UiAction::ToggleUpdateAdvanced => self.toggle_update_advanced(cx)"),
        "child must not handle ToggleUpdateAdvanced locally without updating ui_state"
    );
    assert!(
        SHELL_ACTIONS.contains("self.ui_state.settings_section = section;"),
        "parent host action must set ui_state.settings_section"
    );
    assert!(
        SHELL_ACTIONS.contains("view.set_section(section, child_cx);"),
        "parent host action must update the existing child entity"
    );
    assert!(
        SHELL_ACTIONS
            .contains("self.ui_state.show_update_advanced = !self.ui_state.show_update_advanced;"),
        "parent host action must mirror the advanced row flag into ui_state"
    );
    assert!(
        SHELL_ACTIONS.contains("view.toggle_update_advanced(child_cx);"),
        "parent host action must update the existing child advanced row flag"
    );
}
