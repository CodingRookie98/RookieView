// SPDX-License-Identifier: GPL-3.0-only
//! Image & Display top-bar panel: fit/reading/resample/transform/theme plus the v0.3.0
//! linear-light Filter, Color Effects & Adjustments, ICC Mode, HDR tone map and Exposure EV.

use gpui::{AnyElement, Context, div, prelude::*, px, rgb};
use rv_core::{
    ColorEffect, ColorManagementMode, Command, FitPolicy, ImageAdjustments, ImageFilterKind,
    ResampleFilterKind, ThemePreference, ToneMapOperator, ViewSnapshot,
};

use super::action_button;
use super::panel_controls::{button_row, section_label, segmented_track};
#[path = "panel_image_color.rs"]
pub(super) mod panel_image_color;
use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Number of clickable/visual segments in each adjustment progress track.
pub const ADJUST_TRACK_SEGMENTS: usize = 9;

/// Filter radio options in display order: (kind, element id, Fluent label key).
pub const IMAGE_FILTER_OPTIONS: [(ImageFilterKind, &str, &str); 3] = [
    (
        ImageFilterKind::None,
        "rv-img-filter-none",
        "panel-filter-none",
    ),
    (
        ImageFilterKind::Soften,
        "rv-img-filter-soften",
        "panel-filter-soften",
    ),
    (
        ImageFilterKind::SoftenAndSharpen,
        "rv-img-filter-soften-sharpen",
        "panel-filter-soften-sharpen",
    ),
];

/// Color-style radio options in display order: (effect, element id, Fluent label key).
pub const IMAGE_COLOR_EFFECT_OPTIONS: [(ColorEffect, &str, &str); 3] = [
    (
        ColorEffect::Normal,
        "rv-img-color-normal",
        "panel-color-normal",
    ),
    (
        ColorEffect::Grayscale,
        "rv-img-color-grayscale",
        "panel-color-grayscale",
    ),
    (
        ColorEffect::Sepia,
        "rv-img-color-sepia",
        "panel-color-sepia",
    ),
];

/// ICC color-management radio options: (mode, element id, Fluent label key).
pub const IMAGE_ICC_MODE_OPTIONS: [(ColorManagementMode, &str, &str); 3] = [
    (ColorManagementMode::Off, "rv-img-icc-off", "panel-icc-off"),
    (
        ColorManagementMode::Srgb,
        "rv-img-icc-srgb",
        "panel-icc-srgb",
    ),
    (
        ColorManagementMode::Monitor,
        "rv-img-icc-monitor",
        "panel-icc-monitor",
    ),
];

/// HDR to SDR tone-mapping radio options: (operator, element id, Fluent label key).
pub const IMAGE_TONE_MAP_OPTIONS: [(ToneMapOperator, &str, &str); 3] = [
    (
        ToneMapOperator::Bt2408,
        "rv-img-tone-bt2408",
        "panel-tone-map-bt2408",
    ),
    (
        ToneMapOperator::Reinhard,
        "rv-img-tone-reinhard",
        "panel-tone-map-reinhard",
    ),
    (
        ToneMapOperator::Clip,
        "rv-img-tone-clip",
        "panel-tone-map-clip",
    ),
];

/// Session-only numeric adjustment field rendered with -/+ steps and a clickable track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdjustmentField {
    Brightness,
    Contrast,
    Saturation,
    Gamma,
    ExposureEv,
}

impl AdjustmentField {
    /// Fields in the Color Effects & Adjustments section (Exposure EV lives with tone mapping).
    pub const STANDARD: [Self; 4] = [
        Self::Brightness,
        Self::Contrast,
        Self::Saturation,
        Self::Gamma,
    ];

