// SPDX-License-Identifier: GPL-3.0-only
//! v0.3.0 color pipeline contracts: single-buffer pixel storage, color metadata, ICC modes,
//! HDR tone-mapping operators, and IEEE 754 binary16 conversions.

use std::borrow::Cow;
use std::mem::size_of;
use std::sync::Arc;

/// Maximum ICC profile size accepted from untrusted image files (4 MiB).
pub const MAX_ICC_PROFILE_BYTES: usize = 4 * 1024 * 1024;

/// Minimum accepted manual HDR peak luminance override in cd/m² (nits).
pub const HDR_PEAK_NITS_MIN: u32 = 100;
/// Maximum accepted manual HDR peak luminance override in cd/m² (nits).
pub const HDR_PEAK_NITS_MAX: u32 = 10_000;
/// Minimum accepted manual HDR SDR white-level override in cd/m² (nits).
pub const HDR_SDR_WHITE_NITS_MIN: f32 = 80.0;
/// Maximum accepted manual HDR SDR white-level override in cd/m² (nits).
pub const HDR_SDR_WHITE_NITS_MAX: f32 = 1_000.0;

/// Canonicalize an optional `f32` into bit form so `PartialEq`/`Eq` stay reflexive and treat `-0.0 == +0.0`.
pub(crate) fn canonical_opt_f32_bits(value: Option<f32>) -> Option<u32> {
    value.map(|v| {
        if v.is_nan() {
            f32::NAN.to_bits()
        } else if v == 0.0 {
            0.0_f32.to_bits()
        } else {
            v.to_bits()
        }
    })
}

/// Validate an optional manual HDR peak luminance override, returning `None` when out of range.
pub const fn normalize_hdr_peak_nits_override(value: Option<u32>) -> Option<u32> {
    match value {
        Some(nits) if nits >= HDR_PEAK_NITS_MIN && nits <= HDR_PEAK_NITS_MAX => Some(nits),
        _ => None,
    }
}

/// Validate an optional manual SDR white-level override, returning `None` when non-finite or out of range.
pub fn normalize_hdr_sdr_white_nits_override(value: Option<f32>) -> Option<f32> {
    match value {
        Some(nits)
            if nits.is_finite()
                && (HDR_SDR_WHITE_NITS_MIN..=HDR_SDR_WHITE_NITS_MAX).contains(&nits) =>
        {
            Some(nits)
        }
        _ => None,
    }
}

/// Preferred HDR output presentation mode persisted in [`crate::AppConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HdrOutputMode {
    /// Disable native HDR output and always present SDR sRGB.
    Off,
    /// Automatically enable native HDR output when the active display supports and enables HDR.
    #[default]
    Auto,
    /// Request native HDR output when hardware/OS allows, falling back to SDR sRGB otherwise.
    On,
}

/// Effective presentation pipeline reported by the presenter for read-only HDR Settings display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ActiveHdrPipeline {
    /// Standard 8-bit SDR sRGB output or fallback.
    #[default]
    SdrSrgb,
    /// Windows scRGB extended linear float output (`Rgba16Float`, `1.0 = 80 nits`).
    ScRgbLinear,
    /// HDR10 ST.2084 PQ 10-bit output (`Rgb10a2Unorm`, BT.2020).
    Hdr10Pq,
}

/// Read-only snapshot of the active monitor's HDR capabilities and effective output pipeline.
#[derive(Debug, Clone, Default)]
pub struct HdrDisplayCapabilities {
    /// Friendly display/monitor name, when reported by the OS.
    pub display_name: Option<String>,
    /// Whether the monitor hardware supports HDR / Advanced Color.
    pub hdr_supported: bool,
    /// Whether HDR / Advanced Color is currently enabled in OS display settings.
    pub hdr_enabled: bool,
    /// Detected peak luminance in cd/m² (nits), when available.
    pub detected_peak_nits: Option<u32>,
    /// Detected SDR white reference level in cd/m² (nits), when available.
    pub detected_sdr_white_nits: Option<f32>,
    /// Currently active presentation pipeline.
    pub active_pipeline: ActiveHdrPipeline,
}

impl PartialEq for HdrDisplayCapabilities {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            display_name,
            hdr_supported,
            hdr_enabled,
            detected_peak_nits,
            detected_sdr_white_nits,
            active_pipeline,
        } = self;
        *display_name == other.display_name
            && *hdr_supported == other.hdr_supported
            && *hdr_enabled == other.hdr_enabled
            && *detected_peak_nits == other.detected_peak_nits
            && canonical_opt_f32_bits(*detected_sdr_white_nits)
                == canonical_opt_f32_bits(other.detected_sdr_white_nits)
            && *active_pipeline == other.active_pipeline
    }
}

impl Eq for HdrDisplayCapabilities {}

