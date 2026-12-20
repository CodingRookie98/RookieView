// SPDX-License-Identifier: GPL-3.0-only
//! Atomic JSON persistence for `AppConfig` and `BookmarkEntry` lists.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rv_core::{
    AppConfig, AppPaths, BookmarkEntry, DeleteMode, EscAction, InputProfile, LanguagePreference,
    NavBoundaryPolicy, ResampleFilterKind, ThemePreference, UpdateChannel, UpdateMode,
};
use serde::de::{self, DeserializeOwned, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const CONFIG_FILE_NAME: &str = "config.json";
const BOOKMARKS_FILE_NAME: &str = "bookmarks.json";

/// Result of loading `config.json`, preserving whether the file already existed before the load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLoadInfo {
    /// Parsed configuration (or defaults when missing/corrupt).
    pub config: AppConfig,
    /// Whether a `config.json` file existed on disk at load time (true also for corrupt files
    /// that were backed up), used to distinguish fresh installs from upgrades for What's New.
    pub config_existed: bool,
}

/// Persistent JSON store backed by resolved [`AppPaths`].
#[derive(Debug, Clone)]
pub struct ConfigStore {
    paths: AppPaths,
}

impl ConfigStore {
    /// Creates a new store targeting the supplied platform directories.
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }

    /// Returns the resolved application paths used by this store.
    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    /// Loads `config.json`, backing up corrupt files to `config.json.bak` and
    /// falling back to [`AppConfig::default()`].
    pub fn load_config(&self) -> AppConfig {
        self.load_config_info().config
    }

    /// Loads `config.json` and reports whether the file existed before loading.
    pub fn load_config_info(&self) -> ConfigLoadInfo {
        let path = self.paths.config_dir.join(CONFIG_FILE_NAME);
        let config_existed = fs::metadata(&path)
            .map(|meta| meta.is_file())
            .unwrap_or(false);
        let config = load_json_with_backup(&path, AppConfigDto::into_domain, AppConfig::default);
        ConfigLoadInfo {
            config,
            config_existed,
        }
    }

    /// Atomically writes `cfg` to `config.json` via a same-directory `.tmp` file.
    /// Unknown fields already present in the on-disk file are preserved.
    pub fn save_config(&self, cfg: &AppConfig) -> io::Result<()> {
        let path = self.paths.config_dir.join(CONFIG_FILE_NAME);
        let mut dto = AppConfigDto::from_domain(cfg);
        if let Ok(existing_bytes) = fs::read(&path)
            && let Ok(existing) = serde_json::from_slice::<AppConfigDto>(&existing_bytes)
        {
            dto.extra = existing.extra;
        }
        write_atomic_json(&path, &dto)
    }

    /// Loads `bookmarks.json`, backing up corrupt files to `bookmarks.json.bak`
    /// and falling back to an empty list.
    pub fn load_bookmarks(&self) -> Vec<BookmarkEntry> {
        let path = self.paths.data_dir.join(BOOKMARKS_FILE_NAME);
        load_json_with_backup(
            &path,
            |entries: Vec<BookmarkEntryDto>| {
                entries
                    .into_iter()
                    .map(BookmarkEntryDto::into_domain)
                    .collect()
            },
            Vec::new,
        )
    }

    /// Atomically writes `entries` to `bookmarks.json` via a same-directory `.tmp` file.
    pub fn save_bookmarks(&self, entries: &[BookmarkEntry]) -> io::Result<()> {
        let path = self.paths.data_dir.join(BOOKMARKS_FILE_NAME);
        let dtos: Vec<BookmarkEntryDto> =
            entries.iter().map(BookmarkEntryDto::from_domain).collect();
        write_atomic_json(&path, &dtos)
    }
}

fn load_json_with_backup<T, D>(
    path: &Path,
    map_dto: impl FnOnce(D) -> T,
    default: impl FnOnce() -> T,
) -> T
where
    D: DeserializeOwned,
{
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return default(),
        Err(_) => {
            backup_corrupt_file(path);
            return default();
        }
    };

    match serde_json::from_slice::<D>(&bytes) {
        Ok(dto) => map_dto(dto),
        Err(_) => {
            backup_corrupt_file(path);
            default()
        }
    }
}

fn backup_corrupt_file(path: &Path) {
    let bak_path = append_suffix(path, ".bak");
    let _ = fs::rename(path, bak_path);
}

fn write_atomic_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(value)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

    let tmp_path = append_suffix(path, ".tmp");
    let write_result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(&json)?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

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

fn default_true() -> bool {
    true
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
struct AppConfigDto {
    input_profile: InputProfileDto,
    esc_action: EscActionDto,
    nav_boundary: NavBoundaryPolicyDto,
    resample_filter: ResampleFilterKindDto,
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
    /// Unknown fields from newer/older config versions preserved across load/save.
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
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
            extra: BTreeMap::new(),
        }
    }
}

impl AppConfigDto {
    fn from_domain(cfg: &AppConfig) -> Self {
        Self {
            input_profile: cfg.input_profile.into(),
            esc_action: cfg.esc_action.into(),
            nav_boundary: cfg.nav_boundary.into(),
            resample_filter: cfg.resample_filter.into(),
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
            extra: BTreeMap::new(),
        }
    }

    fn into_domain(self) -> AppConfig {
        let update_mode = match self.update_mode {
            Some(mode) => mode.into(),
            None => UpdateMode::from_auto_check(self.update_auto_check.unwrap_or(true)),
        };
        AppConfig {
            input_profile: self.input_profile.into(),
            esc_action: self.esc_action.into(),
            nav_boundary: self.nav_boundary.into(),
            resample_filter: self.resample_filter.into(),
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BookmarkEntryDto {
    path: PathBuf,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    added_unix_secs: u64,
}

impl BookmarkEntryDto {
    fn from_domain(entry: &BookmarkEntry) -> Self {
        Self {
            path: entry.path.clone(),
            label: entry.label.clone(),
            added_unix_secs: entry.added_unix_secs,
        }
    }

    fn into_domain(self) -> BookmarkEntry {
        BookmarkEntry {
            path: self.path,
            label: self.label,
            added_unix_secs: self.added_unix_secs,
        }
    }
}
