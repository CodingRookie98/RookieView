// SPDX-License-Identifier: GPL-3.0-only
//! Top-right non-blocking slideshow status indicator badge.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, SharedString, div, prelude::*, px, rgb};
use rv_core::{SlideshowState, SlideshowTransition, ViewSnapshot};

use crate::i18n::Translator;

/// Format the top-right slideshow badge label when active (`Slideshow: {N}s`, English default).
pub fn format_slideshow_badge_text(slideshow: &SlideshowState) -> Option<String> {
    format_slideshow_badge_text_localized(slideshow, &Translator::default())
}

/// Format the top-right slideshow badge label using `tr`.
pub fn format_slideshow_badge_text_localized(
    slideshow: &SlideshowState,
    tr: &Translator,
) -> Option<String> {
    if !slideshow.active {
        return None;
    }
    let secs = slideshow.interval_secs.clamp(1, 9);
    let mut label = tr.t_args(
        "panel-slideshow-badge",
        &[("secs", FluentValue::from(secs.to_string()))],
    );
    let mut options = Vec::new();
    if slideshow.repeat {
        options.push(tr.t("panel-slideshow-repeat"));
    }
    if slideshow.shuffle {
        options.push(tr.t("panel-slideshow-shuffle"));
    }
    match slideshow.transition {
        SlideshowTransition::None => {}
        SlideshowTransition::Fade => options.push(tr.t("panel-slideshow-transition-fade")),
        SlideshowTransition::Slide => options.push(tr.t("panel-slideshow-transition-slide")),
        SlideshowTransition::Flip => options.push(tr.t("panel-slideshow-transition-flip")),
    }
    if !options.is_empty() {
        label.push_str(" · ");
        label.push_str(&options.join(" · "));
    }
    Some(label)
}

/// Render the top-right slideshow active badge when slideshow auto-advance is running.
pub fn render_slideshow_badge(snap: &ViewSnapshot<'_>, tr: &Translator) -> Option<AnyElement> {
    let text: SharedString =
        format_slideshow_badge_text_localized(snap.playback.slideshow, tr)?.into();

    Some(
        div()
            .id("rv-slideshow-badge")
            .absolute()
            .top(px(56.0))
            .right(px(16.0))
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(0x1f5faa))
            .border_1()
            .border_color(rgb(0x3b82f6))
            .text_sm()
            .text_color(rgb(0xffffff))
            .child(text)
            .into_any_element(),
    )
}
