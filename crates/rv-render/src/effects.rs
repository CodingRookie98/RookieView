// SPDX-License-Identifier: GPL-3.0-only

//! Linear-light render effect contracts and uniform packing for the v0.3.0 WGSL pipeline.
//!
//! OutputColorSpace reserves the v0.3.1 native HDR presenter seam: SdrSrgb is active in
//! v0.3.0, while Hdr10Pq/ScRgbLinear plus display_headroom/sdr_white_scale are already packed
//! into the per-draw uniform so a future presenter only needs to supply its target surface.

use bytemuck::{Pod, Zeroable};
use rv_core::{ColorEffect, ImageAdjustments, ImageFilterKind, ToneMapOperator};

/// Output color space encoded in the per-draw WGSL uniform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum OutputColorSpace {
    /// v0.3.0 active path: optional HDR tone mapping + exact sRGB OETF to Bgra8Unorm.
    #[default]
    SdrSrgb = 0,
    /// Reserved for v0.3.1 native HDR10/PQ swapchain output.
    Hdr10Pq = 1,
    /// Reserved for v0.3.1 scene-referred linear wide-color output.
    ScRgbLinear = 2,
}

impl OutputColorSpace {
    /// All output spaces in uniform code order.
    pub const ALL: [Self; 3] = [Self::SdrSrgb, Self::Hdr10Pq, Self::ScRgbLinear];

    /// Numeric code stored in the WGSL uniform (`effects.z`).
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }
}

/// Per-frame GPU effect configuration. The default is the identity SDR fast path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderEffects {
    /// Spatial pre-filter applied after resampling and before linearization.
    pub image_filter: ImageFilterKind,
    /// Session-only linear-light color adjustments.
    pub adjustments: ImageAdjustments,
    /// HDR-to-SDR operator used when the source ColorInfo is HDR and output is SdrSrgb.
    pub tone_map_operator: ToneMapOperator,
    /// Output color-space seam (v0.3.0 active: SdrSrgb).
    pub output_color_space: OutputColorSpace,
    /// Reserved v0.3.1 display peak relative to SDR white (default 1.0).
    pub display_headroom: f32,
    /// Reserved v0.3.1 SDR white scale for HDR/linear output (default 1.0).
    pub sdr_white_scale: f32,
}

impl Default for RenderEffects {
    fn default() -> Self {
        Self {
            image_filter: ImageFilterKind::None,
            adjustments: ImageAdjustments::default(),
            tone_map_operator: ToneMapOperator::Bt2408,
            output_color_space: OutputColorSpace::SdrSrgb,
            display_headroom: 1.0,
            sdr_white_scale: 1.0,
        }
    }
}

impl RenderEffects {
    /// True when the WGSL fast path must be selected: no spatial filter, identity color
    /// adjustments and an SDR source targeting the active SdrSrgb output. Rgba8 uses the
    /// legacy raw path; Rgba16Float SDR only performs the required linear-to-sRGB OETF.
    #[must_use]
    pub fn is_fast_path(&self, source_is_hdr: bool, _source_is_float: bool) -> bool {
        self.image_filter == ImageFilterKind::None
            && self.adjustments.is_identity()
            && !source_is_hdr
            && self.output_color_space == OutputColorSpace::SdrSrgb
    }

