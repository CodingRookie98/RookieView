// SPDX-License-Identifier: GPL-3.0-only
//! Pure slideshow transition math and outgoing-handle lifecycle.
//!
//! `transition_frame` owns the eased opacity/translation/scale curves and `resolve_layer` centers
//! horizontally scaled layers; `SlideshowTransitionController` keeps the outgoing `RenderImage`
//! handle until completion, cancellation, or replacement and hands it back exactly once so the
//! shell can release it through `window.drop_image`.

use std::time::{Duration, Instant};

use rv_core::SlideshowTransition;

/// Duration of every animated slideshow transition (Fade/Slide/Flip).
pub const SLIDESHOW_TRANSITION_DURATION: Duration = Duration::from_millis(260);

/// Axis-aligned layer rectangle in logical viewport pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// Per-layer animation style produced by a transition at a given progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerFrame {
    /// Horizontal translation from the layer's base rectangle.
    pub offset_x: f32,
    /// Vertical translation from the layer's base rectangle.
    pub offset_y: f32,
    /// Group opacity in `0..=1`.
    pub opacity: f32,
    /// Horizontal scale in `0..=1`; values below one shrink around the rectangle center.
    pub scale_x: f32,
    /// Whether the layer has a non-zero visual contribution at this progress.
    pub visible: bool,
}

impl LayerFrame {
    const fn hidden() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            opacity: 0.0,
            scale_x: 0.0,
            visible: false,
        }
    }

    const fn opaque() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            opacity: 1.0,
            scale_x: 1.0,
            visible: true,
        }
    }
}

/// Style pair for the outgoing and incoming slides at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionFrame {
    pub outgoing: LayerFrame,
    pub incoming: LayerFrame,
}

/// Resolved on-screen rectangle and opacity for one layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerVisual {
    pub rect: LayerRect,
    pub opacity: f32,
}

/// Resolved outgoing/incoming layers for one animation frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionVisual {
    pub outgoing: Option<LayerVisual>,
    pub incoming: Option<LayerVisual>,
}

/// Result of advancing the transition controller by one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionStep<T> {
    /// Styled layers to paint while the transition is running; `None` on completion or idle.
    pub visual: Option<TransitionVisual>,
    /// Outgoing handles that must be released immediately via `window.drop_image`.
    pub dropped: Vec<T>,
}

/// Cubic ease-in-out over the clamped `0..=1` progress range.
pub fn ease_in_out_cubic(progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let shifted = -2.0 * t + 2.0;
        1.0 - shifted * shifted * shifted / 2.0
    }
}

/// Compute the animated layer styles for `kind` at raw `progress` (`0..=1`).
///
/// `viewport_width` drives the horizontal Slide travel distance. `None` is an immediate cut: the
/// outgoing layer is hidden and the incoming layer is already at its final pose.
pub fn transition_frame(
    kind: SlideshowTransition,
    progress: f32,
    viewport_width: f32,
) -> TransitionFrame {
    let progress = progress.clamp(0.0, 1.0);
    let eased = ease_in_out_cubic(progress);
    match kind {
        SlideshowTransition::None => TransitionFrame {
            outgoing: LayerFrame::hidden(),
            incoming: LayerFrame::opaque(),
        },
        SlideshowTransition::Fade => {
            let outgoing_opacity = 1.0 - eased;
            let incoming_opacity = eased;
            TransitionFrame {
                outgoing: LayerFrame {
                    opacity: outgoing_opacity,
                    visible: outgoing_opacity > 0.0,
                    ..LayerFrame::opaque()
                },
                incoming: LayerFrame {
                    opacity: incoming_opacity,
                    visible: incoming_opacity > 0.0,
                    ..LayerFrame::opaque()
                },
            }
        }
        SlideshowTransition::Slide => {
            let travel = viewport_width.max(0.0);
            TransitionFrame {
                outgoing: LayerFrame {
                    offset_x: -travel * eased,
                    visible: progress < 1.0,
                    ..LayerFrame::opaque()
                },
                incoming: LayerFrame {
                    offset_x: travel * (1.0 - eased),
                    visible: progress > 0.0,
                    ..LayerFrame::opaque()
                },
            }
        }
        SlideshowTransition::Flip => {
            if eased < 0.5 {
                let scale = (1.0 - eased * 2.0).max(0.0);
                TransitionFrame {
                    outgoing: LayerFrame {
                        scale_x: scale,
                        visible: scale > 0.0,
                        ..LayerFrame::opaque()
                    },
                    incoming: LayerFrame::hidden(),
                }
            } else {
                let scale = (eased * 2.0 - 1.0).max(0.0);
                TransitionFrame {
                    outgoing: LayerFrame::hidden(),
                    incoming: LayerFrame {
                        scale_x: scale,
                        visible: scale > 0.0,
                        ..LayerFrame::opaque()
                    },
                }
            }
        }
    }
}