/// Gain map metadata standard detected in a JPEG container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GainMapStandard {
    /// ISO/TS 21496-1 binary gain map metadata (APP2 URN).
    #[default]
    Iso21496_1,
    /// Google Ultra HDR v1 XMP `hdrgm:*` metadata (APP1 XMP + optional GContainer).
    UltraHdrXmp,
    /// Both ISO/TS 21496-1 and Ultra HDR XMP metadata were detected (ISO takes precedence).
    Both,
}

/// Read-only summary of detected HDR Gain Map metadata (v0.5.0 probe-only; no synthesis yet).
#[derive(Debug, Clone, Copy, Default)]
pub struct GainMapInfo {
    /// Detected gain map metadata standard.
    pub standard: GainMapStandard,
    /// Whether the gain map carries independent RGB channels (vs single luminance channel).
    pub is_multichannel: bool,
    /// Maximum positive gain in log2 stops (`GainMapMax`), when present and finite.
    pub gain_map_max_stops: Option<f32>,
    /// Minimum display HDR capacity in log2 stops (`HDRCapacityMin`), when present and finite.
    pub hdr_capacity_min: Option<f32>,
    /// Maximum display HDR capacity in log2 stops (`HDRCapacityMax`), when present and finite.
    pub hdr_capacity_max: Option<f32>,
    /// Whether the base rendition itself is HDR (`BaseRenditionIsHDR`).
    pub base_rendition_is_hdr: bool,
    /// Whether an APP2 MPF secondary image entry was validated.
    pub has_mpf_secondary: bool,
}

impl PartialEq for GainMapInfo {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            standard,
            is_multichannel,
            gain_map_max_stops,
            hdr_capacity_min,
            hdr_capacity_max,
            base_rendition_is_hdr,
            has_mpf_secondary,
        } = self;
        *standard == other.standard
            && *is_multichannel == other.is_multichannel
            && canonical_opt_f32_bits(*gain_map_max_stops)
                == canonical_opt_f32_bits(other.gain_map_max_stops)
            && canonical_opt_f32_bits(*hdr_capacity_min)
                == canonical_opt_f32_bits(other.hdr_capacity_min)
            && canonical_opt_f32_bits(*hdr_capacity_max)
                == canonical_opt_f32_bits(other.hdr_capacity_max)
            && *base_rendition_is_hdr == other.base_rendition_is_hdr
            && *has_mpf_secondary == other.has_mpf_secondary
    }
}

impl Eq for GainMapInfo {}

/// CIE chromaticity primaries (color gamut) of an image or working color space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorPrimaries {
    /// Rec.709 / sRGB primaries (default for SDR images).
    #[default]
    Bt709,
    /// Display P3 (DCI-P3 primaries with a D65 white point).
    DisplayP3,
    /// Adobe RGB (1998).
    AdobeRgb,
    /// DCI-P3 theatrical primaries.
    DciP3,
    /// Rec.2020 / BT.2020 wide color gamut (typical for HDR10).
    Bt2020,
    /// Unrecognized or unspecified primaries; consumers fall back to sRGB.
    Unknown,
}

/// Electro-optical transfer function that maps encoded pixel values to linear light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TransferFunction {
    /// Piecewise sRGB transfer (default for SDR RGBA8 images).
    #[default]
    Srgb,
    /// Scene-referred linear light (HDR/EXR and internal Rgba16F working buffers).
    Linear,
    /// SMPTE ST 2084 Perceptual Quantizer (HDR10 / Dolby Vision base layer).
    Pq,
    /// ARIB STD-B67 Hybrid Log-Gamma.
    Hlg,
    /// Unrecognized or unspecified transfer; consumers fall back to sRGB.
    Unknown,
}

/// Static HDR metadata carried by CICP/cLLI/mDCV containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HdrMetadata {
    /// Maximum Content Light Level (MaxCLL) in cd/m², when signalled.
    pub max_cll: Option<u32>,
    /// Maximum Frame-Average Light Level (MaxFALL) in cd/m², when signalled.
    pub max_fall: Option<u32>,
    /// Mastering display peak luminance in cd/m², when signalled (mDCV).
    pub mastering_max_luminance: Option<u32>,
    /// Mastering display black luminance in units of 0.0001 cd/m², when signalled (mDCV).
    pub mastering_min_luminance: Option<u32>,
}

impl HdrMetadata {
    /// Return `true` when no HDR static metadata field is populated.
    pub fn is_empty(&self) -> bool {
        self.max_cll.is_none()
            && self.max_fall.is_none()
            && self.mastering_max_luminance.is_none()
            && self.mastering_min_luminance.is_none()
    }
}

