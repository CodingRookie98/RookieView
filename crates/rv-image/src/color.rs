// SPDX-License-Identifier: GPL-3.0-only
//! Color-management engine for rv-image.
//!
//! * Untrusted embedded ICC profiles are size-capped at 4 MiB and parsed behind
//!   catch_unwind; malformed or oversized profiles fail closed to srgb.
//! * SDR conversion uses moxcms 8-bit transforms (Off / Srgb / Monitor), with
//!   the monitor profile optional and srgb fallback when it is absent or invalid.
//! * Container color metadata parsers (PNG cICP/cLLI/mDCV and AVIF colr/clli/mdcv)
//!   are total, bounded scanners shared with the fuzz_icc_cicp target.
//! * Floating-point helpers convert linear RGBA f32 to IEEE 754 binary16 for
//!   PixelBuffer::Rgba16F.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use moxcms::{
    CicpColorPrimaries, CicpProfile, ColorProfile, Layout, MatrixCoefficients, ProfileText,
    RenderingIntent, ToneReprCurve, TransferCharacteristics, TransformOptions,
};
use rv_core::{
    ColorInfo, ColorManagementMode, ColorPrimaries, MAX_ICC_PROFILE_BYTES, TransferFunction,
    half_to_f32,
};

pub use crate::color_metadata::{
    AvifColorMetadata, CicpFields, PngColorMetadata, map_cicp_primaries, map_cicp_transfer,
    parse_avif_color_metadata, parse_png_color_metadata, tiff_icc_profile,
};
pub(crate) use crate::color_metadata::{extract_png_icc_chunk, parse_png_header};
pub const ICC_PROFILE_LIMIT_BYTES: usize = MAX_ICC_PROFILE_BYTES;

/// Failure while validating or transforming untrusted color metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorError {
    /// Embedded ICC profile exceeds the 4 MiB security cap.
    ProfileTooLarge { bytes: usize, limit: usize },
    /// ICC profile bytes were rejected by the CMS parser.
    InvalidProfile(String),
    /// Pixel buffer or CMS transform is not usable.
    Transform(String),
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProfileTooLarge { bytes, limit } => {
                write!(
                    f,
                    "ICC profile is {bytes} bytes, exceeding the {limit}-byte limit"
                )
            }
            Self::InvalidProfile(reason) => write!(f, "invalid ICC profile: {reason}"),
            Self::Transform(reason) => write!(f, "color transform failed: {reason}"),
        }
    }
}

impl std::error::Error for ColorError {}

/// Result of applying color management to an SDR RGBA8 buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTransformOutcome {
    /// ColorManagementMode::Off: pixels are untouched.
    BypassedOff,
    /// Source already matched the target srgb working space; pixels are untouched.
    UnchangedSrgb,
    /// Wide-gamut/ICC source converted to srgb.
    ConvertedSrgb,
    /// Source converted to the supplied valid monitor profile.
    ConvertedMonitor,
    /// Monitor mode requested but no valid monitor ICC was available; fell back to srgb.
    MonitorFallbackSrgb,
    /// Embedded ICC was oversized or malformed; pixels were left as-is (srgb fallback).
    FallbackSrgb,
}

/// Report returned by apply_color_management_rgba8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorTransformReport {
    pub outcome: ColorTransformOutcome,
    pub warning: Option<String>,
}

impl ColorTransformReport {
    fn plain(outcome: ColorTransformOutcome) -> Self {
        Self {
            outcome,
            warning: None,
        }
    }

    fn warned(outcome: ColorTransformOutcome, warning: impl Into<String>) -> Self {
        Self {
            outcome,
            warning: Some(warning.into()),
        }
    }
}

/// Validated ICC profile plus the untrusted bytes it was parsed from.
#[derive(Debug, Clone)]
pub struct GuardedIccProfile {
    profile: ColorProfile,
    bytes: Arc<[u8]>,
    description: Option<String>,
}

impl GuardedIccProfile {
    /// Raw validated ICC bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Human-readable profile description, when the ICC desc tag is present.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Parsed CMS profile (validated, bounded input).
    pub fn profile(&self) -> &ColorProfile {
        &self.profile
    }

