// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;

use rv_app::persistence::ConfigStore;
use rv_app::platform::resolve_app_paths;
use rv_core::{
    AppConfig, BookmarkEntry, ColorChannelView, ColorManagementMode, Command,
    DEFAULT_SLIDESHOW_INTERVAL_SECS, DeleteMode, EscAction, GroupingPreference, HdrOutputMode,
    ImageFilterKind, InputProfile, LanguagePreference, NavBoundaryPolicy, ResampleFilterKind,
    SlideshowTransition, ThemePreference, ToneMapOperator, TransparencyBgMode, UpdateChannel,
    UpdateMode, ViewerSession,
};

use super::support::TempTestDir;

#[test]
fn portable_flag_overrides_system_dirs() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("portable")?;
    let exe_path = dir.path().join("rookieview.exe");
    fs::write(&exe_path, b"")?;

    let non_portable = resolve_app_paths(&exe_path);
    assert!(!non_portable.is_portable);
    assert_ne!(non_portable.config_dir, dir.path().join("data"));
    #[cfg(target_os = "windows")]
    {
        assert!(non_portable.config_dir.ends_with("RookieView"));
        assert!(non_portable.data_dir.ends_with("RookieView"));
        assert!(
            non_portable
                .cache_dir
                .ends_with(Path::new("RookieView").join("cache"))
        );
    }

    fs::write(dir.path().join("portable.flag"), b"")?;
    let portable = resolve_app_paths(&exe_path);
    let expected_data = dir.path().join("data");
    assert!(portable.is_portable);
    assert_eq!(portable.config_dir, expected_data);
    assert_eq!(portable.cache_dir, expected_data);
    assert_eq!(portable.data_dir, expected_data);
    Ok(())
}

#[test]
fn corrupt_config_json_falls_back_to_default_and_preserves_backup() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("corrupt_config")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;

    let corrupt_payload = "{ not valid json !!!";
    let config_path = paths.config_dir.join("config.json");
    fs::write(&config_path, corrupt_payload)?;

    let store = ConfigStore::new(paths.clone());
    let info = store.load_config_info();
    assert_eq!(info.config, AppConfig::default());
    assert!(
        info.config_existed,
        "corrupt config file still counts as existing"
    );

    let backup_path = paths.config_dir.join("config.json.bak");
    assert!(backup_path.exists(), "corrupt config should be backed up");
    let backup_contents = fs::read_to_string(&backup_path)?;
    assert_eq!(backup_contents, corrupt_payload);
    Ok(())
}

#[test]
fn config_load_info_distinguishes_fresh_install_from_existing_config() -> Result<(), Box<dyn Error>>
{
    let dir = TempTestDir::new("load_info")?;
    let paths = dir.app_paths();
    let store = ConfigStore::new(paths);

    let fresh = store.load_config_info();
    assert!(!fresh.config_existed);
    assert_eq!(fresh.config, AppConfig::default());

    store.save_config(&fresh.config)?;
    let existing = store.load_config_info();
    assert!(existing.config_existed);
    assert_eq!(existing.config, fresh.config);
    Ok(())
}

#[test]
fn config_and_bookmarks_roundtrip_and_corrupt_bookmarks_backup() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("roundtrip")?;
    let paths = dir.app_paths();
    let store = ConfigStore::new(paths.clone());

    let cfg = AppConfig {
        input_profile: InputProfile::ClassicZoom,
        esc_action: EscAction::ExitFullscreenThenApp,
        nav_boundary: NavBoundaryPolicy::Wrap,
        resample_filter: ResampleFilterKind::Bicubic,
        gpu_tile_budget_mib: 512,
        prefetch_budget_mib: 128,
        update_mode: UpdateMode::Manual,
        update_manifest_url: "https://mirror.example.com/latest.json".to_owned(),
        photo_folders: vec![PathBuf::from("photos/fav")],
        ..AppConfig::default()
    };
    store.save_config(&cfg)?;
    assert_eq!(store.load_config(), cfg);

    let bookmarks = vec![BookmarkEntry {
        path: PathBuf::from("images/cover.png"),
        label: Some("Cover".to_owned()),
        added_unix_secs: 1_765_900_000,
    }];
    store.save_bookmarks(&bookmarks)?;
    assert_eq!(store.load_bookmarks(), bookmarks);

    let bookmarks_path = paths.data_dir.join("bookmarks.json");
    fs::write(&bookmarks_path, "corrupt-bookmarks")?;
    assert!(store.load_bookmarks().is_empty());
    assert!(paths.data_dir.join("bookmarks.json.bak").exists());
    Ok(())
}