    /// Pack the effect state into the three vec4 uniform fields consumed by shader.wgsl.
    ///
    /// * `adjustments`: (brightness/100, contrast/100, saturation/100, gamma)
    /// * `effects`: (image_filter_code, tone_map_code, output_color_space_code, flags)
    ///   flags bits: 1 invert, 2 grayscale, 4 sepia, 8 HDR source, 16 float input, 32 fast path
    /// * `hdr`: (exposure_ev, display_headroom, sdr_white_scale, 0)
    #[must_use]
    pub(crate) fn uniform_payload(
        &self,
        source_is_hdr: bool,
        source_is_float: bool,
    ) -> ([f32; 4], [f32; 4], [f32; 4]) {
        let adjustments = self.adjustments.clamped();
        let adjustment_vec = [
            adjustments.brightness / 100.0,
            adjustments.contrast / 100.0,
            adjustments.saturation / 100.0,
            adjustments.gamma,
        ];
        let filter_code = match self.image_filter {
            ImageFilterKind::None => 0.0,
            ImageFilterKind::Soften => 1.0,
            ImageFilterKind::SoftenAndSharpen => 2.0,
        };
        let tone_map_code = match self.tone_map_operator {
            ToneMapOperator::Bt2408 => 0.0,
            ToneMapOperator::Reinhard => 1.0,
            ToneMapOperator::Clip => 2.0,
        };
        let mut flags = 0u32;
        if adjustments.invert {
            flags |= 1;
        }
        match adjustments.color_effect {
            ColorEffect::Normal => {}
            ColorEffect::Grayscale => flags |= 2,
            ColorEffect::Sepia => flags |= 4,
        }
        if source_is_hdr {
            flags |= 8;
        }
        if source_is_float {
            flags |= 16;
        }
        if self.is_fast_path(source_is_hdr, source_is_float) {
            flags |= 32;
        }
        let effects_vec = [
            filter_code,
            tone_map_code,
            f32::from(self.output_color_space.code() as u16),
            flags as f32,
        ];
        let hdr_vec = [
            adjustments.exposure_ev,
            sanitize_positive(self.display_headroom, 1.0),
            sanitize_positive(self.sdr_white_scale, 1.0),
            0.0,
        ];
        (adjustment_vec, effects_vec, hdr_vec)
    }
}

fn sanitize_positive(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

/// WGSL uniform layout for one tile draw call (96 bytes, explicit vec4 padding).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub(crate) struct TileEffectUniforms {
    /// (brightness/100, contrast/100, saturation/100, gamma)
    pub adjustments: [f32; 4],
    /// (image_filter_code, tone_map_code, output_color_space_code, flags)
    pub effects: [f32; 4],
    /// (exposure_ev, display_headroom, sdr_white_scale, reserved)
    pub hdr: [f32; 4],
}