    /// Color interpretation inferred from the ICC profile.
    pub fn color_info(&self) -> ColorInfo {
        let desc = self.description.as_deref();
        let primaries = primaries_from_profile(&self.profile, desc);
        let transfer = transfer_from_profile(&self.profile, desc);
        ColorInfo {
            primaries,
            transfer,
            is_hdr: matches!(transfer, TransferFunction::Pq | TransferFunction::Hlg)
                || desc.is_some_and(description_indicates_hdr),
            hdr_metadata: None,
            icc_profile: Some(Arc::clone(&self.bytes)),
            icc_description: self.description.clone(),
            gain_map: None,
        }
    }

    /// Whether this profile is a plain matrix/TRC sRGB profile (D65 Rec.709 primaries +
    /// the IEC 61966-2-1 transfer curve), which is already the sRGB working space.
    pub fn is_srgb(&self) -> bool {
        profile_is_srgb(&self.profile)
    }
}

/// Parse an untrusted ICC profile with the 4 MiB cap and panic isolation.
pub fn parse_icc_profile(bytes: &[u8]) -> Result<GuardedIccProfile, ColorError> {
    if bytes.len() > ICC_PROFILE_LIMIT_BYTES {
        return Err(ColorError::ProfileTooLarge {
            bytes: bytes.len(),
            limit: ICC_PROFILE_LIMIT_BYTES,
        });
    }
    if bytes.is_empty() {
        return Err(ColorError::InvalidProfile("empty profile".to_owned()));
    }
    let parsed = catch_unwind(AssertUnwindSafe(|| ColorProfile::new_from_slice(bytes)))
        .map_err(|_| ColorError::InvalidProfile("CMS parser panicked".to_owned()))?;
    let profile = parsed.map_err(|err| ColorError::InvalidProfile(err.to_string()))?;
    let description = profile_text(&profile.description);
    Ok(GuardedIccProfile {
        profile,
        bytes: Arc::from(bytes),
        description,
    })
}

fn profile_text(text: &Option<ProfileText>) -> Option<String> {
    match text.as_ref()? {
        ProfileText::PlainString(value) => non_empty(value.clone()),
        ProfileText::Localizable(items) => {
            items.first().and_then(|item| non_empty(item.value.clone()))
        }
        ProfileText::Description(desc) => {
            non_empty(desc.ascii_string.clone()).or_else(|| non_empty(desc.unicode_string.clone()))
        }
    }
}

fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn description_indicates_hdr(description: &str) -> bool {
    let lower = description.to_ascii_lowercase();
    lower.contains("hdr")
        || lower.contains("pq")
        || lower.contains("hlg")
        || lower.contains("smpte2084")
        || lower.contains("smpte st 2084")
}

fn primaries_from_cicp(primaries: CicpColorPrimaries) -> ColorPrimaries {
    match primaries {
        CicpColorPrimaries::Bt709
        | CicpColorPrimaries::Bt470Bg
        | CicpColorPrimaries::Bt601
        | CicpColorPrimaries::Smpte240 => ColorPrimaries::Bt709,
        CicpColorPrimaries::Bt2020 => ColorPrimaries::Bt2020,
        CicpColorPrimaries::Smpte432 => ColorPrimaries::DisplayP3,
        CicpColorPrimaries::Smpte431 => ColorPrimaries::DciP3,
        _ => ColorPrimaries::Unknown,
    }
}

fn transfer_from_cicp(transfer: TransferCharacteristics) -> TransferFunction {
    match transfer {
        TransferCharacteristics::Srgb
        | TransferCharacteristics::Bt709
        | TransferCharacteristics::Bt601
        | TransferCharacteristics::Bt202010bit
        | TransferCharacteristics::Bt202012bit
        | TransferCharacteristics::Iec61966 => TransferFunction::Srgb,
        TransferCharacteristics::Linear => TransferFunction::Linear,
        TransferCharacteristics::Smpte2084 => TransferFunction::Pq,
        TransferCharacteristics::Hlg => TransferFunction::Hlg,
        _ => TransferFunction::Unknown,
    }
}