#[test]
fn unknown_config_fields_survive_load_and_save() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("unknown_fields")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    let raw = r##"{
        "update_mode": "check_only",
        "update_auto_check": true,
        "future_setting": {"enabled": true, "level": 3},
        "another_future_key": [1, 2, 3]
    }"##;
    fs::write(&config_path, raw)?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    store.save_config(&loaded)?;

    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(
        saved["future_setting"]["enabled"],
        serde_json::Value::Bool(true)
    );
    assert_eq!(saved["future_setting"]["level"], serde_json::Value::from(3));
    assert_eq!(saved["another_future_key"][2], serde_json::Value::from(3));
    assert_eq!(
        saved["update_mode"],
        serde_json::Value::String("check_only".to_owned())
    );
    assert_eq!(saved["update_auto_check"], serde_json::Value::Bool(true));
    Ok(())
}

#[test]
fn legacy_config_without_delete_fields_migrates_to_safe_delete_defaults()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_delete_defaults")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r#"{"update_mode":"check_only","update_auto_check":true,"future_setting":7}"#,
    )?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    assert_eq!(loaded.delete_mode, DeleteMode::RecycleBin);
    assert!(
        loaded.confirm_delete_to_trash,
        "legacy configs must keep the Recycle Bin confirmation enabled"
    );

    store.save_config(&loaded)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["delete_mode"], "recycle_bin");
    assert_eq!(saved["confirm_delete_to_trash"], true);
    assert_eq!(saved["future_setting"], 7);
    Ok(())
}

#[test]
fn delete_config_fields_roundtrip_as_snake_case_json() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("delete_roundtrip")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    let store = ConfigStore::new(paths);
    let cfg = AppConfig {
        delete_mode: DeleteMode::Permanent,
        confirm_delete_to_trash: false,
        ..AppConfig::default()
    };
    store.save_config(&cfg)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["delete_mode"], "permanent");
    assert_eq!(saved["confirm_delete_to_trash"], false);
    assert_eq!(store.load_config(), cfg);
    Ok(())
}

#[test]
fn legacy_config_without_group_paired_files_defaults_off_and_roundtrips()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_group_paired")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r#"{"update_mode":"check_only","update_auto_check":true,"future_setting":true}"#,
    )?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    assert!(
        !loaded.group_paired_files,
        "legacy configs must keep paired-file grouping disabled"
    );

    store.save_config(&loaded)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["group_paired_files"], false);
    assert_eq!(saved["future_setting"], true);

    let enabled = AppConfig {
        group_paired_files: true,
        ..AppConfig::default()
    };
    store.save_config(&enabled)?;
    let saved_enabled: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_enabled["group_paired_files"], true);
    assert_eq!(store.load_config(), enabled);
    Ok(())
}

