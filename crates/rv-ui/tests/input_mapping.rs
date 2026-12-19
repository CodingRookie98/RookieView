// SPDX-License-Identifier: GPL-3.0-only
//! Contract tests for `rv_ui::InputRouter` key & wheel mapping across profiles and `EscAction`.

use rv_core::{AppConfig, Command, EscAction, FitPolicy, InputProfile, ReadingMode};
use rv_ui::{InputAction, InputRouter};

#[test]
fn defaults_and_config_constructor_match_bandiview_default_and_exit_app() {
    let default_router = InputRouter::default();
    let config_router = InputRouter::from_config(&AppConfig::default());
    let explicit_router = InputRouter::new(InputProfile::BandiViewDefault, EscAction::ExitApp);

    assert_eq!(default_router, explicit_router);
    assert_eq!(config_router, explicit_router);

    let custom_cfg = AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenThenApp,
        ..AppConfig::default()
    };
    let custom_router = InputRouter::from_config(&custom_cfg);
    assert_eq!(
        custom_router,
        InputRouter::new(InputProfile::ClassicZoom, EscAction::ExitFullscreenThenApp)
    );

    assert_eq!(
        InputAction::Single(Command::NavNext).into_commands(),
        vec![Command::NavNext]
    );
    assert_eq!(
        InputAction::Rotate180.into_commands(),
        vec![Command::RotateCw, Command::RotateCw]
    );
}

#[test]
fn shared_shortcuts_work_identically_in_both_profiles() {
    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let router = InputRouter::new(profile, EscAction::ExitApp);

        assert_eq!(
            router.map_key("right", false, true, false, false),
            Some(InputAction::Single(Command::RotateCw))
        );
        assert_eq!(
            router.map_key("left", false, true, false, false),
            Some(InputAction::Single(Command::RotateCcw))
        );
        assert_eq!(
            router.map_key("down", false, true, false, false),
            Some(InputAction::Rotate180)
        );
        assert_eq!(
            router.map_key("up", false, true, false, false),
            Some(InputAction::Single(Command::ResetTransform))
        );

        assert_eq!(
            router.map_key("r", true, false, false, false),
            Some(InputAction::Single(Command::RotateCw))
        );
        assert_eq!(
            router.map_key("R", true, false, false, false),
            Some(InputAction::Single(Command::RotateCw))
        );
        assert_eq!(
            router.map_key("f", true, false, false, false),
            Some(InputAction::Single(Command::FlipVertical))
        );
        assert_eq!(
            router.map_key("m", true, false, false, false),
            Some(InputAction::Single(Command::FlipHorizontal))
        );
        assert_eq!(
            router.map_key("o", true, false, false, false),
            Some(InputAction::Single(Command::RequestOpenFileDialog))
        );

        assert_eq!(
            router.map_key("left", false, false, false, false),
            Some(InputAction::Single(Command::NavPrev))
        );
        assert_eq!(
            router.map_key("right", false, false, false, false),
            Some(InputAction::Single(Command::NavNext))
        );
        assert_eq!(
            router.map_key("home", false, false, false, false),
            Some(InputAction::Single(Command::NavFirst))
        );
        assert_eq!(
            router.map_key("end", false, false, false, false),
            Some(InputAction::Single(Command::NavLast))
        );
        assert_eq!(
            router.map_key("f11", false, false, false, false),
            Some(InputAction::Single(Command::ToggleFullscreen))
        );
        assert_eq!(
            router.map_key("F11", false, false, false, true),
            Some(InputAction::Single(Command::ToggleFullscreen))
        );
    }
}

#[test]
fn escape_obeys_three_way_esc_action_regardless_of_profile() {
    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let exit_app = InputRouter::new(profile, EscAction::ExitApp);
        assert_eq!(
            exit_app.map_key("escape", false, false, false, false),
            Some(InputAction::Single(Command::CloseApp))
        );
        assert_eq!(
            exit_app.map_key("escape", false, false, false, true),
            Some(InputAction::Single(Command::CloseApp))
        );

        let fs_only = InputRouter::new(profile, EscAction::ExitFullscreenOnly);
        assert_eq!(fs_only.map_key("escape", false, false, false, false), None);
        assert_eq!(
            fs_only.map_key("escape", false, false, false, true),
            Some(InputAction::Single(Command::ExitFullscreen))
        );

        let fs_then_app = InputRouter::new(profile, EscAction::ExitFullscreenThenApp);
        assert_eq!(
            fs_then_app.map_key("escape", false, false, false, false),
            Some(InputAction::Single(Command::CloseApp))
        );
        assert_eq!(
            fs_then_app.map_key("escape", false, false, false, true),
            Some(InputAction::Single(Command::ExitFullscreen))
        );
    }
}