fn primaries_from_profile(profile: &ColorProfile, description: Option<&str>) -> ColorPrimaries {
    // Human-readable descriptions disambiguate Display P3 (SMPTE EG 432-1) from DCI-P3;
    // some stock ICC encoders write an ambiguous SMPTE 431 CICP tag into Display P3 profiles.
    let lower = description.unwrap_or_default().to_ascii_lowercase();
    let from_description = if lower.contains("adobe rgb") || lower.contains("adobergb") {
        Some(ColorPrimaries::AdobeRgb)
    } else if lower.contains("display p3") || lower.contains("p3-d65") || lower.contains("p3 d65") {
        Some(ColorPrimaries::DisplayP3)
    } else if lower.contains("dci-p3") || lower.contains("dci p3") || lower.contains("p3-dci") {
        Some(ColorPrimaries::DciP3)
    } else if lower.contains("rec.2020") || lower.contains("rec2020") || lower.contains("bt.2020") {
        Some(ColorPrimaries::Bt2020)
    } else if lower.contains("srgb") || lower.contains("rec.709") || lower.contains("bt.709") {
        Some(ColorPrimaries::Bt709)
    } else {
        None
    };
    if let Some(primaries) = from_description {
        return primaries;
    }
    if let Some(cicp) = profile.cicp {
        let mapped = primaries_from_cicp(cicp.color_primaries);
        if mapped != ColorPrimaries::Unknown {
            return mapped;
        }
    }
    ColorPrimaries::Unknown
}

fn transfer_from_profile(profile: &ColorProfile, description: Option<&str>) -> TransferFunction {
    if let Some(cicp) = profile.cicp {
        let mapped = transfer_from_cicp(cicp.transfer_characteristics);
        if mapped != TransferFunction::Unknown {
            return mapped;
        }
    }
    let lower = description.unwrap_or_default().to_ascii_lowercase();
    if lower.contains("smpte2084") || lower.contains("smpte st 2084") || lower.contains(" pq") {
        TransferFunction::Pq
    } else if lower.contains("hlg") {
        TransferFunction::Hlg
    } else if lower.contains("linear") {
        TransferFunction::Linear
    } else {
        TransferFunction::Srgb
    }
}

/// Build a fallback-safe ColorInfo from untrusted embedded ICC bytes.
pub fn color_info_from_icc_bytes(icc: &[u8]) -> ColorInfo {
    match parse_icc_profile(icc) {
        Ok(guarded) => guarded.color_info(),
        Err(error) => {
            log::warn!("ignoring untrusted ICC profile: {error}");
            ColorInfo::srgb()
        }
    }
}

/// Build a ColorInfo from optional ICC bytes plus parsed AVIF metadata.
pub fn avif_color_info(metadata: &AvifColorMetadata) -> ColorInfo {
    let mut info = if let Some(icc) = metadata.icc_profile.as_deref() {
        color_info_from_icc_bytes(icc)
    } else if let Some(nclx) = metadata.nclx {
        nclx.color_info()
    } else {
        ColorInfo::srgb()
    };
    if !metadata.hdr.is_empty() {
        info.hdr_metadata = Some(metadata.hdr);
    }
    info
}

/// Build a ColorInfo from PNG cICP/cLLI/mDCV plus the decoder's iCCP bytes.
/// Valid ICC takes precedence for primaries/transfer; HDR static metadata is always retained.
pub fn png_color_info(embedded_icc: Option<&[u8]>, metadata: &PngColorMetadata) -> ColorInfo {
    let mut info = if let Some(icc) = embedded_icc {
        color_info_from_icc_bytes(icc)
    } else if let Some(cicp) = metadata.cicp {
        cicp.color_info()
    } else {
        ColorInfo::srgb()
    };
    if let Some(cicp) = metadata.cicp {
        if info.icc_profile.is_none() {
            let from_cicp = cicp.color_info();
            info.primaries = from_cicp.primaries;
            info.transfer = from_cicp.transfer;
            info.is_hdr = from_cicp.is_hdr;
        } else if matches!(info.primaries, ColorPrimaries::Unknown) {
            info.primaries = map_cicp_primaries(cicp.primaries);
            if matches!(info.transfer, TransferFunction::Unknown) {
                info.transfer = map_cicp_transfer(cicp.transfer);
            }
            info.is_hdr |= matches!(
                map_cicp_transfer(cicp.transfer),
                TransferFunction::Pq | TransferFunction::Hlg
            );
        }
    }
    if !metadata.hdr.is_empty() {
        info.hdr_metadata = Some(metadata.hdr);
    }
    info
}

fn to_cicp_primaries(primaries: ColorPrimaries) -> Option<CicpColorPrimaries> {
    match primaries {
        ColorPrimaries::Bt709 => Some(CicpColorPrimaries::Bt709),
        ColorPrimaries::DisplayP3 => Some(CicpColorPrimaries::Smpte432),
        ColorPrimaries::DciP3 => Some(CicpColorPrimaries::Smpte431),
        ColorPrimaries::Bt2020 => Some(CicpColorPrimaries::Bt2020),
        ColorPrimaries::AdobeRgb | ColorPrimaries::Unknown => None,
    }
}

