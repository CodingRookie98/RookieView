// SPDX-License-Identifier: GPL-3.0-only

//! Linear-light render effect contracts and uniform packing for the WGSL pipeline.
//!
//! `OutputColorSpace` supports three output modes:
//! - `SdrSrgb`: optional HDR tone mapping + exact sRGB OETF to `Bgra8Unorm`.
//! - `Hdr10Pq`: Rec.709 -> Rec.2020 linear primaries + ST.2084 PQ encoding of absolute luminance
//!   `(bt2020_rgb * sdr_white_nits) / 10000.0` (targeting `Rgb10a2Unorm` or `Rgba16Float`).
//! - `ScRgbLinear`: Windows scRGB (`G10_NONE_P709`) where `1.0 = 80 nits`, scaled by
//!   `sdr_white_scale = sdr_white_nits / 80.0` with no `1.0` upper clamp (clamped to binary16
//!   finite range `[0.0, 65504.0]`).

use bytemuck::{Pod, Zeroable};
use rv_core::{ColorEffect, ImageAdjustments, ImageFilterKind, ToneMapOperator};

/// Windows scRGB (`DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709`) reference white luminance in nits.
/// `sdr_white_scale = 1.0` represents `80.0 nits`; `2.5` represents `200.0 nits`.
pub const SCRGB_REFERENCE_WHITE_NITS: f32 = 80.0;

/// ITU-R BT.2100 ST.2084 (PQ) peak absolute luminance in nits.
pub const PQ_MAX_LUMINANCE_NITS: f32 = 10_000.0;

/// Maximum finite positive value representable in IEEE 754 binary16 (`Rgba16Float`).
pub const F16_MAX_FINITE: f32 = 65_504.0;

/// Output color space encoded in the per-draw WGSL uniform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum OutputColorSpace {
    /// Active SDR path: optional HDR tone mapping + exact sRGB OETF to `Bgra8Unorm`.
    #[default]
    SdrSrgb = 0,
    /// Native HDR10/PQ output: Rec.709 -> Rec.2020 linear primaries + ST.2084 PQ over 10000 nits.
    Hdr10Pq = 1,
    /// Native Windows scRGB linear output: `1.0 = 80 nits`, unclipped above `1.0` up to `65504.0`.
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
    /// Display peak luminance relative to SDR white (default 1.0).
    /// Reserved for future display-referred tone mapping; does NOT divide absolute ST.2084 PQ
    /// luminance or scale `ScRgbLinear`.
    pub display_headroom: f32,
    /// SDR white luminance expressed in Windows scRGB units (`sdr_white_nits / 80.0`).
    ///
    /// Default `1.0` corresponds to `80.0 nits` (standard scRGB reference white); `2.5`
    /// corresponds to `200.0 nits`. In `ScRgbLinear`, linear `1.0` maps directly to
    /// `sdr_white_scale`. In `Hdr10Pq`, absolute luminance is
    /// `(bt2020_rgb * sdr_white_scale * 80.0) / 10000.0`.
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
    /// Return the effective SDR white luminance in nits (`sdr_white_scale * 80.0`).
    /// Non-finite or non-positive values fall back to `80.0 nits`.
    #[must_use]
    pub fn sdr_white_nits(&self) -> f32 {
        sanitize_positive(self.sdr_white_scale, 1.0) * SCRGB_REFERENCE_WHITE_NITS
    }

    /// Return a copy configured for the given SDR white luminance in nits
    /// (`sdr_white_scale = nits / 80.0`). Non-finite or non-positive values fall back to `80.0`.
    #[must_use]
    pub fn with_sdr_white_nits(mut self, nits: f32) -> Self {
        self.sdr_white_scale =
            sanitize_positive(nits, SCRGB_REFERENCE_WHITE_NITS) / SCRGB_REFERENCE_WHITE_NITS;
        self
    }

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

    #[test]
    fn sdr_white_nits_helpers_convert_consistently_with_scrgb_reference_white() {
        let default_fx = RenderEffects::default();
        assert_eq!(default_fx.sdr_white_scale, 1.0);
        assert_eq!(default_fx.sdr_white_nits(), 80.0);

        let fx_200 = default_fx.with_sdr_white_nits(200.0);
        assert!((fx_200.sdr_white_scale - 2.5).abs() < 1e-6);
        assert!((fx_200.sdr_white_nits() - 200.0).abs() < 1e-5);
        assert!((fx_200.uniform_payload(true, true).2[2] - 2.5).abs() < 1e-6);

        let invalid = default_fx.with_sdr_white_nits(f32::NAN);
        assert_eq!(invalid.sdr_white_scale, 1.0);
        assert_eq!(invalid.sdr_white_nits(), 80.0);

        let non_positive = default_fx.with_sdr_white_nits(0.0);
        assert_eq!(non_positive.sdr_white_scale, 1.0);
        assert_eq!(non_positive.sdr_white_nits(), 80.0);
    }
}