    /// Fluent label key for this field.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Brightness => "panel-adjust-brightness",
            Self::Contrast => "panel-adjust-contrast",
            Self::Saturation => "panel-adjust-saturation",
            Self::Gamma => "panel-adjust-gamma",
            Self::ExposureEv => "panel-adjust-exposure",
        }
    }

    /// Element-id prefix shared by the step buttons and segmented track.
    pub const fn id_prefix(self) -> &'static str {
        match self {
            Self::Brightness => "rv-img-brightness",
            Self::Contrast => "rv-img-contrast",
            Self::Saturation => "rv-img-saturation",
            Self::Gamma => "rv-img-gamma",
            Self::ExposureEv => "rv-img-exposure",
        }
    }

    /// Stable element id for the - step button.
    pub const fn decrease_id(self) -> &'static str {
        match self {
            Self::Brightness => "rv-img-brightness-dec",
            Self::Contrast => "rv-img-contrast-dec",
            Self::Saturation => "rv-img-saturation-dec",
            Self::Gamma => "rv-img-gamma-dec",
            Self::ExposureEv => "rv-img-exposure-dec",
        }
    }

    /// Stable element id for the + step button.
    pub const fn increase_id(self) -> &'static str {
        match self {
            Self::Brightness => "rv-img-brightness-inc",
            Self::Contrast => "rv-img-contrast-inc",
            Self::Saturation => "rv-img-saturation-inc",
            Self::Gamma => "rv-img-gamma-inc",
            Self::ExposureEv => "rv-img-exposure-inc",
        }
    }

    /// Step increment for one -/+ click (or click on a track segment).
    pub const fn step(self) -> f32 {
        match self {
            Self::Brightness | Self::Contrast | Self::Saturation => 5.0,
            Self::Gamma => 0.05,
            Self::ExposureEv => 0.25,
        }
    }

    /// Inclusive lower bound.
    pub const fn min(self) -> f32 {
        match self {
            Self::Brightness | Self::Contrast | Self::Saturation => ImageAdjustments::CHANNEL_MIN,
            Self::Gamma => ImageAdjustments::GAMMA_MIN,
            Self::ExposureEv => ImageAdjustments::EXPOSURE_EV_MIN,
        }
    }

    /// Inclusive upper bound.
    pub const fn max(self) -> f32 {
        match self {
            Self::Brightness | Self::Contrast | Self::Saturation => ImageAdjustments::CHANNEL_MAX,
            Self::Gamma => ImageAdjustments::GAMMA_MAX,
            Self::ExposureEv => ImageAdjustments::EXPOSURE_EV_MAX,
        }
    }

    /// Identity/default value.
    pub const fn default_value(self) -> f32 {
        match self {
            Self::Brightness | Self::Contrast | Self::Saturation | Self::ExposureEv => 0.0,
            Self::Gamma => 1.0,
        }
    }

    /// Current value read from an adjustments snapshot.
    pub fn value(self, adjustments: &ImageAdjustments) -> f32 {
        match self {
            Self::Brightness => adjustments.brightness,
            Self::Contrast => adjustments.contrast,
            Self::Saturation => adjustments.saturation,
            Self::Gamma => adjustments.gamma,
            Self::ExposureEv => adjustments.exposure_ev,
        }
    }

    /// Return a copy of `adjustments` with only this field replaced.
    pub fn set_value(self, mut adjustments: ImageAdjustments, value: f32) -> ImageAdjustments {
        match self {
            Self::Brightness => adjustments.brightness = value,
            Self::Contrast => adjustments.contrast = value,
            Self::Saturation => adjustments.saturation = value,
            Self::Gamma => adjustments.gamma = value,
            Self::ExposureEv => adjustments.exposure_ev = value,
        }
        adjustments
    }

    /// Whether this field currently equals its identity value.
    pub fn is_default(self, adjustments: &ImageAdjustments) -> bool {
        (self.value(adjustments) - self.default_value()).abs() < 1e-4
    }

    /// Snap an arbitrary value to the field's step grid and bounds.
    pub fn snapped_value(self, raw: f32) -> f32 {
        let step = self.step();
        let snapped = ((raw / step).round() * step).clamp(self.min(), self.max());
        if snapped.abs() < 0.001 { 0.0 } else { snapped }
    }

    /// Apply one step in `direction` (-1 / +1), snapped and clamped through `ImageAdjustments::clamped`.
    pub fn stepped(self, adjustments: ImageAdjustments, direction: i32) -> ImageAdjustments {
        if direction == 0 {
            return adjustments.clamped();
        }
        let sign = if direction > 0 { 1.0 } else { -1.0 };
        let next = self.snapped_value(self.value(&adjustments) + self.step() * sign);
        self.set_value(adjustments, next).clamped()
    }

    /// Target value when clicking track segment `index` (evenly spaced across the full range).
    pub fn track_target_value(self, index: usize) -> f32 {
        let last = ADJUST_TRACK_SEGMENTS.saturating_sub(1).max(1) as f32;
        let fraction = index.min(ADJUST_TRACK_SEGMENTS - 1) as f32 / last;
        self.snapped_value(self.min() + fraction * (self.max() - self.min()))
    }

    /// Apply a click on track segment `index`.
    pub fn with_track_target(
        self,
        adjustments: ImageAdjustments,
        index: usize,
    ) -> ImageAdjustments {
        self.set_value(adjustments, self.track_target_value(index))
            .clamped()
    }

    /// Normalized `0.0..=1.0` fill fraction for the visual track.
    pub fn normalized_fraction(self, adjustments: &ImageAdjustments) -> f32 {
        let span = self.max() - self.min();
        if span <= 0.0 {
            return 0.0;
        }
        ((self.value(adjustments) - self.min()) / span).clamp(0.0, 1.0)
    }

    /// Number of filled track segments for the current value.
    pub fn track_filled(self, adjustments: &ImageAdjustments) -> usize {
        let fraction = self.normalized_fraction(adjustments);
        if fraction <= 0.0 {
            0
        } else {
            ((fraction * ADJUST_TRACK_SEGMENTS as f32).ceil() as usize)
                .clamp(1, ADJUST_TRACK_SEGMENTS)
        }
    }

    /// Localized-friendly numeric readout (integers signed for channels, 2 decimals for gamma/EV).
    pub fn formatted_value(self, adjustments: &ImageAdjustments) -> String {
        let value = self.value(adjustments);
        match self {
            Self::Gamma => format!("{value:.2}"),
            Self::ExposureEv => {
                if value.abs() < 1e-4 {
                    "0.00".to_owned()
                } else {
                    format!("{value:+.2}")
                }
            }
            Self::Brightness | Self::Contrast | Self::Saturation => {
                let rounded = value.round() as i32;
                if rounded > 0 {
                    format!("+{rounded}")
                } else {
                    format!("{rounded}")
                }
            }
        }
    }
}