#[test]
fn bandiview_default_key_bindings_cover_navigation_fit_reading_slideshow_and_chrome() {
    let router = InputRouter::new(InputProfile::BandiViewDefault, EscAction::ExitApp);

    assert_eq!(
        router.map_key("pageup", false, false, false, false),
        Some(InputAction::Single(Command::NavStep(-1)))
    );
    assert_eq!(
        router.map_key("pagedown", false, false, false, false),
        Some(InputAction::Single(Command::NavStep(1)))
    );
    assert_eq!(
        router.map_key("space", false, false, false, false),
        Some(InputAction::Single(Command::NavNext))
    );
    assert_eq!(
        router.map_key("9", false, false, false, false),
        Some(InputAction::Single(Command::SetFitPolicy(
            FitPolicy::FitWindow
        )))
    );
    assert_eq!(
        router.map_key("0", false, false, false, false),
        Some(InputAction::Single(Command::SetFitPolicy(
            FitPolicy::ActualSize
        )))
    );
    assert_eq!(
        router.map_key("tab", false, false, false, false),
        Some(InputAction::Single(Command::ToggleExifOverlay))
    );
    assert_eq!(
        router.map_key("6", false, false, false, false),
        Some(InputAction::SetDualReadingMode { rtl: true })
    );
    assert_eq!(
        router.map_key("7", false, false, false, false),
        Some(InputAction::SetDualReadingMode { rtl: false })
    );
    assert_eq!(
        InputAction::SetDualReadingMode { rtl: false }.resolve_for_mode(ReadingMode::DualRtl {
            cover_separate: true,
        }),
        InputAction::Single(Command::SetReadingMode(ReadingMode::DualLtr {
            cover_separate: true,
        }))
    );
    assert_eq!(
        InputAction::SetDualReadingMode { rtl: true }.resolve_for_mode(ReadingMode::Single),
        InputAction::Single(Command::SetReadingMode(ReadingMode::DualRtl {
            cover_separate: false,
        }))
    );
    assert_eq!(
        router.map_key("s", false, false, true, false),
        Some(InputAction::Single(Command::ToggleCoverSeparate))
    );
    assert_eq!(
        router.map_key("S", false, false, true, false),
        Some(InputAction::Single(Command::ToggleCoverSeparate))
    );

    for interval in 1_u8..=9 {
        let key = interval.to_string();
        assert_eq!(
            router.map_key(&key, true, false, false, false),
            Some(InputAction::Single(Command::SlideshowStart {
                interval_secs: interval
            }))
        );
    }
    assert_eq!(
        router.map_key("0", true, false, false, false),
        Some(InputAction::Single(Command::SlideshowStop))
    );
    assert_eq!(
        router.map_key("a", true, false, false, false),
        Some(InputAction::Single(Command::ToggleAlwaysOnTop))
    );
    assert_eq!(
        router.map_key("A", true, false, false, false),
        Some(InputAction::Single(Command::ToggleAlwaysOnTop))
    );

    assert_eq!(
        router.map_key("~", false, false, false, false),
        Some(InputAction::Single(Command::ToggleLockHoverBar))
    );
    assert_eq!(
        router.map_key("~", false, false, true, false),
        Some(InputAction::Single(Command::ToggleLockHoverBar))
    );
    assert_eq!(
        router.map_key("grave", false, false, false, false),
        Some(InputAction::Single(Command::ToggleLockHoverBar))
    );
    assert_eq!(
        router.map_key("grave", false, false, true, false),
        Some(InputAction::Single(Command::ToggleLockHoverBar))
    );
}

#[test]
fn classic_zoom_preserves_v0_0_1_bindings_and_omits_bandiview_only_keys() {
    let router = InputRouter::new(InputProfile::ClassicZoom, EscAction::ExitFullscreenOnly);

    assert_eq!(
        router.map_key("pageup", false, false, false, false),
        Some(InputAction::Single(Command::NavStep(-10)))
    );
    assert_eq!(
        router.map_key("pagedown", false, false, false, false),
        Some(InputAction::Single(Command::NavStep(10)))
    );
    assert_eq!(
        router.map_key("0", false, false, false, false),
        Some(InputAction::Single(Command::ViewFit))
    );
    assert_eq!(
        router.map_key("1", false, false, false, false),
        Some(InputAction::Single(Command::ViewActualSize))
    );

    // BandiView-only bindings remain unbound in ClassicZoom.
    for (key, ctrl, alt, shift) in [
        ("space", false, false, false),
        ("9", false, false, false),
        ("tab", false, false, false),
        ("6", false, false, false),
        ("7", false, false, false),
        ("s", false, false, true),
        ("0", true, false, false),
        ("1", true, false, false),
        ("9", true, false, false),
        ("a", true, false, false),
        ("~", false, false, false),
        ("grave", false, false, false),
    ] {
        assert_eq!(
            router.map_key(key, ctrl, alt, shift, false),
            None,
            "unexpected ClassicZoom binding for {key} (ctrl={ctrl}, alt={alt}, shift={shift})"
        );
    }
}