fn to_cicp_transfer(transfer: TransferFunction) -> Option<TransferCharacteristics> {
    match transfer {
        TransferFunction::Srgb => Some(TransferCharacteristics::Srgb),
        TransferFunction::Linear => Some(TransferCharacteristics::Linear),
        TransferFunction::Pq => Some(TransferCharacteristics::Smpte2084),
        TransferFunction::Hlg => Some(TransferCharacteristics::Hlg),
        TransferFunction::Unknown => None,
    }
}

fn source_profile_from_color_info(color: &ColorInfo) -> Result<Option<ColorProfile>, ColorError> {
    if let Some(icc) = color.icc_profile.as_deref() {
        let guarded = parse_icc_profile(icc)?;
        if guarded.is_srgb() {
            return Ok(None);
        }
        return Ok(Some(guarded.profile));
    }
    match color.primaries {
        ColorPrimaries::AdobeRgb => Ok(Some(ColorProfile::new_adobe_rgb())),
        ColorPrimaries::Bt709
            if matches!(
                color.transfer,
                TransferFunction::Srgb | TransferFunction::Unknown
            ) =>
        {
            Ok(None)
        }
        ColorPrimaries::Unknown => Ok(None),
        primaries => {
            let Some(prim) = to_cicp_primaries(primaries) else {
                return Ok(None);
            };
            let Some(transfer) = to_cicp_transfer(color.transfer) else {
                return Ok(None);
            };
            Ok(Some(ColorProfile::new_from_cicp(CicpProfile {
                color_primaries: prim,
                transfer_characteristics: transfer,
                matrix_coefficients: MatrixCoefficients::Identity,
                full_range: true,
            })))
        }
    }
}

fn xyz_close(a: moxcms::Xyzd, b: moxcms::Xyzd) -> bool {
    (a.x - b.x).abs() <= 0.002 && (a.y - b.y).abs() <= 0.002 && (a.z - b.z).abs() <= 0.002
}

fn tone_curve_matches_srgb(curve: &ToneReprCurve) -> bool {
    let Ok(evaluator) = curve.make_linear_evaluator() else {
        return false;
    };
    for encoded in [0.0f32, 0.02, 0.04, 0.1, 0.25, 0.5, 0.75, 1.0] {
        let expected = if encoded <= 0.04045 {
            encoded / 12.92
        } else {
            ((encoded + 0.055) / 1.055).powf(2.4)
        };
        let actual = evaluator.evaluate_value(encoded);
        if !actual.is_finite() || (actual - expected).abs() > 0.004 {
            return false;
        }
    }
    true
}

fn profile_is_srgb(profile: &ColorProfile) -> bool {
    let srgb = ColorProfile::new_srgb();
    profile.color_space == srgb.color_space
        && profile.pcs == srgb.pcs
        && xyz_close(profile.red_colorant, srgb.red_colorant)
        && xyz_close(profile.green_colorant, srgb.green_colorant)
        && xyz_close(profile.blue_colorant, srgb.blue_colorant)
        && (profile.lut_a_to_b_perceptual.is_none()
            && profile.lut_a_to_b_colorimetric.is_none()
            && profile.lut_a_to_b_saturation.is_none()
            && profile.lut_b_to_a_perceptual.is_none()
            && profile.lut_b_to_a_colorimetric.is_none()
            && profile.lut_b_to_a_saturation.is_none()
            && profile.gamut.is_none())
        && profile
            .red_trc
            .as_ref()
            .is_some_and(tone_curve_matches_srgb)
        && profile
            .green_trc
            .as_ref()
            .is_some_and(tone_curve_matches_srgb)
        && profile
            .blue_trc
            .as_ref()
            .is_some_and(tone_curve_matches_srgb)
}

/// Fast-path predicate shared by GPU, CPU fallback and thumbnail color management:
/// plain sRGB or a recognized matrix/TRC sRGB ICC needs no source transform.
#[must_use]
pub fn is_srgb_unchanged_color(color: &ColorInfo) -> bool {
    if color.is_hdr {
        return false;
    }
    match color.icc_profile.as_deref() {
        Some(icc) => parse_icc_profile(icc).is_ok_and(|guarded| guarded.is_srgb()),
        None => {
            color.primaries == ColorPrimaries::Bt709
                && matches!(
                    color.transfer,
                    TransferFunction::Srgb | TransferFunction::Unknown
                )
        }
    }
}