/// Toggle the session-only Invert shortcut while preserving every other adjustment.
pub fn with_invert_toggled(adjustments: ImageAdjustments) -> ImageAdjustments {
    ImageAdjustments {
        invert: !adjustments.invert,
        ..adjustments
    }
    .clamped()
}

/// Select Normal/Grayscale/Sepia while preserving every other adjustment.
pub fn with_color_effect(adjustments: ImageAdjustments, effect: ColorEffect) -> ImageAdjustments {
    ImageAdjustments {
        color_effect: effect,
        ..adjustments
    }
    .clamped()
}

/// Whether the top-bar Image button should show its non-default adjustment indicator dot.
pub fn image_adjustments_indicator_visible(adjustments: ImageAdjustments) -> bool {
    !adjustments.is_identity()
}

/// Whether the localized Monitor ICC fallback note should be shown for the selected mode.
pub fn icc_monitor_fallback_note_visible(mode: ColorManagementMode) -> bool {
    mode == ColorManagementMode::Monitor
}

/// Render one numeric adjustment row: label + readout, -/+ steps and clickable progress track.
pub(super) fn adjustment_row(
    field: AdjustmentField,
    adjustments: ImageAdjustments,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let targets = (0..ADJUST_TRACK_SEGMENTS)
        .map(|index| {
            UiAction::Dispatch(Command::SetImageAdjustments(
                field.with_track_target(adjustments, index),
            ))
        })
        .collect();
    let controls = div()
        .flex()
        .items_center()
        .gap_1()
        .child(action_button(
            field.decrease_id(),
            tr.t("panel-adjust-decrease"),
            false,
            palette,
            UiAction::Dispatch(Command::SetImageAdjustments(field.stepped(adjustments, -1))),
            cx,
        ))
        .child(div().flex_1().child(segmented_track(
            field.id_prefix(),
            ADJUST_TRACK_SEGMENTS,
            field.track_filled(&adjustments),
            targets,
            palette,
            cx,
        )))
        .child(action_button(
            field.increase_id(),
            tr.t("panel-adjust-increase"),
            false,
            palette,
            UiAction::Dispatch(Command::SetImageAdjustments(field.stepped(adjustments, 1))),
            cx,
        ));
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_color(rgb(palette.text_muted))
                        .child(tr.t(field.label_key())),
                )
                .child(div().child(field.formatted_value(&adjustments))),
        )
        .child(controls)
        .into_any_element()
}

