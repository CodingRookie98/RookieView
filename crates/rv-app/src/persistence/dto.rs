// SPDX-License-Identifier: GPL-3.0-only
//! Serde DTOs and domain conversions for persisted configuration and bookmarks.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use rv_core::{
    AppConfig, ArchiveGroupMode, BookmarkEntry, ColorManagementMode,
    DEFAULT_SLIDESHOW_INTERVAL_SECS, DeleteMode, EscAction, GroupingPreference, HdrOutputMode,
    ImageFilterKind, InputProfile, LanguagePreference, NaturalSortMode, NavBoundaryPolicy,
    ResampleFilterKind, SlideshowTransition, SortOrder, ThemePreference, ToneMapOperator,
    TransparencyBgMode, UpdateChannel, UpdateMode, normalize_hdr_peak_nits_override,
    normalize_hdr_sdr_white_nits_override,
};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum InputProfileDto {
    BandiViewDefault,
    ClassicZoom,
}

impl From<InputProfile> for InputProfileDto {
    fn from(value: InputProfile) -> Self {
        match value {
            InputProfile::BandiViewDefault => Self::BandiViewDefault,
            InputProfile::ClassicZoom => Self::ClassicZoom,
        }
    }
}

impl From<InputProfileDto> for InputProfile {
    fn from(value: InputProfileDto) -> Self {
        match value {
            InputProfileDto::BandiViewDefault => Self::BandiViewDefault,
            InputProfileDto::ClassicZoom => Self::ClassicZoom,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
enum EscActionDto {
    #[serde(rename = "exit_app")]
    App,
    #[serde(rename = "exit_fullscreen_only")]
    FullscreenOnly,
    #[serde(rename = "exit_fullscreen_then_app")]
    FullscreenThenApp,
}

impl From<EscAction> for EscActionDto {
    fn from(value: EscAction) -> Self {
        match value {
            EscAction::ExitApp => Self::App,
            EscAction::ExitFullscreenOnly => Self::FullscreenOnly,
            EscAction::ExitFullscreenThenApp => Self::FullscreenThenApp,
        }
    }
}

impl From<EscActionDto> for EscAction {
    fn from(value: EscActionDto) -> Self {
        match value {
            EscActionDto::App => Self::ExitApp,
            EscActionDto::FullscreenOnly => Self::ExitFullscreenOnly,
            EscActionDto::FullscreenThenApp => Self::ExitFullscreenThenApp,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum NavBoundaryPolicyDto {
    StopWithHint,
    Wrap,
}

impl From<NavBoundaryPolicy> for NavBoundaryPolicyDto {
    fn from(value: NavBoundaryPolicy) -> Self {
        match value {
            NavBoundaryPolicy::StopWithHint => Self::StopWithHint,
            NavBoundaryPolicy::Wrap => Self::Wrap,
        }
    }
}

impl From<NavBoundaryPolicyDto> for NavBoundaryPolicy {
    fn from(value: NavBoundaryPolicyDto) -> Self {
        match value {
            NavBoundaryPolicyDto::StopWithHint => Self::StopWithHint,
            NavBoundaryPolicyDto::Wrap => Self::Wrap,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ResampleFilterKindDto {
    Bilinear,
    Bicubic,
    Lanczos3,
}

impl From<ResampleFilterKind> for ResampleFilterKindDto {
    fn from(value: ResampleFilterKind) -> Self {
        match value {
            ResampleFilterKind::Bilinear => Self::Bilinear,
            ResampleFilterKind::Bicubic => Self::Bicubic,
            ResampleFilterKind::Lanczos3 => Self::Lanczos3,
        }
    }
}

impl From<ResampleFilterKindDto> for ResampleFilterKind {
    fn from(value: ResampleFilterKindDto) -> Self {
        match value {
            ResampleFilterKindDto::Bilinear => Self::Bilinear,
            ResampleFilterKindDto::Bicubic => Self::Bicubic,
            ResampleFilterKindDto::Lanczos3 => Self::Lanczos3,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ImageFilterKindDto {
    #[default]
    None,
    Soften,
    SoftenAndSharpen,
}

impl From<ImageFilterKind> for ImageFilterKindDto {
    fn from(value: ImageFilterKind) -> Self {
        match value {
            ImageFilterKind::None => Self::None,
            ImageFilterKind::Soften => Self::Soften,
            ImageFilterKind::SoftenAndSharpen => Self::SoftenAndSharpen,
        }
    }
}

impl From<ImageFilterKindDto> for ImageFilterKind {
    fn from(value: ImageFilterKindDto) -> Self {
        match value {
            ImageFilterKindDto::None => Self::None,
            ImageFilterKindDto::Soften => Self::Soften,
            ImageFilterKindDto::SoftenAndSharpen => Self::SoftenAndSharpen,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ColorManagementModeDto {
    Off,
    #[default]
    Srgb,
    Monitor,
}

impl From<ColorManagementMode> for ColorManagementModeDto {
    fn from(value: ColorManagementMode) -> Self {
        match value {
            ColorManagementMode::Off => Self::Off,
            ColorManagementMode::Srgb => Self::Srgb,
            ColorManagementMode::Monitor => Self::Monitor,
        }
    }
}

impl From<ColorManagementModeDto> for ColorManagementMode {
    fn from(value: ColorManagementModeDto) -> Self {
        match value {
            ColorManagementModeDto::Off => Self::Off,
            ColorManagementModeDto::Srgb => Self::Srgb,
            ColorManagementModeDto::Monitor => Self::Monitor,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ToneMapOperatorDto {
    #[default]
    Bt2408,
    Reinhard,
    Clip,
}

impl From<ToneMapOperator> for ToneMapOperatorDto {
    fn from(value: ToneMapOperator) -> Self {
        match value {
            ToneMapOperator::Bt2408 => Self::Bt2408,
            ToneMapOperator::Reinhard => Self::Reinhard,
            ToneMapOperator::Clip => Self::Clip,
        }
    }
}

impl From<ToneMapOperatorDto> for ToneMapOperator {
    fn from(value: ToneMapOperatorDto) -> Self {
        match value {
            ToneMapOperatorDto::Bt2408 => Self::Bt2408,
            ToneMapOperatorDto::Reinhard => Self::Reinhard,
            ToneMapOperatorDto::Clip => Self::Clip,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HdrOutputModeDto {
    Off,
    #[default]
    Auto,
    On,
}

impl From<HdrOutputMode> for HdrOutputModeDto {
    fn from(value: HdrOutputMode) -> Self {
        match value {
            HdrOutputMode::Off => Self::Off,
            HdrOutputMode::Auto => Self::Auto,
            HdrOutputMode::On => Self::On,
        }
    }
}

impl From<HdrOutputModeDto> for HdrOutputMode {
    fn from(value: HdrOutputModeDto) -> Self {
        match value {
            HdrOutputModeDto::Off => Self::Off,
            HdrOutputModeDto::Auto => Self::Auto,
            HdrOutputModeDto::On => Self::On,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TransparencyBgModeDto {
    #[default]
    Checkerboard,
    Black,
    White,
    ThemeBg,
}

impl From<TransparencyBgMode> for TransparencyBgModeDto {
    fn from(value: TransparencyBgMode) -> Self {
        match value {
            TransparencyBgMode::Checkerboard => Self::Checkerboard,
            TransparencyBgMode::Black => Self::Black,
            TransparencyBgMode::White => Self::White,
            TransparencyBgMode::ThemeBg => Self::ThemeBg,
        }
    }
}

impl From<TransparencyBgModeDto> for TransparencyBgMode {
    fn from(value: TransparencyBgModeDto) -> Self {
        match value {
            TransparencyBgModeDto::Checkerboard => Self::Checkerboard,
            TransparencyBgModeDto::Black => Self::Black,
            TransparencyBgModeDto::White => Self::White,
            TransparencyBgModeDto::ThemeBg => Self::ThemeBg,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum LanguagePreferenceDto {
    #[default]
    Auto,
    Explicit(String),
}

impl Serialize for LanguagePreferenceDto {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => serializer.serialize_str("auto"),
            Self::Explicit(tag) => serializer.serialize_str(tag),
        }
    }
}

impl<'de> Deserialize<'de> for LanguagePreferenceDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct LanguageVisitor;

        impl<'de> Visitor<'de> for LanguageVisitor {
            type Value = LanguagePreferenceDto;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter
                    .write_str(r#""auto", a BCP-47 language tag string, or {"explicit": "<tag>"}"#)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                let trimmed = value.trim();
                if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
                    Ok(LanguagePreferenceDto::Auto)
                } else {
                    Ok(LanguagePreferenceDto::Explicit(trimmed.to_owned()))
                }
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut result: Option<LanguagePreferenceDto> = None;
                while let Some(key) = map.next_key::<String>()? {
                    if key.eq_ignore_ascii_case("auto") {
                        let _: de::IgnoredAny = map.next_value()?;
                        result = Some(LanguagePreferenceDto::Auto);
                    } else if key.eq_ignore_ascii_case("explicit") {
                        let tag: String = map.next_value()?;
                        let trimmed = tag.trim();
                        result = Some(if trimmed.is_empty() {
                            LanguagePreferenceDto::Auto
                        } else {
                            LanguagePreferenceDto::Explicit(trimmed.to_owned())
                        });
                    } else {
                        let _: de::IgnoredAny = map.next_value()?;
                    }
                }
                result.ok_or_else(|| de::Error::missing_field("auto or explicit"))
            }
        }

        deserializer.deserialize_any(LanguageVisitor)
    }
}

impl From<LanguagePreference> for LanguagePreferenceDto {
    fn from(value: LanguagePreference) -> Self {
        match value {
            LanguagePreference::Auto => Self::Auto,
            LanguagePreference::Explicit(tag) => Self::Explicit(tag),
        }
    }
}

impl From<LanguagePreferenceDto> for LanguagePreference {
    fn from(value: LanguagePreferenceDto) -> Self {
        match value {
            LanguagePreferenceDto::Auto => Self::Auto,
            LanguagePreferenceDto::Explicit(tag) => Self::Explicit(tag),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UpdateChannelDto {
    #[default]
    Stable,
    Preview,
}

impl From<UpdateChannel> for UpdateChannelDto {
    fn from(value: UpdateChannel) -> Self {
        match value {
            UpdateChannel::Stable => Self::Stable,
            UpdateChannel::Preview => Self::Preview,
        }
    }
}

impl From<UpdateChannelDto> for UpdateChannel {
    fn from(value: UpdateChannelDto) -> Self {
        match value {
            UpdateChannelDto::Stable => Self::Stable,
            UpdateChannelDto::Preview => Self::Preview,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ThemePreferenceDto {
    #[default]
    #[serde(alias = "auto")]
    System,
    Dark,
    Light,
}

impl From<ThemePreference> for ThemePreferenceDto {
    fn from(value: ThemePreference) -> Self {
        match value {
            ThemePreference::System => Self::System,
            ThemePreference::Dark => Self::Dark,
            ThemePreference::Light => Self::Light,
        }
    }
}

impl From<ThemePreferenceDto> for ThemePreference {
    fn from(value: ThemePreferenceDto) -> Self {
        match value {
            ThemePreferenceDto::System => Self::System,
            ThemePreferenceDto::Dark => Self::Dark,
            ThemePreferenceDto::Light => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DeleteModeDto {
    #[default]
    RecycleBin,
    Permanent,
}

impl From<DeleteMode> for DeleteModeDto {
    fn from(value: DeleteMode) -> Self {
        match value {
            DeleteMode::RecycleBin => Self::RecycleBin,
            DeleteMode::Permanent => Self::Permanent,
        }
    }
}

impl From<DeleteModeDto> for DeleteMode {
    fn from(value: DeleteModeDto) -> Self {
        match value {
            DeleteModeDto::RecycleBin => Self::RecycleBin,
            DeleteModeDto::Permanent => Self::Permanent,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum GroupingPreferenceDto {
    #[default]
    JpegFirst,
    RawFirst,
}

impl From<GroupingPreference> for GroupingPreferenceDto {
    fn from(value: GroupingPreference) -> Self {
        match value {
            GroupingPreference::JpegFirst => Self::JpegFirst,
            GroupingPreference::RawFirst => Self::RawFirst,
        }
    }
}

impl From<GroupingPreferenceDto> for GroupingPreference {
    fn from(value: GroupingPreferenceDto) -> Self {
        match value {
            GroupingPreferenceDto::JpegFirst => Self::JpegFirst,
            GroupingPreferenceDto::RawFirst => Self::RawFirst,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SlideshowTransitionDto {
    #[default]
    None,
    Fade,
    Slide,
    Flip,
}

impl From<SlideshowTransition> for SlideshowTransitionDto {
    fn from(value: SlideshowTransition) -> Self {
        match value {
            SlideshowTransition::None => Self::None,
            SlideshowTransition::Fade => Self::Fade,
            SlideshowTransition::Slide => Self::Slide,
            SlideshowTransition::Flip => Self::Flip,
        }
    }
}

impl From<SlideshowTransitionDto> for SlideshowTransition {
    fn from(value: SlideshowTransitionDto) -> Self {
        match value {
            SlideshowTransitionDto::None => Self::None,
            SlideshowTransitionDto::Fade => Self::Fade,
            SlideshowTransitionDto::Slide => Self::Slide,
            SlideshowTransitionDto::Flip => Self::Flip,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SortOrderDto {
    #[default]
    NameAsc,
    NameDesc,
    ModifiedAsc,
    ModifiedDesc,
    SizeAsc,
    SizeDesc,
    TypeAsc,
    TypeDesc,
    TakenAsc,
    TakenDesc,
    CreatedAsc,
    CreatedDesc,
}

impl From<SortOrder> for SortOrderDto {
    fn from(value: SortOrder) -> Self {
        match value {
            SortOrder::NameAsc => Self::NameAsc,
            SortOrder::NameDesc => Self::NameDesc,
            SortOrder::ModifiedAsc => Self::ModifiedAsc,
            SortOrder::ModifiedDesc => Self::ModifiedDesc,
            SortOrder::SizeAsc => Self::SizeAsc,
            SortOrder::SizeDesc => Self::SizeDesc,
            SortOrder::TypeAsc => Self::TypeAsc,
            SortOrder::TypeDesc => Self::TypeDesc,
            SortOrder::TakenAsc => Self::TakenAsc,
            SortOrder::TakenDesc => Self::TakenDesc,
            SortOrder::CreatedAsc => Self::CreatedAsc,
            SortOrder::CreatedDesc => Self::CreatedDesc,
        }
    }
}

impl From<SortOrderDto> for SortOrder {
    fn from(value: SortOrderDto) -> Self {
        match value {
            SortOrderDto::NameAsc => Self::NameAsc,
            SortOrderDto::NameDesc => Self::NameDesc,
            SortOrderDto::ModifiedAsc => Self::ModifiedAsc,
            SortOrderDto::ModifiedDesc => Self::ModifiedDesc,
            SortOrderDto::SizeAsc => Self::SizeAsc,
            SortOrderDto::SizeDesc => Self::SizeDesc,
            SortOrderDto::TypeAsc => Self::TypeAsc,
            SortOrderDto::TypeDesc => Self::TypeDesc,
            SortOrderDto::TakenAsc => Self::TakenAsc,
            SortOrderDto::TakenDesc => Self::TakenDesc,
            SortOrderDto::CreatedAsc => Self::CreatedAsc,
            SortOrderDto::CreatedDesc => Self::CreatedDesc,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum NaturalSortModeDto {
    Unicode,
    #[default]
    ExplorerLogical,
}

impl From<NaturalSortMode> for NaturalSortModeDto {
    fn from(value: NaturalSortMode) -> Self {
        match value {
            NaturalSortMode::Unicode => Self::Unicode,
            NaturalSortMode::ExplorerLogical => Self::ExplorerLogical,
        }
    }
}

impl From<NaturalSortModeDto> for NaturalSortMode {
    fn from(value: NaturalSortModeDto) -> Self {
        match value {
            NaturalSortModeDto::Unicode => Self::Unicode,
            NaturalSortModeDto::ExplorerLogical => Self::ExplorerLogical,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ArchiveGroupModeDto {
    Mixed,
    #[default]
    FoldersAndArchivesFirst,
    ArchiveGrouping,
}

impl From<ArchiveGroupMode> for ArchiveGroupModeDto {
    fn from(value: ArchiveGroupMode) -> Self {
        match value {
            ArchiveGroupMode::Mixed => Self::Mixed,
            ArchiveGroupMode::FoldersAndArchivesFirst => Self::FoldersAndArchivesFirst,
            ArchiveGroupMode::ArchiveGrouping => Self::ArchiveGrouping,
        }
    }
}

impl From<ArchiveGroupModeDto> for ArchiveGroupMode {
    fn from(value: ArchiveGroupModeDto) -> Self {
        match value {
            ArchiveGroupModeDto::Mixed => Self::Mixed,
            ArchiveGroupModeDto::FoldersAndArchivesFirst => Self::FoldersAndArchivesFirst,
            ArchiveGroupModeDto::ArchiveGrouping => Self::ArchiveGrouping,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_slideshow_interval_secs() -> u8 {
    DEFAULT_SLIDESHOW_INTERVAL_SECS
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum UpdateModeDto {
    Manual,
    #[default]
    CheckOnly,
    AutoDownload,
    AutoApplyOnExit,
}

impl From<UpdateMode> for UpdateModeDto {
    fn from(value: UpdateMode) -> Self {
        match value {
            UpdateMode::Manual => Self::Manual,
            UpdateMode::CheckOnly => Self::CheckOnly,
            UpdateMode::AutoDownload => Self::AutoDownload,
            UpdateMode::AutoApplyOnExit => Self::AutoApplyOnExit,
        }
    }
}

impl From<UpdateModeDto> for UpdateMode {
    fn from(value: UpdateModeDto) -> Self {
        match value {
            UpdateModeDto::Manual => Self::Manual,
            UpdateModeDto::CheckOnly => Self::CheckOnly,
            UpdateModeDto::AutoDownload => Self::AutoDownload,
            UpdateModeDto::AutoApplyOnExit => Self::AutoApplyOnExit,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct AppConfigDto {
    input_profile: InputProfileDto,
    esc_action: EscActionDto,
    nav_boundary: NavBoundaryPolicyDto,
    resample_filter: ResampleFilterKindDto,
    // v0.3.0 color pipeline preferences. Missing keys in legacy v0.2.3 config files fall
    // back to None/Srgb/Bt2408 above. Session-only ImageAdjustments are intentionally never
    // represented in this DTO and therefore can never be written to config.json.
    #[serde(default)]
    image_filter: ImageFilterKindDto,
    #[serde(default)]
    color_management_mode: ColorManagementModeDto,
    #[serde(default)]
    tone_map_operator: ToneMapOperatorDto,
    // v0.5.0 HDR output and transparency backdrop preferences. Session-only
    // ColorChannelView is intentionally never represented in this DTO.
    #[serde(default)]
    hdr_output_mode: HdrOutputModeDto,
    #[serde(default)]
    hdr_peak_nits_override: Option<u32>,
    #[serde(default)]
    hdr_sdr_white_nits_override: Option<f32>,
    #[serde(default)]
    transparency_bg_mode: TransparencyBgModeDto,
    gpu_tile_budget_mib: u32,
    prefetch_budget_mib: u32,
    /// Legacy v0.1.1 boolean, still written (derived from `update_mode`) for older readers.
    update_auto_check: Option<bool>,
    /// v0.1.2 automation mode; takes precedence over `update_auto_check` when present.
    update_mode: Option<UpdateModeDto>,
    update_manifest_url: String,
    photo_folders: Vec<PathBuf>,
    #[serde(default)]
    language: LanguagePreferenceDto,
    #[serde(default)]
    theme: ThemePreferenceDto,
    #[serde(default)]
    update_channel: UpdateChannelDto,
    #[serde(default)]
    skipped_version: Option<String>,
    #[serde(default)]
    last_update_check_unix_secs: u64,
    #[serde(default)]
    debug_log: bool,
    #[serde(default)]
    last_seen_version: Option<String>,
    #[serde(default)]
    update_fail_count: u32,
    #[serde(default)]
    update_backoff_until_unix_secs: u64,
    #[serde(default)]
    delete_mode: DeleteModeDto,
    #[serde(default = "default_true")]
    confirm_delete_to_trash: bool,
    #[serde(default)]
    group_paired_files: bool,
    #[serde(default)]
    grouping_preference: GroupingPreferenceDto,
    #[serde(default = "default_slideshow_interval_secs")]
    slideshow_interval_secs: u8,
    #[serde(default)]
    slideshow_repeat: bool,
    #[serde(default)]
    slideshow_shuffle: bool,
    #[serde(default)]
    slideshow_transition: SlideshowTransitionDto,
    #[serde(default)]
    external_editor_path: Option<PathBuf>,
    #[serde(default)]
    sort_order: SortOrderDto,
    #[serde(default)]
    natural_sort_mode: NaturalSortModeDto,
    #[serde(default)]
    archive_group_mode: ArchiveGroupModeDto,
    #[serde(default)]
    external_archive_tool_path: Option<PathBuf>,
    /// Unknown fields from newer/older config versions preserved across load/save.
    #[serde(flatten)]
    pub(super) extra: BTreeMap<String, serde_json::Value>,
}

impl Default for AppConfigDto {
    fn default() -> Self {
        // Raw defaults for missing fields. Keep update_auto_check/update_mode as None so
        // legacy configs without update_mode can migrate from update_auto_check correctly.
        Self {
            input_profile: InputProfile::BandiViewDefault.into(),
            esc_action: EscAction::ExitApp.into(),
            nav_boundary: NavBoundaryPolicy::StopWithHint.into(),
            resample_filter: ResampleFilterKind::Lanczos3.into(),
            image_filter: ImageFilterKindDto::None,
            color_management_mode: ColorManagementModeDto::Srgb,
            tone_map_operator: ToneMapOperatorDto::Bt2408,
            hdr_output_mode: HdrOutputModeDto::Auto,
            hdr_peak_nits_override: None,
            hdr_sdr_white_nits_override: None,
            transparency_bg_mode: TransparencyBgModeDto::Checkerboard,
            gpu_tile_budget_mib: 256,
            prefetch_budget_mib: 192,
            update_auto_check: None,
            update_mode: None,
            update_manifest_url: rv_core::DEFAULT_UPDATE_MANIFEST_URL.to_owned(),
            photo_folders: Vec::new(),
            language: LanguagePreferenceDto::Auto,
            theme: ThemePreferenceDto::System,
            update_channel: UpdateChannelDto::Stable,
            skipped_version: None,
            last_update_check_unix_secs: 0,
            debug_log: false,
            last_seen_version: None,
            update_fail_count: 0,
            update_backoff_until_unix_secs: 0,
            delete_mode: DeleteModeDto::RecycleBin,
            confirm_delete_to_trash: true,
            group_paired_files: false,
            grouping_preference: GroupingPreferenceDto::JpegFirst,
            slideshow_interval_secs: DEFAULT_SLIDESHOW_INTERVAL_SECS,
            slideshow_repeat: false,
            slideshow_shuffle: false,
            slideshow_transition: SlideshowTransitionDto::None,
            external_editor_path: None,
            sort_order: SortOrderDto::NameAsc,
            natural_sort_mode: NaturalSortModeDto::ExplorerLogical,
            archive_group_mode: ArchiveGroupModeDto::FoldersAndArchivesFirst,
            external_archive_tool_path: None,
            extra: BTreeMap::new(),
        }
    }
}

impl AppConfigDto {
    pub(super) fn from_domain(cfg: &AppConfig) -> Self {
        Self {
            input_profile: cfg.input_profile.into(),
            esc_action: cfg.esc_action.into(),
            nav_boundary: cfg.nav_boundary.into(),
            resample_filter: cfg.resample_filter.into(),
            image_filter: cfg.image_filter.into(),
            color_management_mode: cfg.color_management_mode.into(),
            tone_map_operator: cfg.tone_map_operator.into(),
            hdr_output_mode: cfg.hdr_output_mode.into(),
            hdr_peak_nits_override: normalize_hdr_peak_nits_override(cfg.hdr_peak_nits_override),
            hdr_sdr_white_nits_override: normalize_hdr_sdr_white_nits_override(
                cfg.hdr_sdr_white_nits_override,
            ),
            transparency_bg_mode: cfg.transparency_bg_mode.into(),
            gpu_tile_budget_mib: cfg.gpu_tile_budget_mib,
            prefetch_budget_mib: cfg.prefetch_budget_mib,
            update_auto_check: Some(cfg.update_mode.compatible_auto_check()),
            update_mode: Some(cfg.update_mode.into()),
            update_manifest_url: cfg.update_manifest_url.clone(),
            photo_folders: cfg.photo_folders.clone(),
            language: cfg.language.clone().into(),
            theme: cfg.theme.into(),
            update_channel: cfg.update_channel.into(),
            skipped_version: cfg.skipped_version.clone(),
            last_update_check_unix_secs: cfg.last_update_check_unix_secs,
            debug_log: cfg.debug_log,
            last_seen_version: cfg.last_seen_version.clone(),
            update_fail_count: cfg.update_fail_count,
            update_backoff_until_unix_secs: cfg.update_backoff_until_unix_secs,
            delete_mode: cfg.delete_mode.into(),
            confirm_delete_to_trash: cfg.confirm_delete_to_trash,
            group_paired_files: cfg.group_paired_files,
            grouping_preference: cfg.grouping_preference.into(),
            slideshow_interval_secs: cfg.slideshow_interval_secs,
            slideshow_repeat: cfg.slideshow_repeat,
            slideshow_shuffle: cfg.slideshow_shuffle,
            slideshow_transition: cfg.slideshow_transition.into(),
            external_editor_path: cfg.external_editor_path.clone(),
            sort_order: cfg.sort_order.into(),
            natural_sort_mode: cfg.natural_sort_mode.into(),
            archive_group_mode: cfg.archive_group_mode.into(),
            external_archive_tool_path: cfg.external_archive_tool_path.clone(),
            extra: BTreeMap::new(),
        }
    }

    pub(super) fn into_domain(self) -> AppConfig {
        let update_mode = match self.update_mode {
            Some(mode) => mode.into(),
            None => UpdateMode::from_auto_check(self.update_auto_check.unwrap_or(true)),
        };
        AppConfig {
            input_profile: self.input_profile.into(),
            esc_action: self.esc_action.into(),
            nav_boundary: self.nav_boundary.into(),
            resample_filter: self.resample_filter.into(),
            image_filter: self.image_filter.into(),
            color_management_mode: self.color_management_mode.into(),
            tone_map_operator: self.tone_map_operator.into(),
            hdr_output_mode: self.hdr_output_mode.into(),
            hdr_peak_nits_override: normalize_hdr_peak_nits_override(self.hdr_peak_nits_override),
            hdr_sdr_white_nits_override: normalize_hdr_sdr_white_nits_override(
                self.hdr_sdr_white_nits_override,
            ),
            transparency_bg_mode: self.transparency_bg_mode.into(),
            gpu_tile_budget_mib: self.gpu_tile_budget_mib,
            prefetch_budget_mib: self.prefetch_budget_mib,
            update_mode,
            update_manifest_url: self.update_manifest_url,
            photo_folders: self.photo_folders,
            language: self.language.into(),
            theme: self.theme.into(),
            update_channel: self.update_channel.into(),
            skipped_version: self.skipped_version,
            last_update_check_unix_secs: self.last_update_check_unix_secs,
            debug_log: self.debug_log,
            last_seen_version: self.last_seen_version,
            update_fail_count: self.update_fail_count,
            update_backoff_until_unix_secs: self.update_backoff_until_unix_secs,
            delete_mode: self.delete_mode.into(),
            confirm_delete_to_trash: self.confirm_delete_to_trash,
            group_paired_files: self.group_paired_files,
            grouping_preference: self.grouping_preference.into(),
            slideshow_interval_secs: self.slideshow_interval_secs,
            slideshow_repeat: self.slideshow_repeat,
            slideshow_shuffle: self.slideshow_shuffle,
            slideshow_transition: self.slideshow_transition.into(),
            external_editor_path: self.external_editor_path,
            sort_order: self.sort_order.into(),
            natural_sort_mode: self.natural_sort_mode.into(),
            archive_group_mode: self.archive_group_mode.into(),
            external_archive_tool_path: self.external_archive_tool_path,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct BookmarkEntryDto {
    path: PathBuf,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    added_unix_secs: u64,
}

impl BookmarkEntryDto {
    pub(super) fn from_domain(entry: &BookmarkEntry) -> Self {
        Self {
            path: entry.path.clone(),
            label: entry.label.clone(),
            added_unix_secs: entry.added_unix_secs,
        }
    }

    pub(super) fn into_domain(self) -> BookmarkEntry {
        BookmarkEntry {
            path: self.path,
            label: self.label,
            added_unix_secs: self.added_unix_secs,
        }
    }
}