fn transform_rgba8_cms(
    pixels: &mut [u8],
    source: &ColorProfile,
    target: &ColorProfile,
) -> Result<(), ColorError> {
    let options = TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        ..Default::default()
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transform =
            source.create_transform_8bit(Layout::Rgba, target, Layout::Rgba, options)?;
        let mut out = vec![0u8; pixels.len()];
        transform.transform(pixels, &mut out)?;
        pixels.copy_from_slice(&out);
        Ok::<(), moxcms::CmsError>(())
    }));
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(ColorError::Transform(err.to_string())),
        Err(_) => Err(ColorError::Transform("CMS transform panicked".to_owned())),
    }
}

/// Apply SDR color management to tightly packed RGBA8 pixels.
pub fn apply_color_management_rgba8(
    pixels: &mut [u8],
    color: &ColorInfo,
    mode: ColorManagementMode,
    monitor_icc: Option<&[u8]>,
) -> ColorTransformReport {
    if mode == ColorManagementMode::Off {
        return ColorTransformReport::plain(ColorTransformOutcome::BypassedOff);
    }
    if !pixels.len().is_multiple_of(4) {
        return ColorTransformReport::warned(
            ColorTransformOutcome::FallbackSrgb,
            "color transform skipped: RGBA8 buffer length is not a multiple of 4",
        );
    }
    let srgb = ColorProfile::new_srgb();
    let (target, target_outcome): (ColorProfile, ColorTransformOutcome) = match mode {
        ColorManagementMode::Off => {
            return ColorTransformReport::plain(ColorTransformOutcome::BypassedOff);
        }
        ColorManagementMode::Srgb => (srgb.clone(), ColorTransformOutcome::ConvertedSrgb),
        ColorManagementMode::Monitor => match monitor_icc {
            Some(bytes) => match parse_icc_profile(bytes) {
                Ok(guarded) => (guarded.profile, ColorTransformOutcome::ConvertedMonitor),
                Err(error) => {
                    let warning = format!("monitor ICC unusable, falling back to srgb: {error}");
                    log::warn!("{warning}");
                    return finish_to_srgb(pixels, color, &srgb, Some(warning));
                }
            },
            None => {
                let warning = "no monitor ICC profile available, falling back to srgb".to_owned();
                log::warn!("{warning}");
                return finish_to_srgb(pixels, color, &srgb, Some(warning));
            }
        },
    };
    let source = match source_profile_from_color_info(color) {
        Ok(profile) => profile,
        Err(error) => {
            let warning = format!("embedded ICC rejected, using srgb fallback: {error}");
            log::warn!("{warning}");
            return ColorTransformReport::warned(ColorTransformOutcome::FallbackSrgb, warning);
        }
    };
    let Some(source) = source else {
        if target_outcome == ColorTransformOutcome::ConvertedMonitor {
            return apply_srgb_source_to_monitor(pixels, &srgb, &target);
        }
        return ColorTransformReport::plain(ColorTransformOutcome::UnchangedSrgb);
    };
    match transform_rgba8_cms(pixels, &source, &target) {
        Ok(()) => {
            if target_outcome == ColorTransformOutcome::ConvertedMonitor {
                ColorTransformReport::plain(ColorTransformOutcome::ConvertedMonitor)
            } else {
                ColorTransformReport::plain(ColorTransformOutcome::ConvertedSrgb)
            }
        }
        Err(error) => {
            let warning = format!("color transform failed, using srgb fallback: {error}");
            log::warn!("{warning}");
            ColorTransformReport::warned(ColorTransformOutcome::FallbackSrgb, warning)
        }
    }
}

fn finish_to_srgb(
    pixels: &mut [u8],
    color: &ColorInfo,
    srgb: &ColorProfile,
    warning: Option<String>,
) -> ColorTransformReport {
    let source = source_profile_from_color_info(color);
    match source {
        Ok(Some(source)) => match transform_rgba8_cms(pixels, &source, srgb) {
            Ok(()) => ColorTransformReport {
                outcome: ColorTransformOutcome::MonitorFallbackSrgb,
                warning,
            },
            Err(error) => {
                let warning = format!("color transform failed, using srgb fallback: {error}");
                log::warn!("{warning}");
                ColorTransformReport::warned(ColorTransformOutcome::FallbackSrgb, warning)
            }
        },
        Ok(None) => ColorTransformReport {
            outcome: ColorTransformOutcome::MonitorFallbackSrgb,
            warning,
        },
        Err(error) => {
            let warning = format!("embedded ICC rejected, using srgb fallback: {error}");
            log::warn!("{warning}");
            ColorTransformReport::warned(ColorTransformOutcome::FallbackSrgb, warning)
        }
    }
}

