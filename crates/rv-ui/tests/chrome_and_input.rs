// SPDX-License-Identifier: GPL-3.0-only
//! Tests for window title formatting, responsive menubar thresholds, hover visibility state
//! transitions, context menu clamping, and BandiViewDefault keyboard bindings.

use std::path::PathBuf;
use std::sync::Arc;

use rv_core::{
    Command, DecodedImage, DocumentList, Effect, EscAction, FitPolicy, FormatKind, ImageError,
    InputProfile, ReadingMode, SortOrder, ViewerSession,
};
use rv_ui::chrome::{MenuVisibility, clamp_menu_position, visible_menu_items};
use rv_ui::{
    InputAction, InputRouter, ShellUiState, TopPanelKind, UiAction, UiModalKind,
    format_window_title,
};

#[test]
fn format_window_title_matches_v0_1_0_spec_without_dimensions_or_zoom() {
    let list = DocumentList::from_paths(
        vec![
            PathBuf::from("album/page01.png"),
            PathBuf::from("album/page02.png"),
        ],
        Some(1),
    );
    let (mut session, effects) = ViewerSession::from_document_list(list);
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected decode effect");
    };
    let image = Arc::new(DecodedImage::from_rgba8(
        1600,
        1200,
        vec![0; 1600 * 1200 * 4],
        FormatKind::Png,
    ));
    assert!(session.on_decoded(id, Ok(image)));
    session.dispatch(Command::ViewZoomTo(2.5));

    let title = format_window_title(&session.snapshot(), "0.1.0");
    assert_eq!(title, "album › page02.png [2/2] — RookieView 0.1.0");
    assert!(!title.contains("1600"));
    assert!(!title.contains("1200"));
    assert!(!title.contains("250%"));
}

#[test]
fn format_window_title_uses_spread_position_in_dual_page_modes_and_omits_missing_folder() {
    let list = DocumentList::from_paths(
        vec![
            PathBuf::from("p1.png"),
            PathBuf::from("p2.png"),
            PathBuf::from("p3.png"),
            PathBuf::from("p4.png"),
        ],
        Some(0),
    );
    let (mut session, _) = ViewerSession::from_document_list(list);
    assert_eq!(
        format_window_title(&session.snapshot(), "0.1.0"),
        "p1.png [1/4] — RookieView 0.1.0"
    );

    session.dispatch(Command::SetReadingMode(ReadingMode::DualLtr {
        cover_separate: false,
    }));
    assert_eq!(
        format_window_title(&session.snapshot(), "0.1.0"),
        "p1.png [1/2] — RookieView 0.1.0"
    );

    session.dispatch(Command::NavNext);
    assert_eq!(
        format_window_title(&session.snapshot(), "0.1.0"),
        "p3.png [2/2] — RookieView 0.1.0"
    );

    let empty = ViewerSession::empty();
    assert_eq!(
        format_window_title(&empty.snapshot(), "0.1.0"),
        "RookieView 0.1.0"
    );

    let err_session = ViewerSession::from_startup_error(ImageError::Unsupported("bad".into()));
    assert!(
        format_window_title(&err_session.snapshot(), "0.1.0").starts_with("RookieView error: ")
    );
}