#[test]
fn legacy_config_json_upgrades_smoothly_and_new_fields_roundtrip() -> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_upgrade")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");

    let legacy_json = r##"{
        "input_profile": "classic_zoom",
        "esc_action": "exit_fullscreen_only",
        "nav_boundary": "wrap",
        "resample_filter": "bilinear",
        "gpu_tile_budget_mib": 384,
        "prefetch_budget_mib": 96,
        "update_auto_check": false,
        "update_manifest_url": "https://example.com/latest.json",
        "photo_folders": ["photos/a"]
    }"##;
    fs::write(&config_path, legacy_json)?;

    let store = ConfigStore::new(paths.clone());
    let loaded = store.load_config();
    assert!(
        !paths.config_dir.join("config.json.bak").exists(),
        "legacy config must deserialize without triggering corrupt backup"
    );
    assert_eq!(loaded.input_profile, InputProfile::ClassicZoom);
    assert_eq!(loaded.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(loaded.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(loaded.resample_filter, ResampleFilterKind::Bilinear);
    assert_eq!(loaded.gpu_tile_budget_mib, 384);
    assert_eq!(loaded.prefetch_budget_mib, 96);
    assert_eq!(loaded.update_mode, UpdateMode::Manual);
    assert_eq!(
        loaded.update_manifest_url,
        "https://example.com/latest.json"
    );
    assert_eq!(loaded.photo_folders, vec![PathBuf::from("photos/a")]);
    assert_eq!(loaded.language, LanguagePreference::Auto);
    assert_eq!(loaded.theme, ThemePreference::System);
    assert_eq!(loaded.update_channel, UpdateChannel::Stable);
    assert_eq!(loaded.skipped_version, None);
    assert_eq!(loaded.last_update_check_unix_secs, 0);
    assert!(!loaded.debug_log);
    assert_eq!(loaded.last_seen_version, None);
    assert_eq!(loaded.update_fail_count, 0);
    assert_eq!(loaded.update_backoff_until_unix_secs, 0);

    fs::write(&config_path, r##"{"update_auto_check": true}"##)?;
    assert_eq!(store.load_config().update_mode, UpdateMode::CheckOnly);
    fs::write(
        &config_path,
        r##"{"update_auto_check": false, "update_mode": "auto_download"}"##,
    )?;
    assert_eq!(store.load_config().update_mode, UpdateMode::AutoDownload);
    fs::write(&config_path, r##"{"update_mode": "auto_apply_on_exit"}"##)?;
    assert_eq!(store.load_config().update_mode, UpdateMode::AutoApplyOnExit);

    for mode in [
        UpdateMode::Manual,
        UpdateMode::CheckOnly,
        UpdateMode::AutoDownload,
        UpdateMode::AutoApplyOnExit,
    ] {
        let custom = AppConfig {
            language: LanguagePreference::Explicit("zh-CN".to_owned()),
            theme: ThemePreference::Dark,
            update_channel: UpdateChannel::Preview,
            skipped_version: Some("0.2.0-preview.1".to_owned()),
            last_update_check_unix_secs: 1_766_000_000,
            debug_log: true,
            update_mode: mode,
            last_seen_version: Some("0.1.1".to_owned()),
            update_fail_count: 2,
            update_backoff_until_unix_secs: 1_766_021_600,
            ..AppConfig::default()
        };
        store.save_config(&custom)?;
        assert_eq!(store.load_config(), custom);
        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
        assert!(saved.get("update_mode").is_some());
        assert!(saved.get("update_auto_check").is_some());
    }

    let custom = AppConfig {
        language: LanguagePreference::Auto,
        theme: ThemePreference::Light,
        ..AppConfig::default()
    };
    store.save_config(&custom)?;
    assert_eq!(store.load_config(), custom);

    fs::write(
        &config_path,
        r##"{"language":{"explicit":"en"},"theme":"auto","update_channel":"preview"}"##,
    )?;
    let tagged = store.load_config();
    assert_eq!(
        tagged.language,
        LanguagePreference::Explicit("en".to_owned())
    );
    assert_eq!(tagged.theme, ThemePreference::System);
    assert_eq!(tagged.update_channel, UpdateChannel::Preview);

    Ok(())
}

#[test]
fn legacy_config_without_grouping_preference_defaults_jpeg_first_and_roundtrips()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_grouping_pref")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r#"{"update_mode":"check_only","group_paired_files":true}"#,
    )?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    assert_eq!(loaded.grouping_preference, GroupingPreference::JpegFirst);

    store.save_config(&loaded)?;
    let saved_default: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_default["grouping_preference"], "jpeg_first");

    let raw_first = AppConfig {
        grouping_preference: GroupingPreference::RawFirst,
        ..loaded
    };
    store.save_config(&raw_first)?;
    let saved_raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_raw["grouping_preference"], "raw_first");
    assert_eq!(store.load_config(), raw_first);
    Ok(())
}