#[test]
fn wheel_routing_handles_bandiview_classic_and_edge_deltas() {
    let bandi = InputRouter::new(InputProfile::BandiViewDefault, EscAction::ExitApp);
    let classic = InputRouter::new(InputProfile::ClassicZoom, EscAction::ExitFullscreenOnly);

    // Zero / non-finite deltas are always ignored.
    for router in [bandi, classic] {
        for delta in [0.0_f32, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(router.map_wheel(delta, false, false, 100.0, 200.0), None);
            assert_eq!(router.map_wheel(delta, true, false, 100.0, 200.0), None);
            assert_eq!(router.map_wheel(delta, false, true, 100.0, 200.0), None);
        }
    }

    // BandiViewDefault: plain wheel navigates, Ctrl zooms, Shift fine-zooms +/-1%.
    assert_eq!(
        bandi.map_wheel(-1.0, false, false, 50.0, 60.0),
        Some(Command::NavNext)
    );
    assert_eq!(
        bandi.map_wheel(1.5, false, false, 50.0, 60.0),
        Some(Command::NavPrev)
    );
    assert_eq!(
        bandi.map_wheel(2.0, true, false, 120.0, 240.0),
        Some(Command::ViewZoomAt {
            notches: 2.0,
            cursor_x: 120.0,
            cursor_y: 240.0,
        })
    );
    assert_eq!(
        bandi.map_wheel(1.0, false, true, 15.0, 25.0),
        Some(Command::ViewZoomFine {
            delta_pct: 1,
            cursor_x: 15.0,
            cursor_y: 25.0,
        })
    );
    assert_eq!(
        bandi.map_wheel(-0.5, false, true, 15.0, 25.0),
        Some(Command::ViewZoomFine {
            delta_pct: -1,
            cursor_x: 15.0,
            cursor_y: 25.0,
        })
    );
    assert_eq!(bandi.map_wheel(1.0, true, true, 15.0, 25.0), None);

    // ClassicZoom: plain wheel or Ctrl+wheel zooms; Shift+wheel is unbound.
    assert_eq!(
        classic.map_wheel(-1.0, false, false, 300.0, 400.0),
        Some(Command::ViewZoomAt {
            notches: -1.0,
            cursor_x: 300.0,
            cursor_y: 400.0,
        })
    );
    assert_eq!(
        classic.map_wheel(1.0, true, false, 300.0, 400.0),
        Some(Command::ViewZoomAt {
            notches: 1.0,
            cursor_x: 300.0,
            cursor_y: 400.0,
        })
    );
    assert_eq!(classic.map_wheel(1.0, false, true, 300.0, 400.0), None);
    assert_eq!(classic.map_wheel(1.0, true, true, 300.0, 400.0), None);
}

#[test]
fn invalid_modifier_combinations_are_rejected_in_both_profiles() {
    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let router = InputRouter::new(profile, EscAction::ExitApp);

        for (key, ctrl, alt, shift) in [
            ("left", true, false, false),
            ("left", false, false, true),
            ("right", true, true, false),
            ("r", true, true, false),
            ("r", true, false, true),
            ("r", false, false, false),
            ("o", false, true, false),
            ("f11", true, false, false),
            ("f11", false, false, true),
            ("escape", true, false, false),
            ("escape", false, true, false),
            ("escape", false, false, true),
            ("pageup", false, false, true),
            ("pagedown", true, false, false),
            ("0", false, true, false),
            ("1", false, true, false),
            ("s", false, false, false),
            ("s", true, false, true),
            ("tab", true, false, false),
            ("space", false, true, false),
            ("~", true, false, false),
            ("~", false, true, false),
            ("grave", true, false, false),
            ("grave", false, true, false),
        ] {
            assert_eq!(
                router.map_key(key, ctrl, alt, shift, true),
                None,
                "expected None for {key} (ctrl={ctrl}, alt={alt}, shift={shift}) in {profile:?}"
            );
        }
    }
}