#[test]
fn responsive_menubar_hides_whole_items_by_width_without_wrapping() {
    assert_eq!(
        visible_menu_items(1920.0),
        MenuVisibility {
            bookmarks: true,
            group: true,
            zoom: true,
            hdr: true,
            image: true,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    );
    assert_eq!(visible_menu_items(1000.0), visible_menu_items(1920.0));

    assert_eq!(
        visible_menu_items(800.0),
        MenuVisibility {
            bookmarks: false,
            group: true,
            zoom: true,
            hdr: true,
            image: true,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    );

    assert_eq!(
        visible_menu_items(640.0),
        MenuVisibility {
            bookmarks: false,
            group: false,
            zoom: false,
            hdr: true,
            image: true,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    );

    assert_eq!(
        visible_menu_items(480.0),
        MenuVisibility {
            bookmarks: false,
            group: false,
            zoom: false,
            hdr: false,
            image: false,
            slideshow: true,
            copy_to: true,
            pin: true,
        }
    );

    assert_eq!(
        visible_menu_items(320.0),
        MenuVisibility {
            bookmarks: false,
            group: false,
            zoom: true,
            hdr: false,
            image: false,
            slideshow: false,
            copy_to: false,
            pin: true,
        }
    );
}

#[test]
fn hover_visibility_transitions_respect_fullscreen_lock_and_grace_period() {
    let empty = ViewerSession::empty();
    let empty_snap = empty.snapshot();
    let mut ui = ShellUiState::default();

    assert!(ui.is_top_bar_visible(&empty_snap, false));
    assert!(!ui.is_top_bar_visible(&empty_snap, true));
    assert!(!ui.is_bottom_bar_visible(&empty_snap, false));

    let list = DocumentList::from_paths(vec![PathBuf::from("a.png")], Some(0));
    let (mut session, _) = ViewerSession::from_document_list(list);
    let snap = session.snapshot();

    // Windowed idle: top bar visible, bottom bar hidden.
    assert!(ui.is_top_bar_visible(&snap, false));
    assert!(!ui.is_bottom_bar_visible(&snap, false));

    // Bottom zone hover shows bottom bar; grace timer keeps it visible briefly after leaving.
    ui.bottom_zone_hovered = true;
    assert!(ui.is_bottom_bar_visible(&snap, false));
    ui.bottom_zone_hovered = false;
    ui.hover_bar_grace_active = true;
    assert!(ui.is_bottom_bar_visible(&snap, false));
    ui.hover_bar_grace_active = false;
    assert!(!ui.is_bottom_bar_visible(&snap, false));

    // Direct hover over bar also keeps it visible.
    ui.hover_bar_hovered = true;
    assert!(ui.is_bottom_bar_visible(&snap, false));
    ui.hover_bar_hovered = false;

    // Fullscreen top bar reveals on top-edge hover or active top panel.
    assert!(!ui.is_top_bar_visible(&snap, true));
    ui.top_zone_hovered = true;
    assert!(ui.is_top_bar_visible(&snap, true));
    ui.top_zone_hovered = false;
    ui.active_top_panel = Some(TopPanelKind::Image);
    assert!(ui.is_top_bar_visible(&snap, true));
    ui.active_top_panel = None;

    // Lock hover bar keeps bottom bar visible even in fullscreen.
    session.dispatch(Command::ToggleLockHoverBar);
    let locked_snap = session.snapshot();
    assert!(ui.is_bottom_bar_visible(&locked_snap, true));

    // HideChrome hides both bars regardless of lock/hover.
    session.dispatch(Command::ToggleHideChrome);
    let hidden_snap = session.snapshot();
    assert!(!ui.is_top_bar_visible(&hidden_snap, false));
    assert!(!ui.is_bottom_bar_visible(&hidden_snap, false));
}

#[test]
fn context_menu_position_clamps_within_viewport() {
    assert_eq!(
        clamp_menu_position(100.0, 120.0, 260.0, 420.0, 1280.0, 800.0),
        (100.0, 120.0)
    );
    assert_eq!(
        clamp_menu_position(1250.0, 750.0, 260.0, 420.0, 1280.0, 800.0),
        (1016.0, 376.0)
    );
    assert_eq!(
        clamp_menu_position(-10.0, -5.0, 260.0, 420.0, 1280.0, 800.0),
        (4.0, 4.0)
    );
}

#[test]
fn new_bandiview_key_bindings_and_ui_actions_map_cleanly() {
    let bandi = InputRouter::new(InputProfile::BandiViewDefault, EscAction::ExitApp);
    assert_eq!(
        bandi.map_key("8", false, false, false, false),
        Some(InputAction::Single(Command::SetFitPolicy(
            FitPolicy::FitWidth
        )))
    );
    assert_eq!(
        bandi.map_key("z", false, false, false, false),
        Some(InputAction::Single(Command::ToggleStretchSmall))
    );
    assert_eq!(
        bandi.map_key("a", false, true, false, false),
        Some(InputAction::Single(Command::AnimTogglePlay))
    );
    assert_eq!(
        bandi.map_key("s", false, true, false, false),
        Some(InputAction::Single(Command::SetSortOrder(
            SortOrder::NameAsc
        )))
    );
    assert_eq!(
        bandi.map_key("up", false, false, false, false),
        Some(InputAction::Single(Command::NavPrevFolder))
    );
    assert_eq!(
        bandi.map_key("down", false, false, false, false),
        Some(InputAction::Single(Command::NavNextFolder))
    );
    assert_eq!(
        bandi.map_key("x", false, false, false, false),
        Some(InputAction::Single(Command::CloseApp))
    );

    // ClassicZoom does not activate BandiView-only shortcuts.
    let classic = InputRouter::new(InputProfile::ClassicZoom, EscAction::ExitFullscreenOnly);
    for (key, ctrl, alt, shift) in [
        ("8", false, false, false),
        ("z", false, false, false),
        ("a", false, true, false),
        ("s", false, true, false),
        ("up", false, false, false),
        ("down", false, false, false),
        ("x", false, false, false),
    ] {
        assert_eq!(classic.map_key(key, ctrl, alt, shift, false), None);
    }

    // UI-level action shortcuts (Enter, F1, Ctrl+C, Ctrl+Enter, Ctrl+E, Alt+0).
    assert_eq!(
        bandi.map_ui_action("enter", false, false, false),
        Some(UiAction::OpenModal(UiModalKind::FileNavigator))
    );
    assert_eq!(
        bandi.map_ui_action("f1", false, false, false),
        Some(UiAction::OpenModal(UiModalKind::About))
    );
    assert_eq!(
        bandi.map_ui_action("c", true, false, false),
        Some(UiAction::CopyImageToClipboard)
    );
    assert_eq!(
        bandi.map_ui_action("c", true, false, true),
        Some(UiAction::CopyImagePathToClipboard)
    );
    assert_eq!(
        bandi.map_ui_action("enter", true, false, false),
        Some(UiAction::RevealInExplorer)
    );
    assert_eq!(
        bandi.map_ui_action("e", true, false, false),
        Some(UiAction::OpenExternalEditor)
    );
    assert_eq!(
        bandi.map_ui_action("0", false, true, false),
        Some(UiAction::Dispatch(Command::ViewActualSize))
    );
    assert_eq!(classic.map_ui_action("0", false, true, false), None);
}

#[test]
fn effective_wheel_delta_recovers_shift_horizontal_translation() {
    use rv_ui::shell::effective_wheel_delta;

    assert_eq!(effective_wheel_delta(0.0, 2.0, false), 2.0);
    assert_eq!(effective_wheel_delta(0.0, -1.5, true), -1.5);
    // Windows Shift+Wheel shifts vertical wheel delta onto delta_x while delta_y == 0.0.
    assert_eq!(effective_wheel_delta(1.0, 0.0, true), 1.0);
    assert_eq!(effective_wheel_delta(-1.0, -0.0, true), -1.0);
    // Without Shift, horizontal-only wheel does not substitute for vertical delta.
    assert_eq!(effective_wheel_delta(1.0, 0.0, false), 0.0);
}

#[test]
fn hide_chrome_context_menu_label_and_top_panel_visibility_stay_accessible() {
    use rv_ui::chrome::{chrome_toggle_label, should_render_active_top_panel};

    assert_eq!(chrome_toggle_label(false), "Hide Chrome");
    assert_eq!(chrome_toggle_label(true), "Show Chrome");

    let list = DocumentList::from_paths(vec![PathBuf::from("a.png")], Some(0));
    let (mut session, _) = ViewerSession::from_document_list(list);
    session.dispatch(Command::ToggleHideChrome);
    let hidden_snap = session.snapshot();

    let mut ui = ShellUiState::default();
    assert!(!ui.is_top_bar_visible(&hidden_snap, false));
    assert!(!should_render_active_top_panel(&ui));

    ui.active_top_panel = Some(TopPanelKind::Image);
    assert!(should_render_active_top_panel(&ui));
}

#[test]
fn format_window_title_uses_spread_group_index_and_count_from_snapshot() {
    let list = DocumentList::from_paths(
        vec![
            PathBuf::from("01.jpg"),
            PathBuf::from("02.png"),
            PathBuf::from("03.bmp"),
            PathBuf::from("04.webp"),
            PathBuf::from("05.gif"),
            PathBuf::from("06.png"),
        ],
        Some(0),
    );
    let (mut session, _) = ViewerSession::from_document_list(list);
    session.dispatch(Command::SetReadingMode(ReadingMode::DualRtl {
        cover_separate: true,
    }));
    assert_eq!(
        format_window_title(&session.snapshot(), "0.0.1"),
        "01.jpg [1/4] — RookieView 0.0.1"
    );
    session.dispatch(Command::NavNext);
    assert_eq!(
        format_window_title(&session.snapshot(), "0.0.1"),
        "02.png [2/4] — RookieView 0.0.1"
    );
}

#[test]
fn overflow_menus_keep_chrome_visible_until_closed_or_hidden() {
    let empty = ViewerSession::empty();
    let empty_snap = empty.snapshot();
    let mut ui = ShellUiState {
        hover_bar_overflow_open: true,
        menu_overflow_open: true,
        ..ShellUiState::default()
    };
    assert!(!ui.is_bottom_bar_visible(&empty_snap, false));
    assert!(ui.is_top_bar_visible(&empty_snap, true));

    let list = DocumentList::from_paths(vec![PathBuf::from("a.png")], Some(0));
    let (mut session, _) = ViewerSession::from_document_list(list);
    let snap = session.snapshot();
    assert!(ui.is_top_bar_visible(&snap, true));
    assert!(ui.is_bottom_bar_visible(&snap, false));

    ui.menu_overflow_open = false;
    ui.hover_bar_overflow_open = false;
    assert!(!ui.is_top_bar_visible(&snap, true));
    assert!(!ui.is_bottom_bar_visible(&snap, false));

    ui.menu_overflow_open = true;
    ui.hover_bar_overflow_open = true;
    session.dispatch(Command::ToggleHideChrome);
    let hidden_snap = session.snapshot();
    assert!(!ui.is_top_bar_visible(&hidden_snap, false));
    assert!(!ui.is_bottom_bar_visible(&hidden_snap, false));
}

#[test]
fn responsive_chrome_overflow_policies_fit_wide_and_narrow_widths() {
    use rv_ui::chrome::{
        estimated_hover_bar_width, estimated_menubar_width, hidden_hover_bar_items,
        hidden_menu_items, visible_hover_bar_items,
    };

    for view_w in [
        320.0_f32, 348.0, 360.0, 480.0, 560.0, 680.0, 720.0, 900.0, 1280.0,
    ] {
        assert!(
            estimated_menubar_width(view_w) <= view_w,
            "menubar width overflows at {view_w}px"
        );
        assert!(
            estimated_hover_bar_width(view_w) <= view_w - 16.0,
            "hover bar width overflows budget at {view_w}px"
        );
        if view_w >= 900.0 {
            assert!(hidden_menu_items(view_w).is_empty());
        } else {
            assert!(!hidden_menu_items(view_w).is_empty());
        }
        let hb_vis = visible_hover_bar_items(view_w);
        if view_w >= 680.0 {
            assert!(!hb_vis.overflow);
            assert!(hidden_hover_bar_items(hb_vis).is_empty());
        } else {
            assert!(hb_vis.overflow);
            assert!(!hidden_hover_bar_items(hb_vis).is_empty());
        }
    }
}