#[test]
fn legacy_config_without_color_filter_fields_defaults_and_new_fields_roundtrip()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("v030_color_filter_defaults")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(&config_path, r#"{"update_mode":"check_only"}"#)?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    assert_eq!(loaded.color_management_mode, ColorManagementMode::Srgb);
    assert_eq!(loaded.tone_map_operator, ToneMapOperator::Bt2408);
    assert_eq!(loaded.image_filter, ImageFilterKind::None);

    // Session-only image adjustments are intentionally absent from AppConfig and config.json.
    store.save_config(&loaded)?;
    let saved_default: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_default["color_management_mode"], "srgb");
    assert_eq!(saved_default["tone_map_operator"], "bt2408");
    assert_eq!(saved_default["image_filter"], "none");
    assert!(saved_default.get("image_adjustments").is_none());

    let custom = AppConfig {
        color_management_mode: ColorManagementMode::Monitor,
        tone_map_operator: ToneMapOperator::Reinhard,
        image_filter: ImageFilterKind::SoftenAndSharpen,
        ..loaded
    };
    store.save_config(&custom)?;
    let saved_custom: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_custom["color_management_mode"], "monitor");
    assert_eq!(saved_custom["tone_map_operator"], "reinhard");
    assert_eq!(saved_custom["image_filter"], "soften_and_sharpen");
    assert_eq!(store.load_config(), custom);

    let clip_off = AppConfig {
        color_management_mode: ColorManagementMode::Off,
        tone_map_operator: ToneMapOperator::Clip,
        image_filter: ImageFilterKind::Soften,
        ..custom
    };
    store.save_config(&clip_off)?;
    let saved_clip: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_clip["color_management_mode"], "off");
    assert_eq!(saved_clip["tone_map_operator"], "clip");
    assert_eq!(saved_clip["image_filter"], "soften");
    assert_eq!(store.load_config(), clip_off);
    Ok(())
}

