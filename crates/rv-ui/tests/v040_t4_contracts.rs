// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 T-4 slideshow contracts: transition math/lifecycle, panel wiring, badge options,
//! FTL parity, and BL-075 OSD coordination for slideshow hints.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rv_core::{
    AppConfig, Command, DecodedImage, DocumentList, Effect, FormatKind, SlideshowState,
    SlideshowTransition, ViewerSession,
};
use rv_ui::chrome::{OSD_BELOW_BADGE_GAP, OSD_TOP_GAP, osd_top_offset_px};
use rv_ui::i18n::Translator;
use rv_ui::modes::slideshow_transition::{
    LayerRect, SLIDESHOW_TRANSITION_DURATION, SlideshowTransitionController, ease_in_out_cubic,
    resolve_layer, transition_frame,
};
use rv_ui::modes::{
    SLIDESHOW_BADGE_HEIGHT, SLIDESHOW_BADGE_TOP, format_slideshow_badge_text,
    format_slideshow_badge_text_localized, render_slideshow_badge, slideshow_badge_visible,
};

const MENUBAR_SRC: &str = include_str!("../src/chrome/menubar.rs");
const SHELL_SRC: &str = include_str!("../src/shell.rs");
const SHELL_RENDER_SRC: &str = include_str!("../src/shell_render.rs");
const SHELL_EFFECTS_SRC: &str = include_str!("../src/shell_effects.rs");
const SHELL_DECODE_RUNTIME_SRC: &str = include_str!("../src/shell_decode_runtime.rs");
const UI_ACTIONS_SRC: &str = include_str!("../src/ui_actions.rs");
const BADGE_SRC: &str = include_str!("../src/modes/slideshow_badge.rs");
const OSD_SRC: &str = include_str!("../src/chrome/osd_and_status.rs");
const CHROME_MOD_SRC: &str = include_str!("../src/chrome/mod.rs");

const BASE_RECT: LayerRect = LayerRect {
    left: 100.0,
    top: 50.0,
    width: 800.0,
    height: 600.0,
};

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1.0e-4,
        "expected {expected}, got {actual}"
    );
}

fn render_slideshow_panel_source() -> &'static str {
    let marker = "fn render_slideshow_panel(";
    let start = MENUBAR_SRC
        .find(marker)
        .unwrap_or_else(|| panic!("render_slideshow_panel must exist in menubar.rs"));
    &MENUBAR_SRC[start..]
}

#[test]
fn transition_duration_and_easing_are_260ms_eased_in_out() {
    assert_eq!(SLIDESHOW_TRANSITION_DURATION, Duration::from_millis(260));
    approx(ease_in_out_cubic(-1.0), 0.0);
    approx(ease_in_out_cubic(0.0), 0.0);
    approx(ease_in_out_cubic(0.5), 0.5);
    approx(ease_in_out_cubic(1.0), 1.0);
    approx(ease_in_out_cubic(2.0), 1.0);
    // Cubic ease-in-out is slow at the edges and accelerates through the middle.
    assert!(ease_in_out_cubic(0.25) < 0.25);
    assert!(ease_in_out_cubic(0.75) > 0.75);
    let mut previous = 0.0_f32;
    for step in 0..=100 {
        let value = ease_in_out_cubic(step as f32 / 100.0);
        assert!(value >= previous, "easing must be monotonic");
        previous = value;
    }
}

#[test]
fn none_transition_cuts_immediately_without_retaining_outgoing() {
    let frame = transition_frame(SlideshowTransition::None, 0.0, 1280.0);
    assert!(!frame.outgoing.visible);
    approx(frame.outgoing.opacity, 0.0);
    approx(frame.incoming.opacity, 1.0);
    approx(frame.incoming.scale_x, 1.0);
    approx(frame.incoming.offset_x, 0.0);
    assert!(frame.incoming.visible);
    assert!(resolve_layer(BASE_RECT, frame.outgoing).is_none());

    let start = Instant::now();
    let mut controller = SlideshowTransitionController::new();
    let dropped = controller.begin(SlideshowTransition::None, "outgoing", BASE_RECT, start);
    assert_eq!(dropped, vec!["outgoing"]);
    assert!(!controller.is_active());
    let step = controller.advance(start, BASE_RECT, 1280.0);
    assert!(step.visual.is_none());
    assert!(step.dropped.is_empty());
}