fn apply_srgb_source_to_monitor(
    pixels: &mut [u8],
    srgb: &ColorProfile,
    monitor: &ColorProfile,
) -> ColorTransformReport {
    match transform_rgba8_cms(pixels, srgb, monitor) {
        Ok(()) => ColorTransformReport::plain(ColorTransformOutcome::ConvertedMonitor),
        Err(error) => {
            let warning = format!("monitor color transform failed, using srgb fallback: {error}");
            log::warn!("{warning}");
            ColorTransformReport::warned(ColorTransformOutcome::FallbackSrgb, warning)
        }
    }
}

/// Effective ColorInfo for an RGBA8 SDR thumbnail/fallback buffer derived from a
/// linear Rgba16F source: linearization + sRGB OETF already happened, so bytes are sRGB-encoded
/// in the source primaries and the original ICC/transfer no longer describes them.
#[must_use]
pub fn srgb_encoded_fallback_color_info(source: &ColorInfo) -> ColorInfo {
    ColorInfo {
        primaries: source.primaries,
        transfer: TransferFunction::Srgb,
        is_hdr: false,
        hdr_metadata: None,
        icc_profile: None,
        icc_description: None,
        gain_map: None,
    }
}

/// Return the linear-light 3x3 row-major matrix converting `primaries` into Rec.709/sRGB.
/// Returns `None` when the source is already Rec.709 or unspecified.
#[must_use]
pub fn primaries_to_rec709_matrix(primaries: ColorPrimaries) -> Option<[[f32; 3]; 3]> {
    match primaries {
        ColorPrimaries::DisplayP3 | ColorPrimaries::DciP3 => Some([
            [1.224_940_1, -0.224_940_1, 0.0],
            [-0.042_056_9, 1.042_056_9, 0.0],
            [-0.019_637_6, -0.078_636_1, 1.098_273_7],
        ]),
        ColorPrimaries::AdobeRgb => Some([
            [1.398_355_8, -0.398_355_8, 0.0],
            [-0.042_057_2, 1.042_057_2, 0.0],
            [0.0, 0.0, 1.0],
        ]),
        ColorPrimaries::Bt2020 => Some([
            [1.660_491, -0.587_641_1, -0.072_849_9],
            [-0.124_550_5, 1.132_899_9, -0.008_349_4],
            [-0.018_150_8, -0.100_578_9, 1.118_729_7],
        ]),
        ColorPrimaries::Bt709 | ColorPrimaries::Unknown => None,
    }
}