#[test]
fn legacy_v023_config_loads_losslessly_preserves_unknown_keys_and_never_writes_adjustments()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("legacy_v023_color_contract")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    // Representative pre-v0.3.0 config (no image_filter/color_management_mode/tone_map_operator)
    // plus unknown fields written by a newer build that must survive a load/save cycle.
    let legacy = r#"{
        "input_profile": "classic_zoom",
        "esc_action": "exit_fullscreen_only",
        "nav_boundary": "wrap",
        "resample_filter": "bicubic",
        "gpu_tile_budget_mib": 384,
        "prefetch_budget_mib": 96,
        "update_mode": "auto_download",
        "update_channel": "preview",
        "update_auto_check": true,
        "language": "zh-CN",
        "theme": "dark",
        "debug_log": false,
        "group_paired_files": true,
        "grouping_preference": "raw_first",
        "delete_mode": "permanent",
        "confirm_delete_to_trash": false,
        "future_color_profile": {"engine": "next", "enabled": true},
        "unknown_numeric_key": 42
    }"#;
    fs::write(&config_path, legacy)?;

    let store = ConfigStore::new(paths);
    let loaded = store.load_config();
    // Every legacy field survives.
    assert_eq!(loaded.input_profile, InputProfile::ClassicZoom);
    assert_eq!(loaded.esc_action, EscAction::ExitFullscreenOnly);
    assert_eq!(loaded.nav_boundary, NavBoundaryPolicy::Wrap);
    assert_eq!(loaded.gpu_tile_budget_mib, 384);
    assert_eq!(loaded.prefetch_budget_mib, 96);
    assert_eq!(loaded.update_mode, UpdateMode::AutoDownload);
    assert_eq!(loaded.update_channel, UpdateChannel::Preview);
    assert_eq!(loaded.theme, ThemePreference::Dark);
    assert!(loaded.group_paired_files);
    assert_eq!(loaded.grouping_preference, GroupingPreference::RawFirst);
    assert_eq!(loaded.delete_mode, DeleteMode::Permanent);
    assert!(!loaded.confirm_delete_to_trash);
    assert_eq!(
        loaded.language,
        LanguagePreference::Explicit("zh-CN".to_owned())
    );
    assert_eq!(loaded.resample_filter, ResampleFilterKind::Bicubic);
    // New fields take sensible defaults.
    assert_eq!(loaded.image_filter, ImageFilterKind::None);
    assert_eq!(loaded.color_management_mode, ColorManagementMode::Srgb);
    assert_eq!(loaded.tone_map_operator, ToneMapOperator::Bt2408);

    store.save_config(&loaded)?;
    let saved_text = fs::read_to_string(&config_path)?;
    let saved: serde_json::Value = serde_json::from_str(&saved_text)?;
    assert_eq!(saved["gpu_tile_budget_mib"], 384);
    assert_eq!(saved["grouping_preference"], "raw_first");
    assert_eq!(saved["image_filter"], "none");
    assert_eq!(saved["color_management_mode"], "srgb");
    assert_eq!(saved["tone_map_operator"], "bt2408");
    assert_eq!(saved["future_color_profile"]["engine"], "next");
    assert_eq!(saved["future_color_profile"]["enabled"], true);
    assert_eq!(saved["unknown_numeric_key"], 42);

    // Session-only ImageAdjustments (and transient zoom locks) are never persisted.
    let obj = saved
        .as_object()
        .ok_or("config must serialize as a JSON object")?;
    for forbidden in [
        "image_adjustments",
        "adjustments",
        "brightness",
        "contrast",
        "saturation",
        "gamma",
        "exposure_ev",
        "invert",
        "color_effect",
        "effects",
        "zoom_lock",
        "fix_zoom_level",
        "fix_scroll_position",
    ] {
        assert!(
            !obj.contains_key(forbidden) && !saved_text.contains(&format!("\"{forbidden}\"")),
            "session-only field {forbidden} must never be written to config.json"
        );
    }

    // A second load sees the saved config losslessly (unknown fields included via re-save).
    let reloaded = store.load_config();
    assert_eq!(reloaded, loaded);
    store.save_config(&reloaded)?;
    let saved_again: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved_again["future_color_profile"]["engine"], "next");
    assert_eq!(saved_again["unknown_numeric_key"], 42);
    Ok(())
}