#[test]
fn fade_cross_fades_opacity_without_translation() {
    let start_frame = transition_frame(SlideshowTransition::Fade, 0.0, 1280.0);
    approx(start_frame.outgoing.opacity, 1.0);
    approx(start_frame.incoming.opacity, 0.0);
    assert!(start_frame.outgoing.visible);
    assert!(!start_frame.incoming.visible);
    approx(start_frame.outgoing.offset_x, 0.0);
    approx(start_frame.incoming.offset_x, 0.0);
    approx(start_frame.outgoing.scale_x, 1.0);
    approx(start_frame.incoming.scale_x, 1.0);

    let mid = transition_frame(SlideshowTransition::Fade, 0.5, 1280.0);
    approx(mid.outgoing.opacity, 0.5);
    approx(mid.incoming.opacity, 0.5);
    assert!(mid.outgoing.visible && mid.incoming.visible);
    let out =
        resolve_layer(BASE_RECT, mid.outgoing).unwrap_or_else(|| panic!("mid outgoing visible"));
    let inc =
        resolve_layer(BASE_RECT, mid.incoming).unwrap_or_else(|| panic!("mid incoming visible"));
    assert_eq!(out.rect, BASE_RECT);
    assert_eq!(inc.rect, BASE_RECT);

    let end = transition_frame(SlideshowTransition::Fade, 1.0, 1280.0);
    approx(end.outgoing.opacity, 0.0);
    approx(end.incoming.opacity, 1.0);
    assert!(!end.outgoing.visible);
    assert!(end.incoming.visible);
}

#[test]
fn slide_translates_outgoing_left_and_incoming_from_right() {
    let width = 1280.0;
    let at_start = transition_frame(SlideshowTransition::Slide, 0.0, width);
    approx(at_start.outgoing.offset_x, 0.0);
    approx(at_start.incoming.offset_x, width);
    approx(at_start.outgoing.opacity, 1.0);
    approx(at_start.incoming.opacity, 1.0);
    assert!(at_start.outgoing.visible);
    assert!(
        !at_start.incoming.visible,
        "incoming is still off-screen at t=0"
    );

    let mid = transition_frame(SlideshowTransition::Slide, 0.5, width);
    approx(mid.outgoing.offset_x, -width / 2.0);
    approx(mid.incoming.offset_x, width / 2.0);
    assert!(mid.outgoing.visible && mid.incoming.visible);
    let out =
        resolve_layer(BASE_RECT, mid.outgoing).unwrap_or_else(|| panic!("mid outgoing visible"));
    let inc =
        resolve_layer(BASE_RECT, mid.incoming).unwrap_or_else(|| panic!("mid incoming visible"));
    approx(out.rect.left, BASE_RECT.left - width / 2.0);
    approx(inc.rect.left, BASE_RECT.left + width / 2.0);
    approx(out.rect.top, BASE_RECT.top);
    approx(inc.rect.top, BASE_RECT.top);
    approx(out.rect.width, BASE_RECT.width);
    approx(inc.rect.width, BASE_RECT.width);

    let end = transition_frame(SlideshowTransition::Slide, 1.0, width);
    approx(end.outgoing.offset_x, -width);
    approx(end.incoming.offset_x, 0.0);
    assert!(!end.outgoing.visible);
    assert!(end.incoming.visible);
}

