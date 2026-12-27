// SPDX-License-Identifier: GPL-3.0-only
//! Multi-reading-mode, animation bar, slideshow indicator, and window mode UI components.

#[path = "../slideshow_transition.rs"]
pub mod slideshow_transition;

mod animation_bar;
mod mode_controls;
mod slideshow_badge;

pub use animation_bar::{
    ANIM_PROGRESS_GAP_PX, ANIM_PROGRESS_SEGMENTS, animation_frame_label, animation_progress_ratio,
    animation_progress_segments, render_animation_bar, should_show_animation_bar,
};
pub use mode_controls::{
    cover_separate_enabled, dual_mode_preserving_cover, format_spread_indicator,
    format_spread_indicator_localized, is_dual_reading_mode, reading_mode_label,
    reading_mode_label_localized, render_mode_controls,
};
pub use slideshow_badge::{
    SLIDESHOW_BADGE_HEIGHT, SLIDESHOW_BADGE_TOP, format_slideshow_badge_text,
    format_slideshow_badge_text_localized, render_slideshow_badge, slideshow_badge_visible,
};