/// Color interpretation of a decoded image's pixel buffer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColorInfo {
    /// Source color primaries.
    pub primaries: ColorPrimaries,
    /// Source transfer function.
    pub transfer: TransferFunction,
    /// Whether the source carries HDR signal (PQ/HLG or scene-referred linear highlights).
    pub is_hdr: bool,
    /// Static HDR metadata (MaxCLL/MaxFALL/mastering display), if present.
    pub hdr_metadata: Option<HdrMetadata>,
    /// Embedded ICC profile bytes from an untrusted container, if present.
    pub icc_profile: Option<Arc<[u8]>>,
    /// Human-readable ICC profile description, if the container provides one.
    pub icc_description: Option<String>,
    /// Read-only HDR Gain Map metadata summary (Ultra HDR XMP / ISO 21496-1), if detected.
    pub gain_map: Option<GainMapInfo>,
}

impl ColorInfo {
    /// Default SDR sRGB color interpretation with no embedded ICC profile or HDR metadata.
    pub fn srgb() -> Self {
        Self::default()
    }

    /// Return `true` when an embedded ICC profile is present.
    pub fn has_icc_profile(&self) -> bool {
        self.icc_profile.is_some()
    }
}

/// Single-buffer decoded pixel storage.
///
/// Every image owns exactly one of these buffers, eliminating the old dual RGBA8 + RGBA16F
/// allocation. `Rgba8` stores tightly packed, non-premultiplied RGBA8 pixels (4 bytes/pixel);
/// `Rgba16F` stores linear-light RGBA pixels as four IEEE 754 binary16 words per pixel in
/// row-major order (8 bytes/pixel), matching `wgpu::TextureFormat::Rgba16Float` layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PixelBuffer {
    /// Tightly packed RGBA8 pixels (4 bytes/pixel).
    Rgba8(Vec<u8>),
    /// Tightly packed linear RGBA binary16 pixels, four `u16` words per pixel (8 bytes/pixel).
    Rgba16F(Vec<u16>),
}

impl PixelBuffer {
    /// Exact byte length of the owned pixel buffer (4 B/px for RGBA8, 8 B/px for RGBA16F).
    pub fn byte_len(&self) -> usize {
        match self {
            Self::Rgba8(bytes) => bytes.len(),
            Self::Rgba16F(words) => words.len().saturating_mul(size_of::<u16>()),
        }
    }

    /// Borrow the RGBA8 pixel slice, or `None` when this buffer stores RGBA16F pixels.
    pub fn as_rgba8(&self) -> Option<&[u8]> {
        match self {
            Self::Rgba8(bytes) => Some(bytes),
            Self::Rgba16F(_) => None,
        }
    }

    /// Borrow the linear RGBA16F words, or `None` when this buffer stores RGBA8 pixels.
    pub fn as_rgba16f(&self) -> Option<&[u16]> {
        match self {
            Self::Rgba8(_) => None,
            Self::Rgba16F(words) => Some(words),
        }
    }

    /// Borrow RGBA8 pixels directly or produce an SDR RGBA8 fallback.
    ///
    /// `Rgba8` is returned zero-copy. `Rgba16F` is converted by clamping linear light to
    /// `[0, 1]` (NaN maps to `0`), applying the sRGB OETF to RGB, and scaling alpha linearly
    /// to `u8`. This is the CPU fallback for thumbnails and non-GPU presentation; GPU tone
    /// mapping (BT.2408/Reinhard/Clip) is applied by the render pipeline.
    pub fn to_rgba8_sdr(&self) -> Cow<'_, [u8]> {
        match self {
            Self::Rgba8(bytes) => Cow::Borrowed(bytes.as_slice()),
            Self::Rgba16F(words) => Cow::Owned(rgba16f_to_rgba8_sdr(words)),
        }
    }
}

/// ICC color management mode persisted in [`crate::AppConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorManagementMode {
    /// Skip ICC conversion and present raw pixel values unchanged.
    Off,
    /// Convert wide-gamut ICC/cICP sources to sRGB (default).
    #[default]
    Srgb,
    /// Convert to the active display's ICC space, falling back to sRGB when unavailable.
    Monitor,
}

impl ColorManagementMode {
    /// Cycle `Off -> Srgb -> Monitor -> Off` (bound to `Ctrl+Shift+I`).
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Srgb,
            Self::Srgb => Self::Monitor,
            Self::Monitor => Self::Off,
        }
    }
}

/// HDR to SDR tone-mapping operator persisted in [`crate::AppConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ToneMapOperator {
    /// BT.2408 reference knee/roll-off (default).
    #[default]
    Bt2408,
    /// Reinhard global tone mapping.
    Reinhard,
    /// Hard clip to `[0, 1]`.
    Clip,
}