#[test]
fn flip_scales_outgoing_to_zero_then_incoming_from_zero_centered() {
    let at_start = transition_frame(SlideshowTransition::Flip, 0.0, 1280.0);
    approx(at_start.outgoing.scale_x, 1.0);
    approx(at_start.incoming.scale_x, 0.0);
    assert!(at_start.outgoing.visible);
    assert!(!at_start.incoming.visible);
    approx(at_start.outgoing.offset_x, 0.0);
    approx(at_start.incoming.offset_x, 0.0);

    let quarter = transition_frame(SlideshowTransition::Flip, 0.25, 1280.0);
    assert!(quarter.outgoing.scale_x > 0.0 && quarter.outgoing.scale_x < 1.0);
    assert!(quarter.outgoing.visible);
    assert!(!quarter.incoming.visible);
    let quarter_visual =
        resolve_layer(BASE_RECT, quarter.outgoing).unwrap_or_else(|| panic!("quarter visible"));
    let expected_width = BASE_RECT.width * quarter.outgoing.scale_x;
    approx(quarter_visual.rect.width, expected_width);
    approx(
        quarter_visual.rect.left,
        BASE_RECT.left + (BASE_RECT.width - expected_width) / 2.0,
    );

    // Eased midpoint lands exactly on the flip seam: outgoing has collapsed and incoming has not
    // started growing yet.
    let seam = transition_frame(SlideshowTransition::Flip, 0.5, 1280.0);
    approx(seam.outgoing.scale_x, 0.0);
    approx(seam.incoming.scale_x, 0.0);
    assert!(!seam.outgoing.visible && !seam.incoming.visible);

    let three_quarter = transition_frame(SlideshowTransition::Flip, 0.75, 1280.0);
    approx(three_quarter.outgoing.scale_x, 0.0);
    assert!(three_quarter.incoming.scale_x > 0.0 && three_quarter.incoming.scale_x < 1.0);
    assert!(!three_quarter.outgoing.visible);
    assert!(three_quarter.incoming.visible);
    let incoming_visual = resolve_layer(BASE_RECT, three_quarter.incoming)
        .unwrap_or_else(|| panic!("incoming visible"));
    let incoming_width = BASE_RECT.width * three_quarter.incoming.scale_x;
    approx(incoming_visual.rect.width, incoming_width);
    approx(
        incoming_visual.rect.left,
        BASE_RECT.left + (BASE_RECT.width - incoming_width) / 2.0,
    );

    let end = transition_frame(SlideshowTransition::Flip, 1.0, 1280.0);
    approx(end.outgoing.scale_x, 0.0);
    approx(end.incoming.scale_x, 1.0);
    assert!(!end.outgoing.visible);
    assert!(end.incoming.visible);
    let full = resolve_layer(BASE_RECT, end.incoming).unwrap_or_else(|| panic!("end visible"));
    assert_eq!(full.rect, BASE_RECT);
}

#[test]
fn controller_completes_after_260ms_and_releases_outgoing_exactly_once() {
    let start = Instant::now();
    let mut controller = SlideshowTransitionController::new();
    assert!(
        controller
            .begin(SlideshowTransition::Fade, "old", BASE_RECT, start)
            .is_empty()
    );
    assert!(controller.is_active());
    assert_eq!(controller.active_kind(), Some(SlideshowTransition::Fade));

    let first = controller.advance(start, BASE_RECT, 1280.0);
    assert!(first.dropped.is_empty());
    let first_visual = first
        .visual
        .unwrap_or_else(|| panic!("transition visual at t=0"));
    approx(
        first_visual
            .outgoing
            .unwrap_or_else(|| panic!("outgoing visible at start"))
            .opacity,
        1.0,
    );
    assert!(first_visual.incoming.is_none());

    let half = controller.advance(start + Duration::from_millis(130), BASE_RECT, 1280.0);
    assert!(half.dropped.is_empty());
    let half_visual = half
        .visual
        .unwrap_or_else(|| panic!("transition visual at mid"));
    approx(
        half_visual
            .outgoing
            .unwrap_or_else(|| panic!("outgoing at mid"))
            .opacity,
        0.5,
    );
    approx(
        half_visual
            .incoming
            .unwrap_or_else(|| panic!("incoming at mid"))
            .opacity,
        0.5,
    );

    let done = controller.advance(start + SLIDESHOW_TRANSITION_DURATION, BASE_RECT, 1280.0);
    assert!(done.visual.is_none());
    assert_eq!(done.dropped, vec!["old"]);
    assert!(!controller.is_active());
    let after = controller.advance(start + Duration::from_secs(1), BASE_RECT, 1280.0);
    assert!(after.visual.is_none());
    assert!(after.dropped.is_empty(), "outgoing must be released once");
}

