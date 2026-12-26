// SPDX-License-Identifier: GPL-3.0-only
//! v0.2.0 E-3 contracts: `group_paired_files` default, toggle command, and snapshot projection.

use rv_core::{AppConfig, Command, Effect, GroupingPreference, ViewerSession};

#[test]
fn group_paired_files_defaults_off_and_command_persists_toggle() {
    let cfg = AppConfig::default();
    assert!(
        !cfg.group_paired_files,
        "paired grouping must default to off for backwards-compatible browsing"
    );

    let mut session = ViewerSession::with_config(cfg);
    assert!(!session.config().group_paired_files);
    assert!(!session.snapshot().config.group_paired_files);

    let enabled = session.dispatch(Command::SetGroupPairedFiles(true));
    assert_eq!(enabled, vec![Effect::PersistConfig]);
    assert!(session.config().group_paired_files);
    assert!(session.snapshot().config.group_paired_files);

    let disabled = session.dispatch(Command::SetGroupPairedFiles(false));
    assert_eq!(disabled, vec![Effect::PersistConfig]);
    assert!(!session.config().group_paired_files);
    assert!(!session.snapshot().config.group_paired_files);
}

#[test]
fn group_paired_files_snapshot_tracks_loaded_config() {
    let enabled = AppConfig {
        group_paired_files: true,
        ..AppConfig::default()
    };
    let mut session = ViewerSession::empty();
    assert!(!session.snapshot().config.group_paired_files);
    session.apply_config(enabled);
    assert!(session.snapshot().config.group_paired_files);
    assert!(session.config().group_paired_files);
}

#[test]
fn grouping_preference_defaults_to_jpeg_first_and_persists_via_command() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.grouping_preference, GroupingPreference::JpegFirst);

    let mut session = ViewerSession::with_config(cfg);
    assert_eq!(
        session.snapshot().config.grouping_preference,
        GroupingPreference::JpegFirst
    );

    assert_eq!(
        session.dispatch(Command::SetGroupingPreference(GroupingPreference::RawFirst)),
        vec![Effect::PersistConfig]
    );
    assert_eq!(
        session.config().grouping_preference,
        GroupingPreference::RawFirst
    );
    assert_eq!(
        session.snapshot().config.grouping_preference,
        GroupingPreference::RawFirst
    );
}