#[test]
fn v040_slideshow_and_external_editor_config_roundtrip_with_legacy_defaults()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("v040_config_roundtrip")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r##"{
            "update_mode": "check_only",
            "future_v040_flag": {"keep": true, "items": ["a", "b"]}
        }"##,
    )?;
    let store = ConfigStore::new(paths.clone());
    let legacy = store.load_config();
    assert!(
        !paths.config_dir.join("config.json.bak").exists(),
        "legacy config without v0.4.0 fields must not be treated as corrupt"
    );
    assert_eq!(
        legacy.slideshow_interval_secs,
        DEFAULT_SLIDESHOW_INTERVAL_SECS
    );
    assert_eq!(legacy.slideshow_interval_secs, 3);
    assert!(!legacy.slideshow_repeat);
    assert!(!legacy.slideshow_shuffle);
    assert_eq!(legacy.slideshow_transition, SlideshowTransition::None);
    assert_eq!(legacy.external_editor_path, None);

    for transition in [
        SlideshowTransition::None,
        SlideshowTransition::Fade,
        SlideshowTransition::Slide,
        SlideshowTransition::Flip,
    ] {
        let custom = AppConfig {
            slideshow_interval_secs: 7,
            slideshow_repeat: true,
            slideshow_shuffle: true,
            slideshow_transition: transition,
            external_editor_path: Some(PathBuf::from(r"C:\Tools\Editor\editor.exe")),
            ..AppConfig::default()
        };
        store.save_config(&custom)?;
        assert_eq!(store.load_config(), custom);
        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
        assert_eq!(saved["slideshow_interval_secs"], 7);
        assert_eq!(saved["slideshow_repeat"], true);
        assert_eq!(saved["slideshow_shuffle"], true);
        let expected_transition = match transition {
            SlideshowTransition::None => "none",
            SlideshowTransition::Fade => "fade",
            SlideshowTransition::Slide => "slide",
            SlideshowTransition::Flip => "flip",
        };
        assert_eq!(saved["slideshow_transition"], expected_transition);
        assert_eq!(saved["external_editor_path"], r"C:\Tools\Editor\editor.exe");
        assert_eq!(saved["future_v040_flag"]["keep"], true);
        assert_eq!(saved["future_v040_flag"]["items"][1], "b");
    }

    let cleared = AppConfig {
        external_editor_path: None,
        slideshow_transition: SlideshowTransition::Fade,
        ..AppConfig::default()
    };
    store.save_config(&cleared)?;
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["external_editor_path"], serde_json::Value::Null);
    assert_eq!(saved["slideshow_interval_secs"], 3);
    assert_eq!(saved["slideshow_repeat"], false);
    assert_eq!(saved["slideshow_shuffle"], false);
    assert_eq!(saved["slideshow_transition"], "fade");
    assert_eq!(saved["future_v040_flag"]["keep"], true);
    assert_eq!(store.load_config(), cleared);

    // Session commands feed the persisted projection for every new v0.4.0 field.
    let mut session = ViewerSession::with_config(AppConfig::default());
    let _ = session.dispatch(Command::SetSlideshowRepeat(true));
    let _ = session.dispatch(Command::SetSlideshowShuffle(true));
    let _ = session.dispatch(Command::SetSlideshowTransition(SlideshowTransition::Slide));
    let _ = session.dispatch(Command::SetExternalEditorPath(Some(PathBuf::from(
        "C:/Apps/Viewer/editor.exe",
    ))));
    let _ = session.dispatch(Command::SlideshowStart { interval_secs: 5 });
    let persisted = session.config_for_persistence();
    store.save_config(&persisted)?;
    let loaded = store.load_config();
    assert_eq!(loaded, persisted);
    assert_eq!(loaded.slideshow_interval_secs, 5);
    assert!(loaded.slideshow_repeat);
    assert!(loaded.slideshow_shuffle);
    assert_eq!(loaded.slideshow_transition, SlideshowTransition::Slide);
    assert_eq!(
        loaded.external_editor_path,
        Some(PathBuf::from("C:/Apps/Viewer/editor.exe"))
    );
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&config_path)?)?;
    assert_eq!(saved["slideshow_transition"], "slide");
    assert_eq!(saved["future_v040_flag"]["keep"], true);
    Ok(())
}