#[test]
fn controller_replacement_and_cancel_release_previous_outgoing_immediately() {
    let start = Instant::now();
    let mut controller = SlideshowTransitionController::new();
    assert!(
        controller
            .begin(SlideshowTransition::Slide, "first", BASE_RECT, start)
            .is_empty()
    );
    // Rapid navigation replaces the transition; the old outgoing is returned for window.drop_image.
    let replaced = controller.begin(
        SlideshowTransition::Fade,
        "second",
        BASE_RECT,
        start + Duration::from_millis(40),
    );
    assert_eq!(replaced, vec!["first"]);
    assert_eq!(controller.active_kind(), Some(SlideshowTransition::Fade));
    let mid = controller.advance(start + Duration::from_millis(100), BASE_RECT, 1280.0);
    assert!(mid.dropped.is_empty());
    assert!(mid.visual.is_some());
    // Manual navigation or slideshow stop cancels and drops the pending outgoing once.
    assert_eq!(controller.cancel(), vec!["second"]);
    assert!(!controller.is_active());
    assert!(controller.cancel().is_empty());
    let after_cancel = controller.advance(start + Duration::from_secs(1), BASE_RECT, 1280.0);
    assert!(after_cancel.visual.is_none());
    assert!(after_cancel.dropped.is_empty());

    // Completion of one transition followed by a fresh one must not leak or double-drop.
    assert!(
        controller
            .begin(SlideshowTransition::Flip, "third", BASE_RECT, start)
            .is_empty()
    );
    let completed = controller.advance(
        start + SLIDESHOW_TRANSITION_DURATION + Duration::from_millis(1),
        BASE_RECT,
        1280.0,
    );
    assert_eq!(completed.dropped, vec!["third"]);

    assert_eq!(
        controller.begin(SlideshowTransition::None, "fourth", BASE_RECT, start),
        vec!["fourth"],
        "a None transition releases the outgoing handle immediately"
    );
    assert!(!controller.is_active());
}

#[test]
fn controller_slide_visual_uses_incoming_rect_for_geometry() {
    let start = Instant::now();
    let mut controller = SlideshowTransitionController::new();
    let incoming_rect = LayerRect {
        left: 200.0,
        top: 40.0,
        width: 640.0,
        height: 480.0,
    };
    assert!(
        controller
            .begin(SlideshowTransition::Slide, "old", BASE_RECT, start)
            .is_empty()
    );
    let step = controller.advance(start + Duration::from_millis(130), incoming_rect, 1280.0);
    let visual = step.visual.unwrap_or_else(|| panic!("slide visual"));
    let outgoing = visual
        .outgoing
        .unwrap_or_else(|| panic!("outgoing visible"));
    let incoming = visual
        .incoming
        .unwrap_or_else(|| panic!("incoming visible"));
    approx(outgoing.rect.left, BASE_RECT.left - 640.0);
    approx(incoming.rect.left, incoming_rect.left + 640.0);
    approx(outgoing.rect.width, BASE_RECT.width);
    approx(incoming.rect.width, incoming_rect.width);
}

#[test]
fn slideshow_interval_and_stop_shortcuts_work_in_both_input_profiles() {
    use rv_core::{Command, EscAction, InputProfile};
    use rv_ui::{InputAction, InputRouter};

    for profile in [InputProfile::BandiViewDefault, InputProfile::ClassicZoom] {
        let router = InputRouter::new(profile, EscAction::ExitApp);
        for interval in 1_u8..=9 {
            assert_eq!(
                router.map_key(&interval.to_string(), true, false, false, false),
                Some(InputAction::Single(Command::SlideshowStart {
                    interval_secs: interval
                })),
                "Ctrl+{interval} must start the slideshow in {profile:?}"
            );
        }
        assert_eq!(
            router.map_key("0", true, false, false, false),
            Some(InputAction::Single(Command::SlideshowStop)),
            "Ctrl+0 must stop the slideshow in {profile:?}"
        );
    }
}

