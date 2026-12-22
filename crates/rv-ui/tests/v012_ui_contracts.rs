// SPDX-License-Identifier: GPL-3.0-only
//! v0.1.2 UI contracts: Settings registry, linked update mode, embedded notes, shortcuts.

use std::collections::BTreeSet;

use rv_core::{UpdateAsset, UpdateChannel, UpdateInfo, UpdateMode};
use rv_ui::InputRouter;
use rv_ui::dialogs::{
    RESERVED_SETTINGS_SLOTS, SETTINGS_SECTIONS, download_percent_label, embedded_release_notes,
    format_bytes_human, localized_note_groups, mode_after_toggle, parse_update_notes_json,
    preferred_update_asset,
};
use rv_ui::i18n::Translator;
use rv_ui::ui_actions::{SettingsSection, ShellUiState, UiAction, UiModalKind};

#[test]
fn settings_section_registry_is_unique_and_covers_initial_categories() {
    let sections: BTreeSet<SettingsSection> =
        SETTINGS_SECTIONS.iter().map(|spec| spec.section).collect();
    assert_eq!(
        sections.len(),
        SETTINGS_SECTIONS.len(),
        "sections must be unique"
    );
    assert_eq!(SETTINGS_SECTIONS.len(), 5);
    for expected in [
        SettingsSection::General,
        SettingsSection::ViewInput,
        SettingsSection::PhotoFolders,
        SettingsSection::Updates,
        SettingsSection::Diagnostics,
    ] {
        assert!(sections.contains(&expected));
    }
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        for spec in SETTINGS_SECTIONS {
            let label = tr.t(spec.title_key);
            assert_ne!(
                label, spec.title_key,
                "unresolved {} in {code}",
                spec.title_key
            );
            assert!(!label.trim().is_empty());
        }
        for slot_key in RESERVED_SETTINGS_SLOTS {
            let label = tr.t(slot_key);
            assert_ne!(label, *slot_key, "unresolved {slot_key} in {code}");
        }
    }
}

#[test]
fn update_mode_three_level_toggle_is_linked_and_monotonic() {
    use UpdateMode::*;
    // Checking deeper levels implies all shallower levels.
    assert_eq!(mode_after_toggle(Manual, 1, true), CheckOnly);
    assert_eq!(mode_after_toggle(Manual, 2, true), AutoDownload);
    assert_eq!(mode_after_toggle(CheckOnly, 3, true), AutoApplyOnExit);
    // Unchecking shallower levels disables deeper ones.
    assert_eq!(mode_after_toggle(AutoApplyOnExit, 1, false), Manual);
    assert_eq!(mode_after_toggle(AutoApplyOnExit, 2, false), CheckOnly);
    assert_eq!(mode_after_toggle(AutoApplyOnExit, 3, false), AutoDownload);
    // Unknown level is a no-op.
    assert_eq!(mode_after_toggle(AutoDownload, 9, true), AutoDownload);
}