/// Decode one IEEE 754 binary16 bit pattern into the nearest `f32` value.
pub fn half_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = u32::from((bits >> 10) & 0x1f);
    let mantissa = u32::from(bits & 0x03ff);
    let float_bits = if exponent == 0 {
        if mantissa == 0 {
            sign
        } else {
            // Subnormal half: normalize the mantissa into an f32 normal exponent.
            let mut normalized = mantissa;
            let mut f32_exponent = 113u32;
            while normalized & 0x0400 == 0 {
                normalized <<= 1;
                f32_exponent -= 1;
            }
            normalized &= 0x03ff;
            sign | (f32_exponent << 23) | (normalized << 13)
        }
    } else if exponent == 0x1f {
        // Infinity (mantissa == 0) and NaN payloads are preserved.
        sign | (0xff << 23) | (mantissa << 13)
    } else {
        sign | ((exponent + 112) << 23) | (mantissa << 13)
    };
    f32::from_bits(float_bits)
}

/// Convert linear RGBA16F words into sRGB-encoded RGBA8 bytes for CPU fallback paths.
pub fn rgba16f_to_rgba8_sdr(words: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(words.len());
    for pixel in words.as_chunks::<4>().0 {
        out.push(linear_half_to_srgb8(pixel[0]));
        out.push(linear_half_to_srgb8(pixel[1]));
        out.push(linear_half_to_srgb8(pixel[2]));
        out.push(linear_half_to_unorm8(pixel[3]));
    }
    out
}

fn linear_half_to_srgb8(bits: u16) -> u8 {
    let linear = clamp_linear(half_to_f32(bits));
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    to_unorm8(encoded)
}

fn linear_half_to_unorm8(bits: u16) -> u8 {
    to_unorm8(clamp_linear(half_to_f32(bits)))
}

fn clamp_linear(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

fn to_unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_to_f32_decodes_special_and_normal_values() {
        assert_eq!(half_to_f32(0x0000), 0.0);
        assert_eq!(half_to_f32(0x8000), -0.0);
        assert_eq!(half_to_f32(0x3c00), 1.0);
        assert_eq!(half_to_f32(0x4000), 2.0);
        assert_eq!(half_to_f32(0xbc00), -1.0);
        assert_eq!(half_to_f32(0x3800), 0.5);
        let smallest_subnormal = half_to_f32(0x0001);
        assert!((smallest_subnormal - 2.0_f32.powi(-24)).abs() < 1e-12);
        assert!(half_to_f32(0x7c00).is_infinite() && half_to_f32(0x7c00) > 0.0);
        assert!(half_to_f32(0xfc00).is_infinite() && half_to_f32(0xfc00) < 0.0);
        assert!(half_to_f32(0x7e00).is_nan());
    }

    #[test]
    fn rgba16f_fallback_clamps_linearly_and_applies_srgb_oetf() {
        let words = [
            0x3c00, 0x3800, 0x0000, 0x3c00, 0x4000, 0x0000, 0x0000, 0x0000, 0x7e00, 0x7c00, 0xfc00,
            0x0000,
        ];
        let bytes = rgba16f_to_rgba8_sdr(&words);
        assert_eq!(bytes.len(), 12);
        assert_eq!(&bytes[0..4], &[255, 188, 0, 255]);
        // HDR values above 1.0 clip to white; NaN maps to black; infinities clamp to 0/255.
        assert_eq!(&bytes[4..8], &[255, 0, 0, 0]);
        assert_eq!(&bytes[8..12], &[0, 255, 0, 0]);
    }

    #[test]
    fn color_management_mode_cycles_off_srgb_monitor() {
        assert_eq!(ColorManagementMode::Off.next(), ColorManagementMode::Srgb);
        assert_eq!(
            ColorManagementMode::Srgb.next(),
            ColorManagementMode::Monitor
        );
        assert_eq!(
            ColorManagementMode::Monitor.next(),
            ColorManagementMode::Off
        );
    }

    #[test]
    fn pixel_buffer_reports_exact_byte_length_and_borrows() {
        let rgba8 = PixelBuffer::Rgba8(vec![0; 4 * 3 * 2]);
        assert_eq!(rgba8.byte_len(), 24);
        assert_eq!(rgba8.as_rgba8().map(<[u8]>::len), Some(24));
        assert!(rgba8.as_rgba16f().is_none());
        assert!(matches!(rgba8.to_rgba8_sdr(), Cow::Borrowed(_)));
        let rgba16f = PixelBuffer::Rgba16F(vec![0x3c00; 4 * 3 * 2]);
        assert_eq!(rgba16f.byte_len(), 48);
        assert!(rgba16f.as_rgba8().is_none());
        assert_eq!(rgba16f.as_rgba16f().map(<[u16]>::len), Some(24));
        assert!(matches!(rgba16f.to_rgba8_sdr(), Cow::Owned(_)));
    }
}