#[test]
fn slideshow_panel_exposes_intervals_stop_repeat_shuffle_and_transition_selector() {
    let panel = render_slideshow_panel_source();
    for needle in [
        "1_u8..=9",
        "\"rv-ss-{secs}\"",
        "Command::SlideshowStart",
        "\"rv-ss-stop\"",
        "Command::SlideshowStop",
        "panel-slideshow-playing",
        "panel-slideshow-stopped",
        "checkbox_row(",
        "\"rv-ss-repeat\"",
        "\"rv-ss-shuffle\"",
        "panel-slideshow-repeat",
        "panel-slideshow-shuffle",
        "Command::SetSlideshowRepeat(!snap.config.slideshow_repeat)",
        "Command::SetSlideshowShuffle(!snap.config.slideshow_shuffle)",
        "snap.config.slideshow_repeat,",
        "snap.config.slideshow_shuffle,",
        "panel-slideshow-transition",
        "\"rv-ss-transition-none\"",
        "\"rv-ss-transition-fade\"",
        "\"rv-ss-transition-slide\"",
        "\"rv-ss-transition-flip\"",
        "panel-slideshow-transition-none",
        "panel-slideshow-transition-fade",
        "panel-slideshow-transition-slide",
        "panel-slideshow-transition-flip",
        "SlideshowTransition::None",
        "SlideshowTransition::Fade",
        "SlideshowTransition::Slide",
        "SlideshowTransition::Flip",
        "Command::SetSlideshowTransition",
        "snap.config.slideshow_transition",
    ] {
        assert!(
            panel.contains(needle),
            "render_slideshow_panel must wire {needle:?}\n{panel}"
        );
    }
}

#[test]
fn slideshow_panel_ftl_keys_are_bilingual_and_complete() {
    let en = Translator::new("en");
    let zh = Translator::new("zh-CN");
    for (key, en_text, zh_text) in [
        ("panel-slideshow-repeat", "Repeat", "重复"),
        ("panel-slideshow-shuffle", "Shuffle", "随机"),
        ("panel-slideshow-transition", "Transition", "翻页特效"),
        ("panel-slideshow-transition-none", "None", "无"),
        ("panel-slideshow-transition-fade", "Fade", "淡入"),
        ("panel-slideshow-transition-slide", "Slide", "滑动"),
        ("panel-slideshow-transition-flip", "Flip", "翻转"),
    ] {
        assert_eq!(en.t(key), en_text, "English value for {key}");
        assert_eq!(zh.t(key), zh_text, "zh-CN value for {key}");
    }
    let en_src = include_str!("../../../locales/en/main.ftl");
    let zh_src = include_str!("../../../locales/zh-CN/main.ftl");
    for key in [
        "panel-slideshow-repeat",
        "panel-slideshow-shuffle",
        "panel-slideshow-transition",
        "panel-slideshow-transition-none",
        "panel-slideshow-transition-fade",
        "panel-slideshow-transition-slide",
        "panel-slideshow-transition-flip",
    ] {
        assert!(
            en_src.contains(&format!("\n{key} = ")),
            "en locale missing {key}"
        );
        assert!(
            zh_src.contains(&format!("\n{key} = ")),
            "zh-CN locale missing {key}"
        );
    }
}

#[test]
fn slideshow_badge_keeps_default_text_and_appends_enabled_options() {
    let plain = SlideshowState::start(5, false, false, SlideshowTransition::None, 1, 1);
    assert_eq!(
        format_slideshow_badge_text(&plain),
        Some("Slideshow: 5s".to_string())
    );
    let zh = Translator::new("zh-CN");
    let zh_plain = SlideshowState::start(4, false, false, SlideshowTransition::None, 1, 1);
    assert_eq!(
        format_slideshow_badge_text_localized(&zh_plain, &zh),
        Some("幻灯片：4 秒".to_string())
    );
    let inactive = SlideshowState::default();
    assert_eq!(format_slideshow_badge_text(&inactive), None);

    let decorated = SlideshowState::start(3, true, true, SlideshowTransition::Fade, 1, 1);
    assert_eq!(
        format_slideshow_badge_text(&decorated),
        Some("Slideshow: 3s · Repeat · Shuffle · Fade".to_string())
    );
    let zh_decorated = SlideshowState::start(2, true, false, SlideshowTransition::Flip, 1, 1);
    assert_eq!(
        format_slideshow_badge_text_localized(&zh_decorated, &zh),
        Some("幻灯片：2 秒 · 重复 · 翻转".to_string())
    );
    let shuffle_only = SlideshowState::start(7, false, true, SlideshowTransition::None, 1, 1);
    assert_eq!(
        format_slideshow_badge_text(&shuffle_only),
        Some("Slideshow: 7s · Shuffle".to_string())
    );
    let slide_only = SlideshowState::start(9, false, false, SlideshowTransition::Slide, 1, 1);
    assert_eq!(
        format_slideshow_badge_text(&slide_only),
        Some("Slideshow: 9s · Slide".to_string())
    );
    assert!(BADGE_SRC.contains("panel-slideshow-badge"));
}