#[test]
fn v050_hdr_and_transparency_config_roundtrip_normalizes_invalid_overrides_and_excludes_channel_view()
-> Result<(), Box<dyn Error>> {
    let dir = TempTestDir::new("v050_config_roundtrip")?;
    let paths = dir.app_paths();
    fs::create_dir_all(&paths.config_dir)?;
    let config_path = paths.config_dir.join("config.json");
    fs::write(
        &config_path,
        r##"{
            "update_mode": "check_only",
            "future_v050_flag": {"keep": true}
        }"##,
    )?;
    let store = ConfigStore::new(paths.clone());
    let legacy = store.load_config();
    assert!(
        !paths.config_dir.join("config.json.bak").exists(),
        "legacy config without v0.5.0 fields must not be treated as corrupt"
    );
    assert_eq!(legacy.hdr_output_mode, HdrOutputMode::Auto);
    assert_eq!(legacy.hdr_peak_nits_override, None);
    assert_eq!(legacy.hdr_sdr_white_nits_override, None);
    assert_eq!(
        legacy.transparency_bg_mode,
        TransparencyBgMode::Checkerboard
    );

    for (hdr_mode, expected_hdr) in [
        (HdrOutputMode::Off, "off"),
        (HdrOutputMode::Auto, "auto"),
        (HdrOutputMode::On, "on"),
    ] {
        for (bg_mode, expected_bg) in [
            (TransparencyBgMode::Checkerboard, "checkerboard"),
            (TransparencyBgMode::Black, "black"),
            (TransparencyBgMode::White, "white"),
            (TransparencyBgMode::ThemeBg, "theme_bg"),
        ] {
            let custom = AppConfig {
                hdr_output_mode: hdr_mode,
                hdr_peak_nits_override: Some(600),
                hdr_sdr_white_nits_override: Some(203.0),
                transparency_bg_mode: bg_mode,
                ..AppConfig::default()
            };
            store.save_config(&custom)?;
            assert_eq!(store.load_config(), custom);
            let saved: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&config_path)?)?;
            assert_eq!(saved["hdr_output_mode"], expected_hdr);
            assert_eq!(saved["hdr_peak_nits_override"], 600);
            assert_eq!(saved["hdr_sdr_white_nits_override"], 203.0);
            assert_eq!(saved["transparency_bg_mode"], expected_bg);
            assert_eq!(saved["future_v050_flag"]["keep"], true);
        }
    }

    // Out-of-range numeric overrides normalize back to None instead of corrupting config.json.
    fs::write(
        &config_path,
        r##"{
            "hdr_output_mode": "on",
            "hdr_peak_nits_override": 50,
            "hdr_sdr_white_nits_override": 5000.0,
            "transparency_bg_mode": "black",
            "future_v050_flag": {"keep": true}
        }"##,
    )?;
    let sanitized = store.load_config();
    assert!(
        !paths.config_dir.join("config.json.bak").exists(),
        "out-of-range numeric overrides must normalize cleanly without backup"
    );
    assert_eq!(sanitized.hdr_output_mode, HdrOutputMode::On);
    assert_eq!(sanitized.hdr_peak_nits_override, None);
    assert_eq!(sanitized.hdr_sdr_white_nits_override, None);
    assert_eq!(sanitized.transparency_bg_mode, TransparencyBgMode::Black);

    let mut session = ViewerSession::with_config(AppConfig::default());
    let _ = session.dispatch(Command::SetHdrOutputMode(HdrOutputMode::On));
    let _ = session.dispatch(Command::SetHdrPeakNitsOverride(Some(1000)));
    let _ = session.dispatch(Command::SetHdrSdrWhiteNitsOverride(Some(180.0)));
    let _ = session.dispatch(Command::SetTransparencyBgMode(TransparencyBgMode::White));
    let _ = session.dispatch(Command::SetColorChannelView(ColorChannelView::Green));
    let persisted = session.config_for_persistence();
    store.save_config(&persisted)?;
    let saved_text = fs::read_to_string(&config_path)?;
    assert!(
        !saved_text.contains("channel_view"),
        "session-only color channel view must never be written to config.json"
    );
    let reloaded = store.load_config();
    assert_eq!(reloaded, persisted);
    assert_eq!(reloaded.hdr_output_mode, HdrOutputMode::On);
    assert_eq!(reloaded.hdr_peak_nits_override, Some(1000));
    assert_eq!(reloaded.hdr_sdr_white_nits_override, Some(180.0));
    assert_eq!(reloaded.transparency_bg_mode, TransparencyBgMode::White);
    Ok(())
}