/// Bake an sRGB -> monitor ICC 3D LUT (`size^3` lattice, `r` fastest, `g` middle, `b` slowest)
/// into IEEE 754 binary16 RGBA words (`alpha = 1.0`) suitable for GPU `Rgba16Float` 3D textures.
///
/// The monitor ICC profile is subject to the 4 MiB cap and parsed/transformed inside
/// `catch_unwind` using `moxcms::ColorProfile::create_transform_f32`.
///
/// # Errors
///
/// Returns [`ColorError::ProfileTooLarge`] / [`ColorError::InvalidProfile`] when the monitor
/// profile is rejected, or [`ColorError::Transform`] when `size` is outside `2..=128` or CMS
/// transform creation/execution fails.
pub fn bake_srgb_to_monitor_lut_3d_rgba16f(
    monitor_icc: &[u8],
    size: u32,
) -> Result<Vec<u16>, ColorError> {
    const MIN_LUT_SIZE: u32 = 2;
    const MAX_LUT_SIZE: u32 = 128;
    if !(MIN_LUT_SIZE..=MAX_LUT_SIZE).contains(&size) {
        return Err(ColorError::Transform(format!(
            "invalid 3D LUT size {size}: must be in {MIN_LUT_SIZE}..={MAX_LUT_SIZE}"
        )));
    }
    let guarded = parse_icc_profile(monitor_icc)?;
    let side = size as usize;
    let voxel_count = side
        .checked_mul(side)
        .and_then(|v| v.checked_mul(side))
        .ok_or_else(|| ColorError::Transform("3D LUT voxel count overflow".to_owned()))?;
    let rgb_len = voxel_count
        .checked_mul(3)
        .ok_or_else(|| ColorError::Transform("3D LUT RGB buffer overflow".to_owned()))?;
    let rgba_len = voxel_count
        .checked_mul(4)
        .ok_or_else(|| ColorError::Transform("3D LUT RGBA buffer overflow".to_owned()))?;

    let mut src_rgb = Vec::new();
    src_rgb
        .try_reserve_exact(rgb_len)
        .map_err(|err| ColorError::Transform(format!("failed to allocate 3D LUT input: {err}")))?;
    let denom = (size - 1) as f32;
    for b in 0..size {
        let bf = b as f32 / denom;
        for g in 0..size {
            let gf = g as f32 / denom;
            for r in 0..size {
                src_rgb.push(r as f32 / denom);
                src_rgb.push(gf);
                src_rgb.push(bf);
            }
        }
    }

    let mut dst_rgb = Vec::new();
    dst_rgb
        .try_reserve_exact(rgb_len)
        .map_err(|err| ColorError::Transform(format!("failed to allocate 3D LUT output: {err}")))?;
    dst_rgb.resize(rgb_len, 0.0_f32);

    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        ..Default::default()
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transform =
            srgb.create_transform_f32(Layout::Rgb, &guarded.profile, Layout::Rgb, options)?;
        transform.transform(&src_rgb, &mut dst_rgb)?;
        Ok::<(), moxcms::CmsError>(())
    }));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return Err(ColorError::Transform(err.to_string())),
        Err(_) => {
            return Err(ColorError::Transform(
                "CMS 3D LUT transform panicked".to_owned(),
            ));
        }
    }

    let mut out = Vec::new();
    out.try_reserve_exact(rgba_len).map_err(|err| {
        ColorError::Transform(format!("failed to allocate 3D LUT half buffer: {err}"))
    })?;
    let one = f32_to_f16(1.0);
    for rgb in dst_rgb.as_chunks::<3>().0 {
        for &channel in rgb {
            let sanitized = if channel.is_finite() {
                channel.clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.push(f32_to_f16(sanitized));
        }
        out.push(one);
    }
    Ok(out)
}

/// Convert linear-light RGBA16F pixels from wider primaries into the linear Rec.709 working
/// space before the WGSL pipeline. Returns `None` when the source is already Rec.709/unknown or
/// the buffer/allocation is invalid (caller keeps the original pixels).
#[must_use]
pub fn convert_linear_rgba16f_to_rec709(words: &[u16], color: &ColorInfo) -> Option<Vec<u16>> {
    let matrix = primaries_to_rec709_matrix(color.primaries)?;
    if !words.len().is_multiple_of(4) {
        return None;
    }
    let mut out: Vec<u16> = Vec::new();
    out.try_reserve_exact(words.len()).ok()?;
    for pixel in words.as_chunks::<4>().0 {
        let r = half_to_f32(pixel[0]);
        let g = half_to_f32(pixel[1]);
        let b = half_to_f32(pixel[2]);
        let srgb = [
            matrix[0][0] * r + matrix[0][1] * g + matrix[0][2] * b,
            matrix[1][0] * r + matrix[1][1] * g + matrix[1][2] * b,
            matrix[2][0] * r + matrix[2][1] * g + matrix[2][2] * b,
        ];
        for value in srgb {
            let sanitized = if value.is_finite() {
                value.clamp(0.0, 65_504.0)
            } else {
                0.0
            };
            out.push(f32_to_f16(sanitized));
        }
        out.push(pixel[3]);
    }
    Some(out)
}

/// Convert one linear-light f32 value to IEEE 754 binary16 (round-to-nearest-even).
pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x007f_ffff;
    if exponent == 0xff {
        return if mantissa == 0 {
            sign | 0x7c00
        } else {
            sign | 0x7e00
        };
    }
    if exponent == 0 {
        return sign;
    }
    let half_exp = exponent - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let shift = (14 - half_exp) as u32;
        let rounded = round_shift(mantissa | 0x0080_0000, shift);
        return sign | (rounded as u16 & 0x7fff);
    }
    let half_mant = mantissa >> 13;
    let remainder = mantissa & 0x1fff;
    let mut rounded = half_mant;
    if remainder > 0x1000 || (remainder == 0x1000 && half_mant & 1 == 1) {
        rounded += 1;
    }
    let mut final_exp = half_exp;
    if rounded == 0x400 {
        final_exp += 1;
        rounded = 0;
    }
    if final_exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((final_exp as u16) << 10) | (rounded as u16)
}