fn playing_slideshow_session() -> ViewerSession {
    let list = DocumentList::from_paths(
        vec![PathBuf::from("a.png"), PathBuf::from("b.png")],
        Some(0),
    );
    let (mut session, effects) =
        ViewerSession::from_document_list_with_config(list, AppConfig::default());
    let Effect::Decode { id, .. } = effects[0] else {
        panic!("expected decode effect");
    };
    let image = DecodedImage::from_rgba8(2, 2, vec![255; 16], FormatKind::Png);
    assert!(session.on_decoded(id, Ok(Arc::new(image))));
    let _ = session.dispatch(Command::SlideshowStart { interval_secs: 2 });
    assert!(session.snapshot().playback.slideshow.active);
    session
}

#[test]
fn slideshow_badge_is_hidden_while_a_top_panel_is_open_and_visible_when_playing_closed() {
    let idle = ViewerSession::empty();
    let idle_snap = idle.snapshot();
    assert!(!slideshow_badge_visible(&idle_snap, false));
    assert!(render_slideshow_badge(&idle_snap, false, &Translator::default()).is_none());

    let playing = playing_slideshow_session();
    let snap = playing.snapshot();
    assert!(slideshow_badge_visible(&snap, false));
    assert!(
        render_slideshow_badge(&snap, false, &Translator::default()).is_some(),
        "badge must render while playing with the panel closed"
    );
    assert!(
        !slideshow_badge_visible(&snap, true),
        "any open top panel suppresses the persistent badge"
    );
    assert!(
        render_slideshow_badge(&snap, true, &Translator::default()).is_none(),
        "badge must not overlap an open top panel titlebar"
    );

    // Wiring: compose_shell_root forwards active_top_panel; the OSD clears the same badge.
    let badge_call_start = CHROME_MOD_SRC
        .find("render_slideshow_badge(")
        .unwrap_or_else(|| panic!("render_slideshow_badge call must exist in chrome/mod.rs"));
    let badge_call =
        &CHROME_MOD_SRC[badge_call_start..CHROME_MOD_SRC.len().min(badge_call_start + 220)];
    assert!(
        badge_call.contains("ui.active_top_panel.is_some()")
            && badge_call.contains("params.translator"),
        "compose_shell_root must forward the open-panel state to the badge"
    );
    assert!(OSD_SRC.contains("slideshow_badge_visible(snap, panel_open)"));
    assert!(OSD_SRC.contains("osd_top_offset_px("));
    assert!(
        OSD_SRC.contains("osd_toast_right_inset(panel_open, view_w)"),
        "existing open-panel right inset must stay in place"
    );
}

#[test]
fn osd_stack_offsets_below_a_visible_slideshow_badge_and_stays_unchanged_when_hidden() {
    let badge_clearance = SLIDESHOW_BADGE_TOP + SLIDESHOW_BADGE_HEIGHT + OSD_BELOW_BADGE_GAP;
    for chrome in [0.0_f32, 24.0, 58.0] {
        let hidden = osd_top_offset_px(chrome, false);
        assert_eq!(
            hidden,
            chrome + OSD_TOP_GAP,
            "badge hidden keeps the legacy top-chrome offset"
        );
        let visible = osd_top_offset_px(chrome, true);
        assert!(
            visible >= badge_clearance - 1.0e-4,
            "OSD top {visible} must clear the badge bottom with an 8px gap"
        );
        assert!(
            visible >= hidden,
            "a visible badge never moves the OSD upward"
        );
        assert!(
            visible > SLIDESHOW_BADGE_TOP + SLIDESHOW_BADGE_HEIGHT,
            "zero overlap with the slideshow badge"
        );
    }
    assert_eq!(
        osd_top_offset_px(200.0, true),
        200.0 + OSD_TOP_GAP,
        "tall top chrome still wins when it extends below the badge"
    );
    assert_eq!(
        osd_top_offset_px(0.0, true),
        badge_clearance,
        "hidden/fullscreen chrome still pushes the OSD below the badge"
    );
}

