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
use rv_core::{
    ColorChannelView, ColorEffect, ImageAdjustments, ImageFilterKind, ToneMapOperator,
    TransparencyBgMode,
};

/// 3x3 row-major identity gamut matrix.
pub(crate) const IDENTITY_GAMUT_MATRIX: [[f32; 3]; 3] =
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

const FLAG_INVERT: u32 = 1;
const FLAG_GRAYSCALE: u32 = 2;
const FLAG_SEPIA: u32 = 4;
const FLAG_HDR_SOURCE: u32 = 8;
const FLAG_FLOAT_INPUT: u32 = 16;
const FLAG_FAST_PATH: u32 = 32;
const FLAG_APPLY_MONITOR_LUT: u32 = 64;
const FLAG_HAS_GAMUT_MATRIX: u32 = 128;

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
    /// When `true` and output is [`OutputColorSpace::SdrSrgb`], sample the session's uploaded
    /// 3D monitor LUT after sRGB OETF and before transparency backdrop compositing.
    pub apply_monitor_lut: bool,
    /// Optional 3x3 row-major linear-light gamut matrix applied before adjustments.
    /// Overridden per page when [`crate::TilePixelSource::gamut_matrix`] returns `Some`.
    pub gamut_matrix: Option<[[f32; 3]; 3]>,
    /// Backdrop drawn behind transparent pixels when [`crate::RenderScene::checkerboard`] is `true`.
    pub transparency_bg_mode: TransparencyBgMode,
    /// Isolated RGBA channel inspection mode (session-only; `Alpha` bypasses backdrop and OETF).
    pub channel_view: ColorChannelView,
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
            apply_monitor_lut: false,
            gamut_matrix: None,
            transparency_bg_mode: TransparencyBgMode::Checkerboard,
            channel_view: ColorChannelView::Rgb,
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
    /// adjustments, no monitor LUT, no non-identity gamut matrix, full RGB channel view,
    /// and an SDR source targeting the active SdrSrgb output. Rgba8 uses the legacy raw path;
    /// Rgba16Float SDR only performs the required linear-to-sRGB OETF.
    #[must_use]
    pub fn is_fast_path(&self, source_is_hdr: bool, source_is_float: bool) -> bool {
        self.is_fast_path_with_gamut(source_is_hdr, source_is_float, self.gamut_matrix)
    }

    pub(crate) fn is_fast_path_with_gamut(
        &self,
        source_is_hdr: bool,
        _source_is_float: bool,
        gamut_matrix: Option<[[f32; 3]; 3]>,
    ) -> bool {
        let (_, has_gamut) = sanitize_gamut_matrix(gamut_matrix);
        self.image_filter == ImageFilterKind::None
            && self.adjustments.is_identity()
            && !source_is_hdr
            && self.output_color_space == OutputColorSpace::SdrSrgb
            && !self.apply_monitor_lut
            && !has_gamut
            && self.channel_view == ColorChannelView::Rgb
    }

    /// Pack the effect state into the three vec4 uniform fields consumed by shader.wgsl.
    ///
    /// * `adjustments`: (brightness/100, contrast/100, saturation/100, gamma)
    /// * `effects`: (image_filter_code, tone_map_code, output_color_space_code, flags)
    ///   flags bits: 1 invert, 2 grayscale, 4 sepia, 8 HDR source, 16 float input, 32 fast path,
    ///   64 apply monitor LUT, 128 has non-identity gamut matrix
    /// * `hdr`: (exposure_ev, display_headroom, sdr_white_scale, channel_view_code)
    #[cfg(test)]
    pub(crate) fn uniform_payload(
        &self,
        source_is_hdr: bool,
        source_is_float: bool,
    ) -> ([f32; 4], [f32; 4], [f32; 4]) {
        self.uniform_payload_with_gamut(source_is_hdr, source_is_float, self.gamut_matrix)
    }

    pub(crate) fn uniform_payload_with_gamut(
        &self,
        source_is_hdr: bool,
        source_is_float: bool,
        gamut_matrix: Option<[[f32; 3]; 3]>,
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
        let (_, has_gamut) = sanitize_gamut_matrix(gamut_matrix);
        let mut flags = 0u32;
        if adjustments.invert {
            flags |= FLAG_INVERT;
        }
        match adjustments.color_effect {
            ColorEffect::Normal => {}
            ColorEffect::Grayscale => flags |= FLAG_GRAYSCALE,
            ColorEffect::Sepia => flags |= FLAG_SEPIA,
        }
        if source_is_hdr {
            flags |= FLAG_HDR_SOURCE;
        }
        if source_is_float {
            flags |= FLAG_FLOAT_INPUT;
        }
        if self.apply_monitor_lut && self.output_color_space == OutputColorSpace::SdrSrgb {
            flags |= FLAG_APPLY_MONITOR_LUT;
        }
        if has_gamut {
            flags |= FLAG_HAS_GAMUT_MATRIX;
        }
        if self.is_fast_path_with_gamut(source_is_hdr, source_is_float, gamut_matrix) {
            flags |= FLAG_FAST_PATH;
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
            encode_channel_view(self.channel_view),
        ];
        (adjustment_vec, effects_vec, hdr_vec)
    }
}