fn round_shift(value: u32, shift: u32) -> u32 {
    if shift == 0 {
        return value;
    }
    if shift >= 32 {
        return 0;
    }
    let half = 1u32 << (shift - 1);
    let remainder = value & ((1u32 << shift) - 1);
    let base = value >> shift;
    if remainder > half || (remainder == half && base & 1 == 1) {
        base + 1
    } else {
        base
    }
}

/// Convert tightly packed linear RGBA f32 pixels to RGBA16F words.
pub fn rgba_f32_to_rgba16f(pixels: &[f32]) -> Vec<u16> {
    pixels.iter().map(|&value| f32_to_f16(value)).collect()
}

/// srgb EOTF: encoded [0,1] to linear light.
pub fn srgb_eotf(encoded: f32) -> f32 {
    let value = if encoded.is_finite() {
        encoded.clamp(0.0, 1.0)
    } else if encoded > 0.0 {
        1.0
    } else {
        0.0
    };
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// SMPTE ST 2084 (PQ) EOTF; 1.0 represents 10,000 cd/m2.
pub fn pq_eotf(encoded: f32) -> f32 {
    let value = if encoded.is_finite() {
        encoded.clamp(0.0, 1.0)
    } else if encoded > 0.0 {
        1.0
    } else {
        0.0
    };
    const M1: f32 = 2610.0 / 16384.0;
    const M2: f32 = 2523.0 / 4096.0 * 128.0;
    const C1: f32 = 3424.0 / 4096.0;
    const C2: f32 = 2413.0 / 4096.0 * 32.0;
    const C3: f32 = 2392.0 / 4096.0 * 32.0;
    let p = value.powf(1.0 / M2);
    let numerator = (p - C1).max(0.0);
    let denominator = (C2 - C3 * p).max(f32::MIN_POSITIVE);
    (numerator / denominator).powf(1.0 / M1).max(0.0)
}

/// ARIB STD-B67 (HLG) inverse OETF to scene-linear light (normalized 0..1).
pub fn hlg_eotf(encoded: f32) -> f32 {
    let value = if encoded.is_finite() {
        encoded.clamp(0.0, 1.0)
    } else if encoded > 0.0 {
        1.0
    } else {
        0.0
    };
    const A: f32 = 0.178_832_77;
    const B: f32 = 0.284_668_92;
    const C: f32 = 0.559_910_7;
    if value <= 0.5 {
        value * value / 3.0
    } else {
        (((value - C) / A).exp() + B) / 12.0
    }
}

/// Linearize one normalized sample according to its source transfer function.
pub fn linearize_sample(encoded: f32, transfer: TransferFunction) -> f32 {
    match transfer {
        TransferFunction::Linear => {
            if encoded.is_nan() {
                0.0
            } else {
                encoded
            }
        }
        TransferFunction::Pq => pq_eotf(encoded),
        TransferFunction::Hlg => hlg_eotf(encoded),
        TransferFunction::Srgb | TransferFunction::Unknown => srgb_eotf(encoded),
    }
}

/// Convert an Rgba16F ColorInfo to its linear-buffer interpretation.
pub fn linear_color_info(mut info: ColorInfo, is_hdr: bool) -> ColorInfo {
    info.transfer = TransferFunction::Linear;
    info.is_hdr = is_hdr;
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_to_f16_handles_special_and_rounding_cases() {
        assert_eq!(f32_to_f16(0.0), 0x0000);
        assert_eq!(f32_to_f16(-0.0), 0x8000);
        assert_eq!(f32_to_f16(1.0), 0x3c00);
        assert_eq!(f32_to_f16(0.5), 0x3800);
        assert_eq!(f32_to_f16(-2.0), 0xc000);
        assert_eq!(f32_to_f16(f32::INFINITY), 0x7c00);
        assert_eq!(f32_to_f16(f32::NAN) & 0x7c00, 0x7c00);
        assert_eq!(f32_to_f16(65504.0), 0x7bff);
        assert_eq!(f32_to_f16(70_000.0), 0x7c00);
    }

    #[test]
    fn srgb_eotf_matches_reference_points() {
        assert!((srgb_eotf(0.0) - 0.0).abs() < 1e-6);
        assert!((srgb_eotf(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_eotf(0.5) - 0.214_041_14).abs() < 1e-4);
        assert!((pq_eotf(0.0)).abs() < 1e-6);
        assert!((pq_eotf(1.0) - 1.0).abs() < 1e-4);
    }
}