#[test]
fn slideshow_osd_hints_use_bl075_refresh_and_sync_coordination() {
    // Direct hint writers (SlideshowStart/Stop) keep refreshing through dispatch_command.
    for needle in [
        "command_refreshes_osd(&cmd)",
        "if osd_refresh_command && self.session.snapshot().osd_hint.is_some() {",
        "self.refresh_osd_dismiss(cx);",
        "self.sync_osd_dismiss(cx);",
    ] {
        assert!(
            SHELL_SRC.contains(needle),
            "shell.rs must keep BL-075 OSD coordination needle {needle:?}"
        );
    }
    // ShowOsd effects (repeat/shuffle/transition options and boundary hints) refresh via the
    // shared helper; option commands deliberately stay off command_refreshes_osd.
    let show_osd_start = SHELL_SRC
        .find("Effect::ShowOsd(_) =>")
        .unwrap_or_else(|| panic!("ShowOsd handler must exist"));
    let show_osd = &SHELL_SRC[show_osd_start..SHELL_SRC.len().min(show_osd_start + 160)];
    assert!(
        show_osd.contains("self.refresh_osd_dismiss(cx);"),
        "ShowOsd must refresh the dismiss deadline: {show_osd}"
    );
    let refresh_block_start = UI_ACTIONS_SRC
        .find("pub(crate) fn command_refreshes_osd")
        .unwrap_or_else(|| panic!("command_refreshes_osd must exist"));
    let refresh_block =
        &UI_ACTIONS_SRC[refresh_block_start..UI_ACTIONS_SRC.len().min(refresh_block_start + 500)];
    assert!(
        refresh_block.contains("Command::SlideshowStart { .. }")
            && refresh_block.contains("Command::SlideshowStop"),
        "direct slideshow hint writers must refresh OSD: {refresh_block}"
    );
    for option in [
        "Command::SetSlideshowRepeat",
        "Command::SetSlideshowShuffle",
        "Command::SetSlideshowTransition",
    ] {
        assert!(
            !refresh_block.contains(option),
            "{option} emits Effect::ShowOsd and must not double-refresh in command_refreshes_osd"
        );
    }
    let tick_start = SHELL_EFFECTS_SRC
        .find("pub(super) fn schedule_slideshow_tick(")
        .unwrap_or_else(|| panic!("schedule_slideshow_tick must exist"));
    let tick = &SHELL_EFFECTS_SRC[tick_start..SHELL_EFFECTS_SRC.len().min(tick_start + 1400)];
    assert!(
        tick.contains("Command::SlideshowTick")
            && tick.contains("view.apply_effects_opt(follow_up, None, cx);"),
        "slideshow ticks must route follow-up effects (ShowOsd) through apply_effects_opt: {tick}"
    );
}

#[test]
fn slideshow_transition_wiring_uses_animation_frames_and_drops_every_outgoing_handle() {
    for needle in [
        "self.render.transition.begin(",
        "advance(Instant::now(), incoming_rect, view_w)",
        "self.render.transition.outgoing()",
        "self.render.last_image_rect",
        "window.request_animation_frame()",
        "self.render.transition.cancel()",
        "drop_transition_images(dropped, window)",
        "step.dropped,",
    ] {
        assert!(
            SHELL_RENDER_SRC.contains(needle),
            "shell_render.rs must contain transition wiring {needle:?}"
        );
    }
    let drop_fn_start = SHELL_EFFECTS_SRC
        .find("pub(super) fn drop_transition_images(")
        .unwrap_or_else(|| panic!("drop_transition_images helper must exist"));
    let drop_fn =
        &SHELL_EFFECTS_SRC[drop_fn_start..SHELL_EFFECTS_SRC.len().min(drop_fn_start + 260)];
    assert!(
        drop_fn.contains("window.drop_image(image)"),
        "transition handles must be explicitly released through window.drop_image: {drop_fn}"
    );
    let cancel_start = SHELL_EFFECTS_SRC
        .find("pub(super) fn cancel_slideshow_transition(")
        .unwrap_or_else(|| panic!("cancel_slideshow_transition helper must exist"));
    let cancel = &SHELL_EFFECTS_SRC[cancel_start..SHELL_EFFECTS_SRC.len().min(cancel_start + 360)];
    assert!(
        cancel.contains("self.render.transition.cancel()")
            && cancel.contains("drop_transition_images("),
        "cancel must release the retained outgoing image: {cancel}"
    );
    let reconcile_start = SHELL_EFFECTS_SRC
        .find("pub(super) fn reconcile_slideshow_transition(")
        .unwrap_or_else(|| panic!("reconcile_slideshow_transition helper must exist"));
    let reconcile =
        &SHELL_EFFECTS_SRC[reconcile_start..SHELL_EFFECTS_SRC.len().min(reconcile_start + 1400)];
    assert!(
        reconcile.contains("self.cancel_slideshow_transition(window)"),
        "stop/navigation/option changes must cancel and drop the transition: {reconcile}"
    );
    assert!(
        SHELL_SRC.contains("self.reconcile_slideshow_transition(&cmd_for_anim, window)"),
        "dispatch_command must reconcile transitions for stop/manual navigation"
    );
}