#[test]
fn embedded_release_notes_parse_both_locales_and_reject_malformed_payloads() {
    let notes = embedded_release_notes().expect("embedded release notes must parse");
    assert_eq!(notes.version, "0.2.1");
    assert!(!notes.en.is_empty());
    assert!(!notes.zh_cn.is_empty());
    assert!(!notes.localized("zh-CN").added.is_empty());
    assert!(!notes.localized("en").added.is_empty());

    let tr_en = Translator::new("en");
    let tr_zh = Translator::new("zh-CN");
    let en_groups = localized_note_groups(notes.localized("en"), &tr_en);
    let zh_groups = localized_note_groups(notes.localized("zh-CN"), &tr_zh);
    assert!(!en_groups.is_empty());
    assert_eq!(en_groups.len(), zh_groups.len());
    assert!(en_groups.iter().any(|(label, _)| label == "Added"));
    assert!(zh_groups.iter().any(|(label, _)| label == "新增"));

    assert!(parse_update_notes_json("not json").is_err());
    assert!(
        parse_update_notes_json(r#"{"version":"","en":{"added":["a"]},"zh-CN":{"added":["b"]}}"#)
            .is_err()
    );
    assert!(
        parse_update_notes_json(r#"{"version":"0.1.2","en":{"added":["a"]},"zh-CN":{"added":[]}}"#)
            .is_err()
    );
}

#[test]
fn bytes_and_progress_formatting_are_bounded_and_readable() {
    assert_eq!(format_bytes_human(512), "512 B");
    assert_eq!(format_bytes_human(1536), "1.5 KB");
    assert_eq!(format_bytes_human(5 * 1024 * 1024), "5.0 MB");
    assert_eq!(format_bytes_human(2 * 1024 * 1024 * 1024), "2.0 GB");
    assert_eq!(download_percent_label(0, 0), "0%");
    assert_eq!(download_percent_label(50, 200), "25%");
    assert_eq!(download_percent_label(999, 100), "100%");
}

#[test]
fn preferred_asset_prefers_windows_installer_then_portable_then_first() {
    let mut info = UpdateInfo {
        version: "0.2.0".to_owned(),
        channel: UpdateChannel::Stable,
        release_notes_url: "https://example.invalid".to_owned(),
        assets: Default::default(),
        notes: None,
    };
    assert!(preferred_update_asset(&info).is_none());
    info.assets.insert(
        "linux-x64-tarball".to_owned(),
        UpdateAsset {
            url: "https://github.com/a.tar.gz".to_owned(),
            sha256: "0".repeat(64),
            size: 1,
        },
    );
    assert_eq!(preferred_update_asset(&info).map(|a| a.size), Some(1));
    info.assets.insert(
        "windows-x64-portable".to_owned(),
        UpdateAsset {
            url: "https://github.com/a.zip".to_owned(),
            sha256: "0".repeat(64),
            size: 2,
        },
    );
    assert_eq!(preferred_update_asset(&info).map(|a| a.size), Some(2));
    info.assets.insert(
        "windows-x64-installer".to_owned(),
        UpdateAsset {
            url: "https://github.com/a.exe".to_owned(),
            sha256: "0".repeat(64),
            size: 3,
        },
    );
    assert_eq!(preferred_update_asset(&info).map(|a| a.size), Some(3));
}

#[test]
fn ctrl_comma_and_menu_settings_actions_open_settings_modal() {
    for profile in [
        rv_core::InputProfile::BandiViewDefault,
        rv_core::InputProfile::ClassicZoom,
    ] {
        let router = InputRouter::new(profile, rv_core::EscAction::ExitApp);
        assert_eq!(
            router.map_ui_action(",", true, false, false),
            Some(UiAction::OpenModal(UiModalKind::Settings))
        );
        assert_eq!(
            router.map_ui_action("f1", false, false, false),
            Some(UiAction::OpenModal(UiModalKind::About))
        );
        assert_eq!(router.map_ui_action(",", false, false, false), None);
    }
}

#[test]
fn shell_ui_state_defaults_hide_whats_new_and_keep_update_info_empty() {
    let ui = ShellUiState::default();
    assert_eq!(ui.active_modal, UiModalKind::None);
    assert_eq!(ui.settings_section, SettingsSection::General);
    assert!(ui.update_info.is_none());
    assert!(ui.whats_new_notes.is_none());
    assert!(!ui.whats_new_banner_visible);
    assert!(!rv_ui::whats_new_banner_visible(&ui));
}

#[test]
fn new_settings_and_update_ftl_keys_resolve_in_both_locales() {
    let keys = [
        "dialog-settings-title",
        "settings-section-general",
        "settings-section-view-input",
        "settings-section-photo-folders",
        "settings-section-updates",
        "settings-section-diagnostics",
        "settings-more-categories",
        "settings-instant-apply-hint",
        "settings-restart-required",
        "settings-restart-now",
        "settings-input-profile-label",
        "settings-photo-folders-count",
        "settings-update-mode-check",
        "settings-update-mode-download",
        "settings-update-mode-apply",
        "settings-update-mode-note",
        "settings-open-update-dialog",
        "settings-update-advanced-show",
        "settings-update-manifest-url",
        "settings-debug-log-label",
        "settings-restart-section",
        "settings-gpu-budget-label",
        "settings-prefetch-budget-label",
        "dialog-update-title",
        "update-dialog-heading",
        "update-dialog-size",
        "update-notes-unavailable",
        "release-notes-added",
        "release-notes-changed",
        "release-notes-fixed",
        "update-download-and-install",
        "update-download-progress",
        "update-preparing-download",
        "update-cancel-download",
        "update-restart-and-update",
        "update-retry-download",
        "update-ready-to-install",
        "update-downloading-progress",
        "update-install-failed",
        "update-view-details",
        "whats-new-title",
        "whats-new-title-generic",
        "whats-new-subtitle",
        "whats-new-got-it",
        "whats-new-full-changelog",
        "whats-new-banner",
        "whats-new-view-changes",
        "whats-new-dismiss",
        "dialog-about-open-settings",
        "dialog-about-whats-new",
    ];
    for code in ["en", "zh-CN"] {
        let tr = Translator::new(code);
        for key in keys {
            let value = tr.t(key);
            assert_ne!(value, key, "unresolved key {key} in {code}");
            assert!(!value.trim().is_empty(), "empty key {key} in {code}");
        }
        assert_eq!(
            tr.t_args(
                "settings-photo-folders-count",
                &[("count", "2".into()), ("max", "20".into())]
            ),
            if code == "en" {
                "Configured folders: 2 / 20"
            } else {
                "已配置文件夹：2 / 20"
            }
        );
    }
}
