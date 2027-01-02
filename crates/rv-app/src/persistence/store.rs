// SPDX-License-Identifier: GPL-3.0-only
//! Atomic JSON persistence for `AppConfig` and `BookmarkEntry` lists.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rv_core::{AppConfig, AppPaths, BookmarkEntry};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[path = "dto.rs"]
mod dto;

use dto::{AppConfigDto, BookmarkEntryDto};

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
    io_lock: Arc<Mutex<()>>,
}

impl ConfigStore {
    /// Creates a new store targeting the supplied platform directories.
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            io_lock: Arc::new(Mutex::new(())),
        }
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
        let _io = self.lock_io();
        self.load_config_info_locked()
    }

    fn load_config_info_locked(&self) -> ConfigLoadInfo {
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
        let _io = self.lock_io();
        self.save_config_locked(cfg)
    }

    fn save_config_locked(&self, cfg: &AppConfig) -> io::Result<()> {
        let path = self.paths.config_dir.join(CONFIG_FILE_NAME);
        let mut dto = AppConfigDto::from_domain(cfg);
        if let Ok(existing_bytes) = fs::read(&path)
            && let Ok(existing) = serde_json::from_slice::<AppConfigDto>(&existing_bytes)
        {
            dto.extra = existing.extra;
        }
        write_atomic_json(&path, &dto)
    }

    /// Persists `cfg` and mirrors the persisted snapshot into `live_config` under the config
    /// I/O lock.
    ///
    /// `cfg` is the disk projection of the session configuration. Callers persisting a
    /// [`rv_core::ViewerSession`] while temporary CLI `--profile` overrides are active must
    /// pass [`rv_core::ViewerSession::config_for_persistence`], so unedited profile fields
    /// keep their on-disk baseline values. `live_config` is the app-wide snapshot consumed
    /// by background services (thumbnail color source, auto-apply-on-exit), so it follows
    /// the persisted snapshot; the session's live effective values (including CLI overrides)
    /// remain owned by [`rv_core::ViewerSession::config`].
    ///
    /// The lock order is always `io_lock` → `live_config`; the live config mutex is only
    /// held for the short in-memory assignment so disk I/O never blocks UI readers.
    pub fn save_config_and_sync_live(
        &self,
        cfg: &AppConfig,
        live_config: &Mutex<AppConfig>,
    ) -> io::Result<()> {
        let _io = self.lock_io();
        let saved = self.save_config_locked(cfg);
        let mut live = match live_config.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *live = cfg.clone();
        saved
    }

    /// Loads `bookmarks.json`, backing up corrupt files to `bookmarks.json.bak`
    /// and falling back to an empty list.
    pub fn load_bookmarks(&self) -> Vec<BookmarkEntry> {
        let _io = self.lock_io();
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
        let _io = self.lock_io();
        let path = self.paths.data_dir.join(BOOKMARKS_FILE_NAME);
        let dtos: Vec<BookmarkEntryDto> =
            entries.iter().map(BookmarkEntryDto::from_domain).collect();
        write_atomic_json(&path, &dtos)
    }

    fn lock_io(&self) -> std::sync::MutexGuard<'_, ()> {
        match self.io_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn write_last_seen_version_locked(&self, version: &str) -> io::Result<()> {
        let path = self.paths.config_dir.join(CONFIG_FILE_NAME);
        let mut object = match fs::read(&path) {
            Ok(bytes) => parse_json_object(&bytes)?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let defaults = AppConfig {
                    last_seen_version: Some(version.to_owned()),
                    ..AppConfig::default()
                };
                return write_atomic_json(&path, &AppConfigDto::from_domain(&defaults));
            }
            Err(err) => return Err(err),
        };
        object.insert(
            "last_seen_version".to_owned(),
            serde_json::Value::String(version.to_owned()),
        );
        write_atomic_json(&path, &object)
    }
}

