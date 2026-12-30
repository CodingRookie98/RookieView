// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 image effect contracts: persisted filter/color-effect enums, session-only color
//! adjustments, and page-change zoom/scroll locks.

/// Spatial image filter applied by the GPU render pipeline (persisted preference).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ImageFilterKind {
    /// No additional filter (default zero-cost fast path).
    #[default]
    None,
    /// Light 3x3 Gaussian soften to smooth noise or moiré.
    Soften,
    /// Soften followed by an unsharp-mask sharpen pass.
    SoftenAndSharpen,
}

/// Backdrop drawn behind transparent pixels (persisted preference in [`crate::AppConfig`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TransparencyBgMode {
    /// Classic alternating checkerboard backdrop (default).
    #[default]
    Checkerboard,
    /// Solid black backdrop.
    Black,
    /// Solid white backdrop.
    White,
    /// Follow the active UI theme background color.
    ThemeBg,
}

/// Isolated color-channel inspection mode (session-only, never persisted to `AppConfig`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorChannelView {
    /// Normal full-color RGB presentation (default).
    #[default]
    Rgb,
    /// Red channel rendered as grayscale.
    Red,
    /// Green channel rendered as grayscale.
    Green,
    /// Blue channel rendered as grayscale.
    Blue,
    /// Alpha mask rendered as linear grayscale (ignores transparency backdrop).
    Alpha,
}

impl ColorChannelView {
    /// Return `true` when displaying normal full-color RGB output.
    pub const fn is_rgb(self) -> bool {
        matches!(self, Self::Rgb)
    }
}

/// Color style applied on top of the linear-light image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorEffect {
    /// Original colors (default).
    #[default]
    Normal,
    /// Rec.709 luma grayscale.
    Grayscale,
    /// Classic sepia matrix.
    Sepia,
}

/// Session-only real-time color adjustments.
///
/// These values live only in [`crate::ViewerSession`]: they persist across page flips inside the
/// session and are never written to [`crate::AppConfig`]. A fresh process always starts from
/// [`ImageAdjustments::default`] (identity), and [`crate::Command::ResetImageAdjustments`]
/// restores identity immediately.
///
/// Ranges: `brightness`/`contrast`/`saturation` in `-100.0..=100.0`, `gamma` in `0.20..=3.00`,
/// and `exposure_ev` in `-3.0..=3.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageAdjustments {
    /// Invert RGB channels.
    pub invert: bool,
    /// Grayscale or sepia color style.
    pub color_effect: ColorEffect,
    /// Linear brightness offset in `-100.0..=100.0` (default `0.0`).
    pub brightness: f32,
    /// Contrast adjustment in `-100.0..=100.0` (default `0.0`).
    pub contrast: f32,
    /// Saturation adjustment in `-100.0..=100.0` (default `0.0`).
    pub saturation: f32,
    /// Gamma in `0.20..=3.00` (default `1.00`).
    pub gamma: f32,
    /// Exposure compensation in EV, `-3.0..=3.0` (default `0.0`).
    pub exposure_ev: f32,
}

impl ImageAdjustments {
    /// Lower bound for brightness, contrast, and saturation.
    pub const CHANNEL_MIN: f32 = -100.0;
    /// Upper bound for brightness, contrast, and saturation.
    pub const CHANNEL_MAX: f32 = 100.0;
    /// Lower bound for gamma.
    pub const GAMMA_MIN: f32 = 0.20;
    /// Upper bound for gamma.
    pub const GAMMA_MAX: f32 = 3.00;
    /// Lower bound for exposure compensation in EV.
    pub const EXPOSURE_EV_MIN: f32 = -3.0;
    /// Upper bound for exposure compensation in EV.
    pub const EXPOSURE_EV_MAX: f32 = 3.0;

    /// Return `true` when every adjustment is at its identity value (render fast path).
    pub fn is_identity(&self) -> bool {
        !self.invert
            && self.color_effect == ColorEffect::Normal
            && self.brightness == 0.0
            && self.contrast == 0.0
            && self.saturation == 0.0
            && self.gamma == 1.0
            && self.exposure_ev == 0.0
    }