/// Resolve a layer frame against its base rectangle, centering horizontal scaling.
///
/// Returns `None` when the layer is hidden, fully transparent, collapsed, or has an empty base
/// rectangle, so callers never build zero-sized or invisible image elements.
pub fn resolve_layer(base: LayerRect, frame: LayerFrame) -> Option<LayerVisual> {
    if !frame.visible || frame.opacity <= 0.0 || frame.scale_x <= 0.0 {
        return None;
    }
    if base.width <= 0.0 || base.height <= 0.0 {
        return None;
    }
    let width = base.width * frame.scale_x;
    let left = base.left + (base.width - width) * 0.5 + frame.offset_x;
    Some(LayerVisual {
        rect: LayerRect {
            left,
            top: base.top + frame.offset_y,
            width,
            height: base.height,
        },
        opacity: frame.opacity.clamp(0.0, 1.0),
    })
}

#[derive(Debug, Clone, Copy)]
struct ActiveTransition<T> {
    kind: SlideshowTransition,
    outgoing: T,
    outgoing_rect: LayerRect,
    started_at: Instant,
}

/// Tracks the outgoing image handle of the currently running slideshow transition.
#[derive(Debug)]
pub struct SlideshowTransitionController<T> {
    active: Option<ActiveTransition<T>>,
}

impl<T> Default for SlideshowTransitionController<T> {
    fn default() -> Self {
        Self { active: None }
    }
}

impl<T> SlideshowTransitionController<T> {
    /// Construct an idle controller.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a transition is currently animating.
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Kind of the running transition, if any.
    pub fn active_kind(&self) -> Option<SlideshowTransition> {
        self.active.as_ref().map(|active| active.kind)
    }

    /// Borrow the retained outgoing handle while a transition is running.
    pub fn outgoing(&self) -> Option<&T> {
        self.active.as_ref().map(|active| &active.outgoing)
    }

    /// Start a transition from `outgoing` and return any handles that must be dropped now.
    ///
    /// Replacing an in-flight transition returns its outgoing handle. `None` cuts immediately:
    /// `outgoing` is returned for immediate release and no transition becomes active.
    pub fn begin(
        &mut self,
        kind: SlideshowTransition,
        outgoing: T,
        outgoing_rect: LayerRect,
        now: Instant,
    ) -> Vec<T> {
        let mut dropped = self.cancel();
        if kind == SlideshowTransition::None {
            dropped.push(outgoing);
        } else {
            self.active = Some(ActiveTransition {
                kind,
                outgoing,
                outgoing_rect,
                started_at: now,
            });
        }
        dropped
    }

    /// Advance the running transition to `now` and resolve both layers.
    ///
    /// When the eased timeline finishes, the outgoing handle is removed and returned in
    /// [`TransitionStep::dropped`] exactly once.
    pub fn advance(
        &mut self,
        now: Instant,
        incoming_rect: LayerRect,
        viewport_width: f32,
    ) -> TransitionStep<T> {
        let Some(active) = self.active.as_ref() else {
            return TransitionStep {
                visual: None,
                dropped: Vec::new(),
            };
        };
        let (kind, outgoing_rect, started_at) =
            (active.kind, active.outgoing_rect, active.started_at);
        let elapsed = now.saturating_duration_since(started_at);
        let progress = elapsed.as_secs_f32() / SLIDESHOW_TRANSITION_DURATION.as_secs_f32();
        if progress >= 1.0 {
            return TransitionStep {
                visual: None,
                dropped: self.cancel(),
            };
        }
        let frame = transition_frame(kind, progress, viewport_width);
        TransitionStep {
            visual: Some(TransitionVisual {
                outgoing: resolve_layer(outgoing_rect, frame.outgoing),
                incoming: resolve_layer(incoming_rect, frame.incoming),
            }),
            dropped: Vec::new(),
        }
    }

    /// Cancel the running transition and return its outgoing handle for release.
    pub fn cancel(&mut self) -> Vec<T> {
        match self.active.take() {
            Some(active) => vec![active.outgoing],
            None => Vec::new(),
        }
    }
}