/// Patches only `last_seen_version` in `config.json` and saves it atomically.
///
/// Corrupt or unreadable config files fail closed without renaming backups or writing disk.
/// Disk I/O is serialized by the store's private I/O lock; `live_config` is locked only for
/// the short in-memory update, preserving lock order `io_lock` → `live_config`.
pub fn record_last_seen_version(
    store: &ConfigStore,
    live_config: &Mutex<AppConfig>,
    version: &str,
) -> io::Result<()> {
    let _io = store.lock_io();
    store.write_last_seen_version_locked(version)?;
    let mut live = match live_config.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    live.last_seen_version = Some(version.to_owned());
    Ok(())
}

fn parse_json_object(bytes: &[u8]) -> io::Result<serde_json::Map<String, serde_json::Value>> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    match value {
        serde_json::Value::Object(object) => Ok(object),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "config.json root must be a JSON object",
        )),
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

#[cfg(test)]
mod tests {
    use super::*;
    use rv_core::{DeleteMode, InputProfile, ThemePreference};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "rookieview-persistence-{label}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create persistence test temp dir");
            Self { path }
        }

        fn app_paths(&self) -> AppPaths {
            AppPaths {
                config_dir: self.path.join("config"),
                cache_dir: self.path.join("cache"),
                data_dir: self.path.join("data"),
                logs_dir: self.path.join("logs"),
                is_portable: false,
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn record_last_seen_preserves_concurrent_save_extra_fields_and_disk_profile() {
        let dir = TempDir::new("mark-seen");
        let paths = dir.app_paths();
        fs::create_dir_all(&paths.config_dir).expect("create config dir");
        let config_path = paths.config_dir.join(CONFIG_FILE_NAME);
        fs::write(
            &config_path,
            r##"{
                "input_profile": "bandi_view_default",
                "theme": "system",
                "delete_mode": "recycle_bin",
                "last_seen_version": "0.1.0",
                "future_flag": {"enabled": true, "keep": [1, 2, 3]}
            }"##,
        )
        .expect("write initial config");
        let store = ConfigStore::new(paths);
        let startup_cfg = store.load_config();

        // A user save races the delayed mark-seen callback before it runs.
        let user_cfg = AppConfig {
            theme: ThemePreference::Dark,
            delete_mode: DeleteMode::Permanent,
            ..startup_cfg
        };
        store.save_config(&user_cfg).expect("save user settings");

        // The live config may carry a temporary CLI profile override; disk must not inherit it.
        let live_config = Mutex::new(AppConfig {
            input_profile: InputProfile::ClassicZoom,
            ..user_cfg
        });
        record_last_seen_version(&store, &live_config, "0.1.4").expect("record last seen");

        let disk = store.load_config();
        assert_eq!(disk.theme, ThemePreference::Dark);
        assert_eq!(disk.delete_mode, DeleteMode::Permanent);
        assert_eq!(disk.input_profile, InputProfile::BandiViewDefault);
        assert_eq!(disk.last_seen_version.as_deref(), Some("0.1.4"));

        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&config_path).expect("read saved config"))
                .expect("parse saved config");
        assert_eq!(raw["future_flag"]["enabled"], serde_json::json!(true));
        assert_eq!(raw["future_flag"]["keep"], serde_json::json!([1, 2, 3]));

        let live = live_config.lock().expect("live config lock");
        assert_eq!(live.input_profile, InputProfile::ClassicZoom);
        assert_eq!(live.theme, ThemePreference::Dark);
        assert_eq!(live.delete_mode, DeleteMode::Permanent);
        assert_eq!(live.last_seen_version.as_deref(), Some("0.1.4"));
    }

    #[test]
    fn record_last_seen_version_rejects_corrupt_json_without_backup_or_write() {
        let dir = TempDir::new("mark-seen-corrupt");
        let paths = dir.app_paths();
        fs::create_dir_all(&paths.config_dir).expect("create config dir");
        let config_path = paths.config_dir.join(CONFIG_FILE_NAME);
        let corrupt = b"{ this is not valid json";
        fs::write(&config_path, corrupt).expect("write corrupt config");
        let store = ConfigStore::new(paths.clone());
        let live_config = Mutex::new(AppConfig {
            last_seen_version: Some("0.1.0".to_owned()),
            ..AppConfig::default()
        });

        let err = record_last_seen_version(&store, &live_config, "0.1.4")
            .expect_err("corrupt config must fail closed");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            fs::read(&config_path).expect("read original corrupt bytes"),
            corrupt
        );
        assert!(
            !paths.config_dir.join("config.json.bak").exists(),
            "last_seen_version update must never rename corrupt config to .bak"
        );
        assert_eq!(
            live_config
                .lock()
                .expect("live config lock")
                .last_seen_version
                .as_deref(),
            Some("0.1.0")
        );
    }

    #[test]
    fn record_last_seen_version_rejects_non_object_json_root() {
        let dir = TempDir::new("mark-seen-array");
        let paths = dir.app_paths();
        fs::create_dir_all(&paths.config_dir).expect("create config dir");
        let config_path = paths.config_dir.join(CONFIG_FILE_NAME);
        let original = b"[1, 2, 3]";
        fs::write(&config_path, original).expect("write array config");
        let store = ConfigStore::new(paths.clone());
        let live_config = Mutex::new(AppConfig {
            last_seen_version: Some("0.1.0".to_owned()),
            ..AppConfig::default()
        });

        let err = record_last_seen_version(&store, &live_config, "0.1.4")
            .expect_err("non-object config root must fail closed");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            fs::read(&config_path).expect("read original array bytes"),
            original
        );
        assert!(!paths.config_dir.join("config.json.bak").exists());
        assert_eq!(
            live_config
                .lock()
                .expect("live config lock")
                .last_seen_version
                .as_deref(),
            Some("0.1.0")
        );
    }

    #[test]
    fn record_last_seen_version_rejects_non_not_found_read_error() {
        let dir = TempDir::new("mark-seen-read-error");
        let paths = dir.app_paths();
        let config_path = paths.config_dir.join(CONFIG_FILE_NAME);
        fs::create_dir_all(&config_path).expect("create config.json directory");
        let sentinel = config_path.join("sentinel.txt");
        fs::write(&sentinel, b"keep").expect("write sentinel");
        let store = ConfigStore::new(paths.clone());
        let live_config = Mutex::new(AppConfig {
            last_seen_version: Some("0.1.0".to_owned()),
            ..AppConfig::default()
        });

        let err = record_last_seen_version(&store, &live_config, "0.1.4")
            .expect_err("non-NotFound read error must fail closed");
        assert_ne!(err.kind(), io::ErrorKind::NotFound);
        assert!(config_path.is_dir());
        assert_eq!(
            fs::read(&sentinel).expect("read directory sentinel"),
            b"keep"
        );
        assert!(!paths.config_dir.join("config.json.bak").exists());
        assert_eq!(
            live_config
                .lock()
                .expect("live config lock")
                .last_seen_version
                .as_deref(),
            Some("0.1.0")
        );
    }

    #[test]
    fn persistence_dto_module_is_split_out_of_store() {
        let dto_source = include_str!("dto.rs");
        assert!(dto_source.contains("struct AppConfigDto"));
        assert!(dto_source.contains("struct BookmarkEntryDto"));
        assert!(dto_source.lines().count() > 300);
        let store_lines = include_str!("store.rs").lines().count();
        assert!(
            store_lines < 600,
            "store.rs should stay slim after DTO split, got {store_lines}"
        );
    }

    #[test]
    fn save_config_and_sync_live_mirrors_persisted_snapshot_and_keeps_unknown_fields() {
        let dir = TempDir::new("save-sync-live");
        let paths = dir.app_paths();
        fs::create_dir_all(&paths.config_dir).expect("create config dir");
        let config_path = paths.config_dir.join(CONFIG_FILE_NAME);
        fs::write(
            &config_path,
            r##"{
                "input_profile": "bandi_view_default",
                "theme": "system",
                "future_flag": {"enabled": true}
            }"##,
        )
        .expect("write initial config");
        let store = ConfigStore::new(paths);

        // The persisted snapshot keeps the disk baseline for unedited CLI profile fields
        // while recording unrelated update-check metadata and theme changes.
        let persisted = AppConfig {
            input_profile: InputProfile::BandiViewDefault,
            theme: ThemePreference::Dark,
            last_update_check_unix_secs: 1_800_000_000,
            update_fail_count: 1,
            update_backoff_until_unix_secs: 1_800_003_600,
            ..AppConfig::default()
        };
        // The app-wide live slot previously held the session-effective config (which carried
        // the temporary classic CLI profile).
        let live_config = Mutex::new(AppConfig {
            input_profile: InputProfile::ClassicZoom,
            ..persisted.clone()
        });
        store
            .save_config_and_sync_live(&persisted, &live_config)
            .expect("save persisted config");

        let disk = store.load_config();
        assert_eq!(disk, persisted);
        assert_eq!(disk.input_profile, InputProfile::BandiViewDefault);
        assert_eq!(disk.theme, ThemePreference::Dark);
        assert_eq!(disk.last_update_check_unix_secs, 1_800_000_000);
        assert_eq!(disk.update_fail_count, 1);
        assert_eq!(disk.update_backoff_until_unix_secs, 1_800_003_600);
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&config_path).expect("read saved config"))
                .expect("parse saved config");
        assert_eq!(raw["future_flag"]["enabled"], serde_json::json!(true));
        assert_eq!(
            raw["last_update_check_unix_secs"],
            serde_json::json!(1_800_000_000)
        );
        assert_eq!(*live_config.lock().expect("live config lock"), persisted);
    }

    #[test]
    fn v060_sort_and_archive_config_defaults_roundtrip_and_keeps_unknown_fields() {
        use rv_core::{ArchiveGroupMode, NaturalSortMode, SortOrder};
        let dir = TempDir::new("v060-config");
        let paths = dir.app_paths();
        fs::create_dir_all(&paths.config_dir).expect("create config dir");
        let config_path = paths.config_dir.join(CONFIG_FILE_NAME);

        // Legacy v0.5.x config lacks all four v0.6.0 fields.
        fs::write(
            &config_path,
            r##"{
                "update_mode": "check_only",
                "future_v060_flag": {"keep": true}
            }"##,
        )
        .expect("write legacy config");

        let store = ConfigStore::new(paths.clone());
        let legacy = store.load_config();
        assert!(!paths.config_dir.join("config.json.bak").exists());
        assert_eq!(legacy.sort_order, SortOrder::NameAsc);
        assert_eq!(legacy.natural_sort_mode, NaturalSortMode::ExplorerLogical);
        assert_eq!(
            legacy.archive_group_mode,
            ArchiveGroupMode::FoldersAndArchivesFirst
        );
        assert_eq!(legacy.external_archive_tool_path, None);

        let custom = AppConfig {
            sort_order: SortOrder::ModifiedDesc,
            natural_sort_mode: NaturalSortMode::Unicode,
            archive_group_mode: ArchiveGroupMode::ArchiveGrouping,
            external_archive_tool_path: Some(PathBuf::from(r"C:\Tools\7-Zip\7z.exe")),
            ..legacy
        };
        store.save_config(&custom).expect("save custom config");
        assert_eq!(store.load_config(), custom);

        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&config_path).expect("read saved config"))
                .expect("parse saved config");
        assert_eq!(raw["sort_order"], "modified_desc");
        assert_eq!(raw["natural_sort_mode"], "unicode");
        assert_eq!(raw["archive_group_mode"], "archive_grouping");
        assert_eq!(raw["external_archive_tool_path"], r"C:\Tools\7-Zip\7z.exe");
        assert_eq!(raw["future_v060_flag"]["keep"], serde_json::json!(true));
    }
}