pub(crate) fn sanitize_gamut_matrix(matrix: Option<[[f32; 3]; 3]>) -> ([[f32; 3]; 3], bool) {
    let Some(m) = matrix else {
        return (IDENTITY_GAMUT_MATRIX, false);
    };
    let all_finite = m
        .iter()
        .all(|row| row.iter().all(|value| value.is_finite()));
    if !all_finite {
        return (IDENTITY_GAMUT_MATRIX, false);
    }
    let is_identity = m.iter().enumerate().all(|(r, row)| {
        row.iter().enumerate().all(|(c, &value)| {
            let target = IDENTITY_GAMUT_MATRIX[r][c];
            (value - target).abs() <= 1e-6
        })
    });
    if is_identity {
        (IDENTITY_GAMUT_MATRIX, false)
    } else {
        (m, true)
    }
}

pub(crate) fn encode_backdrop_mode(enabled: bool, mode: TransparencyBgMode) -> f32 {
    if !enabled {
        return 0.0;
    }
    match mode {
        TransparencyBgMode::Checkerboard => 1.0,
        TransparencyBgMode::Black => 2.0,
        TransparencyBgMode::White => 3.0,
        TransparencyBgMode::ThemeBg => 4.0,
    }
}

pub(crate) fn encode_channel_view(view: ColorChannelView) -> f32 {
    match view {
        ColorChannelView::Rgb => 0.0,
        ColorChannelView::Red => 1.0,
        ColorChannelView::Green => 2.0,
        ColorChannelView::Blue => 3.0,
        ColorChannelView::Alpha => 4.0,
    }
}

fn sanitize_positive(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

/// WGSL uniform layout for one tile draw call (112 bytes, explicit vec4 padding).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub(crate) struct TileEffectUniforms {
    /// (brightness/100, contrast/100, saturation/100, gamma)
    pub adjustments: [f32; 4],
    /// (image_filter_code, tone_map_code, output_color_space_code, flags)
    pub effects: [f32; 4],
    /// (exposure_ev, display_headroom, sdr_white_scale, channel_view_code)
    pub hdr: [f32; 4],
    /// Scene clear color used by `TransparencyBgMode::ThemeBg`.
    pub bg_color: [f32; 4],
    /// Row 0 of optional linear 3x3 gamut matrix (`w` = 1.0 when active).
    pub gamut_row0: [f32; 4],
    /// Row 1 of optional linear 3x3 gamut matrix.
    pub gamut_row1: [f32; 4],
    /// Row 2 of optional linear 3x3 gamut matrix.
    pub gamut_row2: [f32; 4],
}