impl TileEffectUniforms {
    #[must_use]
    pub(crate) fn from_effects(
        effects: &RenderEffects,
        source_is_hdr: bool,
        source_is_float: bool,
    ) -> Self {
        let (adjustments, effect_vec, hdr) =
            effects.uniform_payload(source_is_hdr, source_is_float);
        Self {
            adjustments,
            effects: effect_vec,
            hdr,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::ColorEffect;

    #[test]
    fn output_color_space_reserves_all_three_codes_in_order() {
        assert_eq!(OutputColorSpace::default(), OutputColorSpace::SdrSrgb);
        assert_eq!(
            OutputColorSpace::ALL,
            [
                OutputColorSpace::SdrSrgb,
                OutputColorSpace::Hdr10Pq,
                OutputColorSpace::ScRgbLinear,
            ]
        );
        assert_eq!(OutputColorSpace::SdrSrgb.code(), 0);
        assert_eq!(OutputColorSpace::Hdr10Pq.code(), 1);
        assert_eq!(OutputColorSpace::ScRgbLinear.code(), 2);
    }

    #[test]
    fn default_effects_are_identity_fast_path_with_reserved_defaults() {
        let effects = RenderEffects::default();
        assert!(effects.is_fast_path(false, false));
        assert!(!effects.is_fast_path(true, false));
        assert!(effects.is_fast_path(false, true));
        let (adj, fx, hdr) = effects.uniform_payload(false, false);
        assert_eq!(adj, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(fx[0], 0.0);
        assert_eq!(fx[1], 0.0);
        assert_eq!(fx[2], 0.0);
        assert_eq!(fx[3], 32.0, "identity SDR must set the fast-path flag");
        let (_, fx_float, _) = effects.uniform_payload(false, true);
        assert_eq!(
            fx_float[3],
            (16 + 32) as f32,
            "float input + identity SDR fast path"
        );
        assert_eq!(hdr, [0.0, 1.0, 1.0, 0.0]);
        assert_eq!(effects.output_color_space, OutputColorSpace::SdrSrgb);
        assert_eq!(effects.tone_map_operator, ToneMapOperator::Bt2408);
        assert_eq!(effects.display_headroom, 1.0);
        assert_eq!(effects.sdr_white_scale, 1.0);
    }

    #[test]
    fn uniform_payload_packs_adjustments_filters_tone_mapping_and_reserved_hdr_fields() {
        let effects = RenderEffects {
            image_filter: ImageFilterKind::SoftenAndSharpen,
            adjustments: ImageAdjustments {
                invert: true,
                color_effect: ColorEffect::Sepia,
                brightness: 25.0,
                contrast: -50.0,
                saturation: 10.0,
                gamma: 2.2,
                exposure_ev: -1.5,
            },
            tone_map_operator: ToneMapOperator::Reinhard,
            output_color_space: OutputColorSpace::ScRgbLinear,
            display_headroom: 4.0,
            sdr_white_scale: 1.25,
        };
        let (adj, fx, hdr) = effects.uniform_payload(true, true);
        assert_eq!(adj, [0.25, -0.5, 0.1, 2.2]);
        assert_eq!(fx[0], 2.0, "SoftenAndSharpen code");
        assert_eq!(fx[1], 1.0, "Reinhard code");
        assert_eq!(fx[2], 2.0, "ScRgbLinear code");
        assert_eq!(
            fx[3],
            (1 + 4 + 8 + 16) as f32,
            "invert + sepia + HDR + float, no fast path"
        );
        assert_eq!(hdr, [-1.5, 4.0, 1.25, 0.0]);

        for (operator, code) in [
            (ToneMapOperator::Bt2408, 0.0),
            (ToneMapOperator::Reinhard, 1.0),
            (ToneMapOperator::Clip, 2.0),
        ] {
            let fx = RenderEffects {
                tone_map_operator: operator,
                ..RenderEffects::default()
            };
            assert_eq!(fx.uniform_payload(false, false).1[1], code);
        }
        for (filter, code) in [
            (ImageFilterKind::None, 0.0),
            (ImageFilterKind::Soften, 1.0),
            (ImageFilterKind::SoftenAndSharpen, 2.0),
        ] {
            let fx = RenderEffects {
                image_filter: filter,
                ..RenderEffects::default()
            };
            assert_eq!(fx.uniform_payload(false, false).1[0], code);
        }
        for (output, code) in [
            (OutputColorSpace::SdrSrgb, 0.0),
            (OutputColorSpace::Hdr10Pq, 1.0),
            (OutputColorSpace::ScRgbLinear, 2.0),
        ] {
            let fx = RenderEffects {
                output_color_space: output,
                ..RenderEffects::default()
            };
            let (_, fxvec, _) = fx.uniform_payload(false, false);
            assert_eq!(fxvec[2], code);
            if output == OutputColorSpace::SdrSrgb {
                assert_eq!(fxvec[3], 32.0, "identity SDR SdrSrgb keeps the fast path");
                assert!(fx.is_fast_path(false, false));
            } else {
                assert_eq!(
                    fxvec[3], 0.0,
                    "reserved output spaces disable the SdrSrgb fast path"
                );
                assert!(!fx.is_fast_path(false, false));
            }
        }
        let bad = RenderEffects {
            display_headroom: f32::NAN,
            sdr_white_scale: -2.0,
            ..RenderEffects::default()
        };
        let hdr = bad.uniform_payload(false, false).2;
        assert_eq!(hdr[1], 1.0);
        assert_eq!(hdr[2], 1.0);
    }
}