#[test]
fn transition_origin_tracks_presented_image_not_decode_id() {
    assert!(
        SHELL_SRC.contains("presented_primary_id: Option<LoadId>,"),
        "RenderCoordinator must keep a presented-image id distinct from decode ids"
    );
    assert!(
        SHELL_RENDER_SRC.contains(
            "let primary_changed = self.render.presented_primary_id != Some(primary_id);"
        ),
        "transition eligibility must compare the previously presented primary image"
    );
    assert!(
        SHELL_RENDER_SRC.contains("self.render.presented_primary_id = Some(primary_id);"),
        "successful presentation must refresh the presented id"
    );
    assert!(
        SHELL_RENDER_SRC.contains("self.render.presented_primary_id = None;"),
        "clearing the rendered image must forget the presented id"
    );
    assert!(
        SHELL_DECODE_RUNTIME_SRC.contains("self.render.last_primary_id.replace(id)"),
        "decode scheduling keeps updating last_primary_id for eviction tracking"
    );
    assert!(
        !SHELL_DECODE_RUNTIME_SRC.contains("presented_primary_id"),
        "decode scheduling must not overwrite the presented id before the slide is ready"
    );
}

#[test]
fn app_config_defaults_keep_slideshow_transition_none_and_options_persisted() {
    let config = AppConfig::default();
    assert_eq!(config.slideshow_transition, SlideshowTransition::None);
    assert!(!config.slideshow_repeat);
    assert!(!config.slideshow_shuffle);
    assert!((1..=9).contains(&config.slideshow_interval_secs));
}
#[test]
fn slideshow_options_round_trip_through_app_config_with_show_osd_and_persist() {
    use rv_core::{Command, Effect, OsdHint, ViewerSession};

    let mut session = ViewerSession::empty();
    let effects = session.dispatch(Command::SetSlideshowRepeat(true));
    assert!(session.config().slideshow_repeat);
    assert!(session.snapshot().playback.slideshow.repeat);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistConfig))
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::ShowOsd(OsdHint::SlideshowRepeatChanged(true))
    )));

    let effects = session.dispatch(Command::SetSlideshowShuffle(true));
    assert!(session.config().slideshow_shuffle);
    assert!(session.snapshot().playback.slideshow.shuffle);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistConfig))
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::ShowOsd(OsdHint::SlideshowShuffleChanged(true))
    )));

    for transition in [
        SlideshowTransition::Fade,
        SlideshowTransition::Slide,
        SlideshowTransition::Flip,
        SlideshowTransition::None,
    ] {
        let effects = session.dispatch(Command::SetSlideshowTransition(transition));
        assert_eq!(session.config().slideshow_transition, transition);
        assert_eq!(session.snapshot().playback.slideshow.transition, transition);
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::PersistConfig)),
            "transition {transition:?} must persist through AppConfig"
        );
        assert!(
            effects.iter().any(|effect| matches!(
                effect,
                Effect::ShowOsd(OsdHint::SlideshowTransitionChanged(value)) if *value == transition
            )),
            "transition {transition:?} must surface its OSD hint as Effect::ShowOsd"
        );
    }
}