    /// Return a copy with out-of-range values clamped and non-finite values reset to defaults.
    pub fn clamped(self) -> Self {
        Self {
            invert: self.invert,
            color_effect: self.color_effect,
            brightness: clamp_finite(self.brightness, Self::CHANNEL_MIN, Self::CHANNEL_MAX, 0.0),
            contrast: clamp_finite(self.contrast, Self::CHANNEL_MIN, Self::CHANNEL_MAX, 0.0),
            saturation: clamp_finite(self.saturation, Self::CHANNEL_MIN, Self::CHANNEL_MAX, 0.0),
            gamma: clamp_finite(self.gamma, Self::GAMMA_MIN, Self::GAMMA_MAX, 1.0),
            exposure_ev: clamp_finite(
                self.exposure_ev,
                Self::EXPOSURE_EV_MIN,
                Self::EXPOSURE_EV_MAX,
                0.0,
            ),
        }
    }
}

impl Default for ImageAdjustments {
    fn default() -> Self {
        Self {
            invert: false,
            color_effect: ColorEffect::Normal,
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            gamma: 1.0,
            exposure_ev: 0.0,
        }
    }
}

fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// Page-change zoom and scroll lock toggles (session-only, never persisted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ZoomLockState {
    /// Preserve the current zoom level when advancing to another image (`Ctrl+K`).
    pub fix_zoom_level: bool,
    /// Preserve the current pan offset (clamped to the new image) when advancing to another image.
    pub fix_scroll_position: bool,
}

impl ZoomLockState {
    /// Return `true` when either lock is enabled.
    pub const fn any_enabled(self) -> bool {
        self.fix_zoom_level || self.fix_scroll_position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_adjustments_are_identity_and_each_field_breaks_identity() {
        let base = ImageAdjustments::default();
        assert!(base.is_identity());
        let variants = [
            ImageAdjustments {
                invert: true,
                ..base
            },
            ImageAdjustments {
                color_effect: ColorEffect::Grayscale,
                ..base
            },
            ImageAdjustments {
                brightness: 5.0,
                ..base
            },
            ImageAdjustments {
                contrast: -5.0,
                ..base
            },
            ImageAdjustments {
                saturation: 5.0,
                ..base
            },
            ImageAdjustments {
                gamma: 1.05,
                ..base
            },
            ImageAdjustments {
                exposure_ev: 0.25,
                ..base
            },
        ];
        for variant in variants {
            assert!(
                !variant.is_identity(),
                "variant should not be identity: {variant:?}"
            );
        }
        assert!(
            ImageAdjustments {
                invert: true,
                ..base
            }
            .clamped()
            .invert
        );
    }

    #[test]
    fn clamped_enforces_ranges_and_resets_non_finite_values() {
        let clamped = ImageAdjustments {
            invert: true,
            color_effect: ColorEffect::Sepia,
            brightness: 500.0,
            contrast: -500.0,
            saturation: f32::NAN,
            gamma: f32::INFINITY,
            exposure_ev: 9.0,
        }
        .clamped();
        assert_eq!(clamped.brightness, 100.0);
        assert_eq!(clamped.contrast, -100.0);
        assert_eq!(clamped.saturation, 0.0);
        assert_eq!(clamped.gamma, 1.0);
        assert_eq!(clamped.exposure_ev, 3.0);
        assert!(clamped.invert);
        assert_eq!(clamped.color_effect, ColorEffect::Sepia);
        let low = ImageAdjustments {
            gamma: 0.01,
            exposure_ev: -9.0,
            ..ImageAdjustments::default()
        }
        .clamped();
        assert_eq!(low.gamma, 0.20);
        assert_eq!(low.exposure_ev, -3.0);
    }

    #[test]
    fn zoom_lock_state_defaults_off_and_reports_any_enabled() {
        assert_eq!(
            ZoomLockState::default(),
            ZoomLockState {
                fix_zoom_level: false,
                fix_scroll_position: false
            }
        );
        assert!(!ZoomLockState::default().any_enabled());
        assert!(
            ZoomLockState {
                fix_zoom_level: true,
                fix_scroll_position: false
            }
            .any_enabled()
        );
    }
}
