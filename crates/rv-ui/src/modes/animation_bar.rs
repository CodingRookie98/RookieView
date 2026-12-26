// SPDX-License-Identifier: GPL-3.0-only
//! Bottom-left playback control bar for animated images (GIF/WebP).

use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, px, rgb, rgba};
use rv_core::{AnimationState, Command, ViewSnapshot};

use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

const PROGRESS_TRACK_WIDTH_PX: f32 = 180.0;
/// Number of discrete segments in the animation progress bar.
pub const ANIM_PROGRESS_SEGMENTS: usize = 4;
/// Visible pixel gap between adjacent animation progress bar segments.
pub const ANIM_PROGRESS_GAP_PX: f32 = 2.0;

/// Whether the bottom-left animation bar should be rendered for `anim`.
pub fn should_show_animation_bar(anim: &AnimationState) -> bool {
    anim.is_animated && anim.frame_count > 1
}

/// Normalized playback progress ratio in `0.0..=1.0` for `anim`.
pub fn animation_progress_ratio(anim: &AnimationState) -> f32 {
    if anim.frame_count <= 1 {
        return 0.0;
    }
    let clamped = anim.current_frame.min(anim.frame_count - 1);
    ((clamped + 1) as f32 / anim.frame_count as f32).clamp(0.0, 1.0)
}

/// Compute filled states for the 4 discrete segments of the animation progress bar.
pub fn animation_progress_segments(anim: &AnimationState) -> [bool; ANIM_PROGRESS_SEGMENTS] {
    let ratio = animation_progress_ratio(anim);
    [ratio > 0.0, ratio > 0.25, ratio > 0.50, ratio > 0.75]
}

/// Formatted 1-based frame counter label (e.g. `"3/6"`).
pub fn animation_frame_label(anim: &AnimationState) -> String {
    if anim.frame_count == 0 {
        return "0/0".to_owned();
    }
    let current = anim.current_frame.min(anim.frame_count - 1) + 1;
    format!("{current}/{}", anim.frame_count)
}

fn anim_button(
    id: &'static str,
    glyph: UiIcon,
    cmd: Command,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let hover_bg = palette.btn_hover;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(palette.btn_bg))
        .text_color(rgb(palette.btn_text))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(UiAction::Dispatch(cmd.clone()), window, cx);
        }))
        .child(icon(glyph, 14.0, palette.btn_text))
        .into_any_element()
}

fn progress_segment(
    id: &'static str,
    cmd: Command,
    filled: bool,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let color = if filled {
        rgb(palette.progress_fill_bg)
    } else {
        rgb(palette.progress_track_bg)
    };
    div()
        .id(id)
        .flex_1()
        .h(px(6.0))
        .rounded_sm()
        .bg(color)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(UiAction::Dispatch(cmd.clone()), window, cx);
        }))
        .into_any_element()
}

/// Render the bottom-left animation playback control bar when an animated image is active.
pub fn render_animation_bar(
    snap: &ViewSnapshot<'_>,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    if !should_show_animation_bar(snap.playback.animation) {
        return None;
    }

    let segments = animation_progress_segments(snap.playback.animation);
    let play_glyph = if snap.playback.animation.playing {
        UiIcon::Pause
    } else {
        UiIcon::Play
    };
    let frame_label: SharedString = animation_frame_label(snap.playback.animation).into();

    let progress_row = div()
        .id("rv-anim-progress-track")
        .w(px(PROGRESS_TRACK_WIDTH_PX))
        .h(px(6.0))
        .flex()
        .flex_row()
        .gap(px(ANIM_PROGRESS_GAP_PX))
        .child(progress_segment(
            "rv-anim-seg-first",
            Command::AnimFirstFrame,
            segments[0],
            palette,
            cx,
        ))
        .child(progress_segment(
            "rv-anim-seg-prev",
            Command::AnimPrevFrame,
            segments[1],
            palette,
            cx,
        ))
        .child(progress_segment(
            "rv-anim-seg-next",
            Command::AnimNextFrame,
            segments[2],
            palette,
            cx,
        ))
        .child(progress_segment(
            "rv-anim-seg-last",
            Command::AnimLastFrame,
            segments[3],
            palette,
            cx,
        ));

    let controls_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .child(anim_button(
            "rv-anim-play-pause",
            play_glyph,
            Command::AnimTogglePlay,
            palette,
            cx,
        ))
        .child(
            div()
                .px_2()
                .text_xs()
                .text_color(rgb(palette.text_secondary))
                .child(frame_label),
        )
        .child(anim_button(
            "rv-anim-first",
            UiIcon::SkipBack,
            Command::AnimFirstFrame,
            palette,
            cx,
        ))
        .child(anim_button(
            "rv-anim-prev",
            UiIcon::Minus,
            Command::AnimPrevFrame,
            palette,
            cx,
        ))
        .child(anim_button(
            "rv-anim-next",
            UiIcon::Plus,
            Command::AnimNextFrame,
            palette,
            cx,
        ))
        .child(anim_button(
            "rv-anim-last",
            UiIcon::SkipForward,
            Command::AnimLastFrame,
            palette,
            cx,
        ))
        .child(anim_button(
            "rv-anim-reset",
            UiIcon::X,
            Command::AnimFirstFrame,
            palette,
            cx,
        ));

    Some(
        div()
            .id("rv-animation-bar")
            .occlude()
            .absolute()
            .left(px(16.0))
            .bottom(px(96.0))
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgba(palette.anim_bar_rgba))
            .border_1()
            .border_color(rgb(palette.surface_border))
            .flex()
            .flex_col()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(progress_row)
            .child(controls_row)
            .into_any_element(),
    )
}