/// Render the complete Image & Display panel body.
pub(super) fn render_image_panel(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let adjustments = snap.effects.adjustments;
    let mut root = div()
        .id("rv-image-panel-body")
        .flex()
        .flex_col()
        .gap_2()
        .max_h(px(520.0))
        .overflow_y_scroll()
        .pr_1();

    root = root
        .child(section_label(tr.t("panel-section-fit"), palette))
        .child(button_row(vec![
            action_button(
                "rv-fit-win",
                tr.t("panel-fit-window"),
                snap.fit_policy == FitPolicy::FitWindow,
                palette,
                UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitWindow)),
                cx,
            ),
            action_button(
                "rv-fit-w",
                tr.t("panel-fit-width"),
                snap.fit_policy == FitPolicy::FitWidth,
                palette,
                UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitWidth)),
                cx,
            ),
            action_button(
                "rv-fit-h",
                tr.t("panel-fit-height"),
                snap.fit_policy == FitPolicy::FitHeight,
                palette,
                UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::FitHeight)),
                cx,
            ),
            action_button(
                "rv-fit-100",
                tr.t("panel-fit-actual"),
                snap.fit_policy == FitPolicy::ActualSize,
                palette,
                UiAction::Dispatch(Command::SetFitPolicy(FitPolicy::ActualSize)),
                cx,
            ),
            action_button(
                "rv-fit-stretch",
                tr.t("panel-fit-stretch"),
                snap.stretch_small,
                palette,
                UiAction::Dispatch(Command::ToggleStretchSmall),
                cx,
            ),
        ]))
        .child(section_label(tr.t("panel-section-reading-window"), palette))
        .child(crate::modes::render_mode_controls(snap, tr, palette, cx))
        .child(section_label(tr.t("panel-section-resample"), palette));

    let mut resample_row = Vec::new();
    for (id, key, kind) in [
        (
            "rv-res-bil",
            "panel-resample-bilinear",
            ResampleFilterKind::Bilinear,
        ),
        (
            "rv-res-bic",
            "panel-resample-bicubic",
            ResampleFilterKind::Bicubic,
        ),
        (
            "rv-res-lan",
            "panel-resample-lanczos3",
            ResampleFilterKind::Lanczos3,
        ),
    ] {
        resample_row.push(action_button(
            id,
            tr.t(key),
            snap.config.resample_filter == kind,
            palette,
            UiAction::Dispatch(Command::SetResampleFilter(kind)),
            cx,
        ));
    }
    root = root.child(button_row(resample_row));

    // Section A: persisted spatial filter (None / Soften / Soften + Sharpen).
    root = root.child(section_label(tr.t("panel-section-filter"), palette));
    let filter_buttons = IMAGE_FILTER_OPTIONS
        .iter()
        .map(|(kind, id, key)| {
            action_button(
                *id,
                tr.t(key),
                snap.config.image_filter == *kind,
                palette,
                UiAction::Dispatch(Command::SetImageFilter(*kind)),
                cx,
            )
        })
        .collect();
    root = root.child(button_row(filter_buttons));

    // Section B: session-only effects and fine adjustments with Reset + indicator dot.
    root = root.child(section_label(tr.t("panel-section-color-adjust"), palette));
    let mut effect_buttons = vec![action_button(
        "rv-img-invert",
        tr.t("panel-color-invert"),
        adjustments.invert,
        palette,
        UiAction::Dispatch(Command::SetImageAdjustments(with_invert_toggled(
            adjustments,
        ))),
        cx,
    )];
    for (effect, id, key) in IMAGE_COLOR_EFFECT_OPTIONS {
        effect_buttons.push(action_button(
            id,
            tr.t(key),
            adjustments.color_effect == effect,
            palette,
            UiAction::Dispatch(Command::SetImageAdjustments(with_color_effect(
                adjustments,
                effect,
            ))),
            cx,
        ));
    }
    root = root.child(button_row(effect_buttons));
    for field in AdjustmentField::STANDARD {
        root = root.child(adjustment_row(field, adjustments, tr, palette, cx));
    }
    root = root.child(button_row(vec![action_button(
        "rv-img-adjust-reset",
        tr.t("panel-adjust-reset"),
        false,
        palette,
        UiAction::Dispatch(Command::ResetImageAdjustments),
        cx,
    )]));
    root = root.child(panel_image_color::render_backdrop_and_channel_sections(
        snap, tr, palette, cx,
    ));

    // Section C: persisted ICC mode, Monitor fallback note, HDR tone map and Exposure EV.
    root = root
        .child(section_label(
            tr.t("panel-section-color-management"),
            palette,
        ))
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-icc-mode")),
        );
    let icc_buttons = IMAGE_ICC_MODE_OPTIONS
        .iter()
        .map(|(mode, id, key)| {
            action_button(
                *id,
                tr.t(key),
                snap.config.color_management_mode == *mode,
                palette,
                UiAction::Dispatch(Command::SetColorManagementMode(*mode)),
                cx,
            )
        })
        .collect();
    root = root.child(button_row(icc_buttons));
    if icc_monitor_fallback_note_visible(snap.config.color_management_mode) {
        root = root.child(
            div()
                .id("rv-img-icc-monitor-fallback")
                .text_color(rgb(palette.text_muted))
                .child(tr.t("panel-icc-monitor-fallback")),
        );
    }
    root = root.child(section_label(tr.t("panel-tone-map"), palette));
    let tone_buttons = IMAGE_TONE_MAP_OPTIONS
        .iter()
        .map(|(operator, id, key)| {
            action_button(
                *id,
                tr.t(key),
                snap.config.tone_map_operator == *operator,
                palette,
                UiAction::Dispatch(Command::SetToneMapOperator(*operator)),
                cx,
            )
        })
        .collect();
    root = root.child(button_row(tone_buttons));
    root = root.child(adjustment_row(
        AdjustmentField::ExposureEv,
        adjustments,
        tr,
        palette,
        cx,
    ));

    // Preserved Transform and Theme sections.
    root = root.child(section_label(tr.t("panel-section-transform"), palette));
    let transform_buttons = vec![
        action_button(
            "rv-img-ccw",
            tr.t("panel-transform-ccw"),
            false,
            palette,
            UiAction::Dispatch(Command::RotateCcw),
            cx,
        ),
        action_button(
            "rv-img-cw",
            tr.t("panel-transform-cw"),
            false,
            palette,
            UiAction::Dispatch(Command::RotateCw),
            cx,
        ),
        action_button(
            "rv-img-180",
            tr.t("panel-transform-180"),
            false,
            palette,
            UiAction::Rotate180,
            cx,
        ),
        action_button(
            "rv-img-fliph",
            tr.t("panel-transform-flip-h"),
            snap.transform.is_flip_horizontal(),
            palette,
            UiAction::Dispatch(Command::FlipHorizontal),
            cx,
        ),
        action_button(
            "rv-img-flipv",
            tr.t("panel-transform-flip-v"),
            snap.transform.is_flip_vertical(),
            palette,
            UiAction::Dispatch(Command::FlipVertical),
            cx,
        ),
        action_button(
            "rv-img-reset",
            tr.t("panel-transform-reset"),
            false,
            palette,
            UiAction::Dispatch(Command::ResetTransform),
            cx,
        ),
    ];
    root = root.child(button_row(transform_buttons));
    root = root.child(section_label(tr.t("settings-theme-label"), palette));
    let theme_buttons = [
        (
            "rv-img-theme-sys",
            "settings-theme-system",
            ThemePreference::System,
        ),
        (
            "rv-img-theme-dark",
            "settings-theme-dark",
            ThemePreference::Dark,
        ),
        (
            "rv-img-theme-light",
            "settings-theme-light",
            ThemePreference::Light,
        ),
    ]
    .into_iter()
    .map(|(id, key, theme)| {
        action_button(
            id,
            tr.t(key),
            snap.config.theme == theme,
            palette,
            UiAction::Dispatch(Command::SetTheme(theme)),
            cx,
        )
    })
    .collect();
    root.child(button_row(theme_buttons)).into_any_element()
}