impl TileEffectUniforms {
    #[must_use]
    pub(crate) fn from_effects_with_scene(
        effects: &RenderEffects,
        source_is_hdr: bool,
        source_is_float: bool,
        gamut_matrix: Option<[[f32; 3]; 3]>,
        clear_color: [f32; 4],
    ) -> Self {
        let (adjustments, effect_vec, hdr) =
            effects.uniform_payload_with_gamut(source_is_hdr, source_is_float, gamut_matrix);
        let (matrix, has_gamut) = sanitize_gamut_matrix(gamut_matrix);
        Self {
            adjustments,
            effects: effect_vec,
            hdr,
            bg_color: clear_color,
            gamut_row0: [
                matrix[0][0],
                matrix[0][1],
                matrix[0][2],
                if has_gamut { 1.0 } else { 0.0 },
            ],
            gamut_row1: [matrix[1][0], matrix[1][1], matrix[1][2], 0.0],
            gamut_row2: [matrix[2][0], matrix[2][1], matrix[2][2], 0.0],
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
            ..RenderEffects::default()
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

    #[test]
    fn lut_gamut_and_channel_view_break_fast_path_and_pack_uniforms() {
        let base = RenderEffects::default();
        assert!(base.is_fast_path(false, false));

        // Explicit identity gamut matrix preserves the fast path; non-finite falls back to identity.
        let id_fx = RenderEffects {
            gamut_matrix: Some(IDENTITY_GAMUT_MATRIX),
            ..base
        };
        assert!(id_fx.is_fast_path(false, false));
        let nan_fx = RenderEffects {
            gamut_matrix: Some([[f32::NAN, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
            ..base
        };
        assert!(nan_fx.is_fast_path(false, false));

        // Non-identity gamut matrix clears fast path and sets bit 128.
        let p3_fx = RenderEffects {
            gamut_matrix: Some([
                [1.2249, -0.2249, 0.0],
                [-0.0421, 1.0421, 0.0],
                [-0.0196, -0.0786, 1.0983],
            ]),
            ..base
        };
        assert!(!p3_fx.is_fast_path(false, false));
        assert_eq!(p3_fx.uniform_payload(false, false).1[3], 128.0);

        // apply_monitor_lut clears fast path and sets bit 64 only for SdrSrgb.
        let lut_fx = RenderEffects {
            apply_monitor_lut: true,
            ..base
        };
        assert!(!lut_fx.is_fast_path(false, false));
        assert_eq!(lut_fx.uniform_payload(false, false).1[3], 64.0);
        let lut_scrgb = RenderEffects {
            output_color_space: OutputColorSpace::ScRgbLinear,
            ..lut_fx
        };
        assert_eq!(lut_scrgb.uniform_payload(false, false).1[3], 0.0);

        // Non-RGB channel view clears fast path and packs code into hdr.w.
        for (view, code) in [
            (ColorChannelView::Rgb, 0.0),
            (ColorChannelView::Red, 1.0),
            (ColorChannelView::Green, 2.0),
            (ColorChannelView::Blue, 3.0),
            (ColorChannelView::Alpha, 4.0),
        ] {
            let fx = RenderEffects {
                channel_view: view,
                ..base
            };
            assert_eq!(fx.is_fast_path(false, false), view == ColorChannelView::Rgb);
            assert_eq!(fx.uniform_payload(false, false).2[3], code);
        }

        // Backdrop mode encoding returns 0 when disabled and 1..=4 when enabled.
        assert_eq!(encode_backdrop_mode(false, TransparencyBgMode::White), 0.0);
        assert_eq!(
            encode_backdrop_mode(true, TransparencyBgMode::Checkerboard),
            1.0
        );
        assert_eq!(encode_backdrop_mode(true, TransparencyBgMode::Black), 2.0);
        assert_eq!(encode_backdrop_mode(true, TransparencyBgMode::White), 3.0);
        assert_eq!(encode_backdrop_mode(true, TransparencyBgMode::ThemeBg), 4.0);
    }
}
