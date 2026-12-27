// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 T-5 headless contracts for Ctrl+Shift+I / Ctrl+K shortcuts and localized OSDs.

use rv_core::EscAction;
use rv_core::{
    AppConfig, ColorManagementMode, Command, Effect, InputProfile, OsdHint, ViewerSession,
};
use rv_ui::InputRouter;
use rv_ui::chrome::format_osd_hint;
use rv_ui::i18n::Translator;
use rv_ui::input::InputAction;

#[test]
fn t5_shortcuts_cycle_icc_and_toggle_fix_zoom_with_localized_osd() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let router = InputRouter::new(profile, EscAction::ExitApp);
        assert_eq!(
            router.map_key("i", true, false, true, false),
            Some(InputAction::Single(Command::CycleColorManagementMode)),
            "Ctrl+Shift+I must cycle ICC mode in {profile:?}"
        );
        assert_eq!(
            router.map_key("k", true, false, false, false),
            Some(InputAction::Single(Command::ToggleFixZoomLevel)),
            "Ctrl+K must toggle Fix zoom level in {profile:?}"
        );
        for (key, ctrl, alt, shift) in [
            ("i", true, false, false),
            ("i", true, false, true),
            ("i", false, true, true),
            ("k", true, true, false),
            ("k", false, false, false),
            ("k", true, false, true),
        ] {
            let expected_none = !(key == "i" && ctrl && !alt && shift);
            if expected_none {
                assert_eq!(
                    router.map_key(key, ctrl, alt, shift, false),
                    None,
                    "unexpected binding for {key} ctrl={ctrl} alt={alt} shift={shift} in {profile:?}"
                );
            }
        }
        // v0.4.0: Ctrl+C copies the image; Ctrl+Shift+C copies the file path.
        assert_eq!(
            router.map_ui_action("c", true, false, false),
            Some(rv_ui::UiAction::CopyImageToClipboard)
        );
        assert_eq!(
            router.map_ui_action("c", true, false, true),
            Some(rv_ui::UiAction::CopyImagePathToClipboard)
        );
    }

    let mut session = ViewerSession::with_config(AppConfig::default());
    assert_eq!(
        session.config().color_management_mode,
        ColorManagementMode::Srgb
    );
    let bandi = InputRouter::new(InputProfile::BandiViewDefault, EscAction::ExitApp);
    for expected_mode in [
        ColorManagementMode::Monitor,
        ColorManagementMode::Off,
        ColorManagementMode::Srgb,
    ] {
        let action = bandi
            .map_key("i", true, false, true, false)
            .unwrap_or_else(|| panic!("Ctrl+Shift+I must be bound"));
        let commands = action.into_commands();
        assert_eq!(commands.len(), 1);
        let mut effects = Vec::new();
        for cmd in commands {
            effects.extend(session.dispatch(cmd));
        }
        assert_eq!(session.config().color_management_mode, expected_mode);
        assert!(effects.contains(&Effect::PersistConfig));
        let hint = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::ShowOsd(hint) => Some(hint.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("ICC cycle must emit ShowOsd: {effects:?}"));
        assert_eq!(hint, OsdHint::ColorManagementModeChanged(expected_mode));
        assert_eq!(session.snapshot().osd_hint, Some(&hint));
        let en_text = format_osd_hint(&hint, &en);
        let zh_text = format_osd_hint(&hint, &zh);
        assert!(en_text.contains("ICC"), "{en_text}");
        assert!(zh_text.contains("ICC"), "{zh_text}");
        assert_ne!(en_text, zh_text, "ICC OSD must be localized");
        assert!(!en_text.starts_with("osd-") && !zh_text.starts_with("osd-"));
        match expected_mode {
            ColorManagementMode::Off => {
                assert!(en_text.contains("Off"), "{en_text}");
                assert!(zh_text.contains("关闭"), "{zh_text}");
            }
            ColorManagementMode::Srgb => {
                assert!(en_text.contains("sRGB"), "{en_text}");
                assert!(zh_text.contains("sRGB"), "{zh_text}");
            }
            ColorManagementMode::Monitor => {
                assert!(en_text.contains("Monitor"), "{en_text}");
                assert!(zh_text.contains("显示器"), "{zh_text}");
                assert!(en_text.to_ascii_lowercase().contains("srgb"), "{en_text}");
                assert!(zh_text.contains("sRGB"), "{zh_text}");
            }
        }
    }

    // Ctrl+K toggles Fix zoom level with localized localized OSD and no persistence effect.
    let mut zoom_session = ViewerSession::with_config(AppConfig::default());
    for enabled in [true, false] {
        let action = bandi
            .map_key("k", true, false, false, false)
            .unwrap_or_else(|| panic!("Ctrl+K must be bound"));
        let commands = action.into_commands();
        assert_eq!(commands.len(), 1);
        let effects: Vec<Effect> = commands
            .into_iter()
            .flat_map(|cmd| zoom_session.dispatch(cmd))
            .collect();
        assert_eq!(
            zoom_session.snapshot().effects.zoom_lock.fix_zoom_level,
            enabled
        );
        assert!(!effects.contains(&Effect::PersistConfig));
        assert_eq!(
            effects,
            vec![Effect::ShowOsd(OsdHint::FixZoomLevelChanged(enabled))]
        );
        let hint = OsdHint::FixZoomLevelChanged(enabled);
        let en_text = format_osd_hint(&hint, &en);
        let zh_text = format_osd_hint(&hint, &zh);
        assert!(
            en_text.to_ascii_lowercase().contains("fix zoom level"),
            "{en_text}"
        );
        assert!(zh_text.contains("固定缩放级别"), "{zh_text}");
        assert_ne!(en_text, zh_text);
        assert!(
            en_text.contains(if enabled { "On" } else { "Off" }),
            "{en_text}"
        );
        assert!(
            zh_text.contains(if enabled { "开启" } else { "关闭" }),
            "{zh_text}"
        );
    }
    assert_ne!(
        format_osd_hint(&OsdHint::FixZoomLevelChanged(true), &en),
        format_osd_hint(&OsdHint::FixZoomLevelChanged(false), &en)
    );
    assert_ne!(
        format_osd_hint(&OsdHint::FixZoomLevelChanged(true), &zh),
        format_osd_hint(&OsdHint::FixZoomLevelChanged(false), &zh)
    );
}
