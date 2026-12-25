// SPDX-License-Identifier: GPL-3.0-only
//! Behavioural contract tests for paired-file grouping and linked-operation impact planning.

use std::path::{Path, PathBuf};

use rv_core::{
    FormatKind, GroupingPreference, GroupingSettings, LinkedOperationImpact, PairedFormat,
    PairedGroupKind, RAW_EXTENSIONS, classify_paired_format, collapse_paired_files,
    group_paired_files, linked_operation_impact,
};

fn paths(items: &[&str]) -> Vec<PathBuf> {
    items.iter().map(PathBuf::from).collect()
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn grouping_settings_default_disables_paired_grouping() {
    let settings = GroupingSettings::default();
    assert!(!settings.group_paired_files);
    assert_eq!(
        settings,
        GroupingSettings {
            group_paired_files: false
        }
    );
    assert_ne!(
        GroupingSettings {
            group_paired_files: true
        },
        settings
    );
}

#[test]
fn classify_paired_format_matches_all_roles_case_insensitively() {
    for ext in ["jpg", "jpeg", "jfif", "JPG", "JPEG", "JFIF", "JpEg"] {
        let candidate = format!("album/photo.{ext}");
        assert_eq!(
            classify_paired_format(Path::new(&candidate)),
            Some(PairedFormat::Jpeg),
            "unexpected classification for {candidate}"
        );
    }
    assert!(!PairedFormat::Jpeg.is_sidecar());

    for ext in RAW_EXTENSIONS {
        for candidate in [
            format!("album/raw.{ext}"),
            format!("album/RAW.{}", ext.to_ascii_uppercase()),
        ] {
            assert_eq!(
                classify_paired_format(Path::new(&candidate)),
                Some(PairedFormat::Raw),
                "unexpected classification for {candidate}"
            );
        }
    }
    assert!(!PairedFormat::Raw.is_sidecar());

    for ext in ["psd", "PSD", "PsD"] {
        let candidate = format!("album/layered.{ext}");
        assert_eq!(
            classify_paired_format(Path::new(&candidate)),
            Some(PairedFormat::Psd),
            "unexpected classification for {candidate}"
        );
    }
    assert!(!PairedFormat::Psd.is_sidecar());

    for ext in ["clip", "CLIP", "Clip"] {
        let candidate = format!("album/layered.{ext}");
        assert_eq!(
            classify_paired_format(Path::new(&candidate)),
            Some(PairedFormat::Clip),
            "unexpected classification for {candidate}"
        );
    }
    assert!(PairedFormat::Clip.is_sidecar());
}

#[test]
fn classify_paired_format_rejects_psb_unknown_and_directory_like_paths() {
    for candidate in [
        "album/layered.psb",
        "album/LAYERED.PSB",
        "album/photo.png",
        "album/notes.txt",
        "album/no_extension",
        "",
        "album/",
        "album/photo.jpg/",
        "album/.jpg",
    ] {
        assert_eq!(
            classify_paired_format(Path::new(candidate)),
            None,
            "expected None for {candidate}"
        );
    }
}

#[test]
fn paired_formats_register_raw_in_format_kind_and_exclude_clip_and_psb() {
    assert_eq!(RAW_EXTENSIONS.len(), 19);
    for ext in RAW_EXTENSIONS {
        let candidate = format!("album/raw.{ext}");
        assert_eq!(
            classify_paired_format(Path::new(&candidate)),
            Some(PairedFormat::Raw)
        );
        assert_eq!(
            FormatKind::from_path(Path::new(&candidate)),
            Some(FormatKind::Raw),
            "RAW extensions map to FormatKind::Raw and PairedFormat::Raw: {candidate}"
        );
    }
    assert_eq!(
        classify_paired_format(Path::new("album/art.clip")),
        Some(PairedFormat::Clip)
    );
    assert_eq!(FormatKind::from_path(Path::new("album/art.clip")), None);
    assert_eq!(classify_paired_format(Path::new("album/art.psb")), None);
    assert_eq!(FormatKind::from_path(Path::new("album/art.psb")), None);
}

#[test]
fn raw_and_jpeg_group_collects_all_same_stem_members_and_picks_primary_by_preference() {
    let groups = group_paired_files(&paths(&[
        "album/img_0001.nef",
        "album/IMG_0001.JPG",
        "album/img_0001.cr2",
        "album/img_0001.jpeg",
        "album/img_0001.arw",
        "album/IMG_0001.JPG",
    ]));
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group.kind, PairedGroupKind::RawAndJpeg);
    assert_eq!(group.directory.as_path(), Path::new("album"));
    assert_eq!(group.stem, "img_0001");
    assert_eq!(
        group.files,
        paths(&[
            "album/IMG_0001.JPG",
            "album/img_0001.jpeg",
            "album/img_0001.arw",
            "album/img_0001.cr2",
            "album/img_0001.nef",
        ])
    );
    assert_eq!(
        group.file_names(),
        owned(&[
            "IMG_0001.JPG",
            "img_0001.jpeg",
            "img_0001.arw",
            "img_0001.cr2",
            "img_0001.nef",
        ])
    );
    assert_eq!(GroupingPreference::default(), GroupingPreference::JpegFirst);
    assert_eq!(
        group.primary_path(GroupingPreference::JpegFirst),
        Some(Path::new("album/IMG_0001.JPG"))
    );
    assert_eq!(
        group.primary_path(GroupingPreference::RawFirst),
        Some(Path::new("album/img_0001.arw"))
    );
    assert_eq!(
        group.companion_paths(GroupingPreference::JpegFirst),
        paths(&[
            "album/img_0001.arw",
            "album/img_0001.cr2",
            "album/img_0001.jpeg",
            "album/img_0001.nef",
        ])
    );
    assert_eq!(
        group.companion_paths(GroupingPreference::RawFirst),
        paths(&[
            "album/IMG_0001.JPG",
            "album/img_0001.cr2",
            "album/img_0001.jpeg",
            "album/img_0001.nef",
        ])
    );
    for member in &group.files {
        assert!(group.contains(member), "group should contain {member:?}");
    }
    assert!(!group.contains(Path::new("album/other.jpg")));
}

#[test]
fn group_paired_files_requires_same_directory_and_case_normalized_stem() {
    let mismatched = paths(&["a/photo.jpg", "b/photo.cr2", "a/other.cr2", "a/photo.jpg"]);
    assert!(group_paired_files(&mismatched).is_empty());

    let groups = group_paired_files(&paths(&["a/Photo.JPG", "a/photo.cr2"]));
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].kind, PairedGroupKind::RawAndJpeg);
    assert_eq!(groups[0].directory.as_path(), Path::new("a"));
    assert_eq!(groups[0].stem, "photo");
    assert_eq!(groups[0].files, paths(&["a/Photo.JPG", "a/photo.cr2"]));
}

#[test]
fn psd_and_clip_group_always_prefers_psd_and_treats_clip_as_sidecar() {
    let groups = group_paired_files(&paths(&[
        "art/cover.CLIP",
        "art/COVER.PSD",
        "art/cover.clip",
        "art/cover.psb",
        "art/cover.clip",
    ]));
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group.kind, PairedGroupKind::PsdAndClip);
    assert_eq!(group.directory.as_path(), Path::new("art"));
    assert_eq!(group.stem, "cover");
    assert_eq!(
        group.files,
        paths(&["art/COVER.PSD", "art/cover.CLIP", "art/cover.clip"])
    );
    assert_eq!(FormatKind::from_path(Path::new("art/cover.CLIP")), None);
    assert!(PairedFormat::Clip.is_sidecar());
    assert!(!PairedFormat::Psd.is_sidecar());
    for preference in [GroupingPreference::JpegFirst, GroupingPreference::RawFirst] {
        assert_eq!(
            group.primary_path(preference),
            Some(Path::new("art/COVER.PSD"))
        );
        assert_eq!(
            group.companion_paths(preference),
            paths(&["art/cover.CLIP", "art/cover.clip"])
        );
    }

    let multi = group_paired_files(&paths(&[
        "dir/scene.clip",
        "dir/scene.PSD",
        "dir/scene.psd",
        "dir/scene.CLIP",
    ]));
    assert_eq!(multi.len(), 1);
    assert_eq!(
        multi[0].files,
        paths(&[
            "dir/scene.PSD",
            "dir/scene.psd",
            "dir/scene.CLIP",
            "dir/scene.clip",
        ])
    );
    assert_eq!(
        multi[0].primary_path(GroupingPreference::RawFirst),
        Some(Path::new("dir/scene.PSD"))
    );
    assert_eq!(
        multi[0].companion_paths(GroupingPreference::RawFirst),
        paths(&["dir/scene.CLIP", "dir/scene.clip", "dir/scene.psd"])
    );
}

#[test]
fn psb_and_isolated_members_never_form_groups() {
    let isolated = paths(&[
        "album/solo.jpg",
        "album/lone.cr2",
        "album/only.psd",
        "album/orphan.clip",
        "album/doc.psb",
        "album/doc.clip",
        "album/doc.psd.bak",
        "album/notes.txt",
    ]);
    let groups = group_paired_files(&isolated);
    assert!(
        groups.is_empty(),
        "isolated or .psb members must not form groups: {groups:?}"
    );
    assert!(group_paired_files(&[]).is_empty());
    assert!(group_paired_files(&paths(&["album/", "album/folder.jpg/"])).is_empty());
    assert!(
        group_paired_files(&paths(&["album/photo.psd", "album/photo.clip/"])).is_empty(),
        "directory-like paths with a trailing separator must be ignored"
    );
}

#[test]
fn group_paired_files_returns_all_groups_in_deterministic_order() {
    let scrambled = paths(&[
        "b/photo.cr2",
        "a/zeta.clip",
        "a/alpha.cr2",
        "b/photo.jpg",
        "a/alpha.psd",
        "a/alpha.jpg",
        "a/zeta.psd",
        "a/alpha.clip",
    ]);
    let mut reversed = scrambled.clone();
    reversed.reverse();
    let groups = group_paired_files(&scrambled);
    assert_eq!(group_paired_files(&reversed), groups);
    let summary: Vec<(PairedGroupKind, PathBuf, String)> = groups
        .iter()
        .map(|group| (group.kind, group.directory.clone(), group.stem.clone()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                PairedGroupKind::RawAndJpeg,
                PathBuf::from("a"),
                "alpha".to_owned(),
            ),
            (
                PairedGroupKind::PsdAndClip,
                PathBuf::from("a"),
                "alpha".to_owned(),
            ),
            (
                PairedGroupKind::PsdAndClip,
                PathBuf::from("a"),
                "zeta".to_owned(),
            ),
            (
                PairedGroupKind::RawAndJpeg,
                PathBuf::from("b"),
                "photo".to_owned(),
            ),
        ]
    );
    assert_eq!(groups[0].files, paths(&["a/alpha.jpg", "a/alpha.cr2"]));
    assert_eq!(groups[1].files, paths(&["a/alpha.psd", "a/alpha.clip"]));
    assert_eq!(groups[2].files, paths(&["a/zeta.psd", "a/zeta.clip"]));
    assert_eq!(groups[3].files, paths(&["b/photo.jpg", "b/photo.cr2"]));
}

#[test]
fn linked_operation_impact_includes_every_member_and_puts_primary_first() {
    let input = paths(&[
        "album/IMG_0001.JPG",
        "album/img_0001.jpeg",
        "album/img_0001.cr2",
        "album/img_0001.nef",
        "album/other.jpg",
    ]);
    for target in [
        "album/IMG_0001.JPG",
        "album/img_0001.jpeg",
        "album/img_0001.cr2",
        "album/img_0001.nef",
    ] {
        let impact =
            linked_operation_impact(&input, Path::new(target), GroupingPreference::JpegFirst);
        assert_eq!(impact.group_kind, Some(PairedGroupKind::RawAndJpeg));
        assert_eq!(
            impact.affected_paths,
            paths(&[
                "album/IMG_0001.JPG",
                "album/img_0001.cr2",
                "album/img_0001.jpeg",
                "album/img_0001.nef",
            ]),
            "target {target} must pull in every member with the JpegFirst primary first"
        );
        assert_eq!(
            impact.file_names(),
            owned(&[
                "IMG_0001.JPG",
                "img_0001.cr2",
                "img_0001.jpeg",
                "img_0001.nef",
            ])
        );
        assert_eq!(impact.len(), 4);
        assert!(!impact.is_empty());

        let raw_first =
            linked_operation_impact(&input, Path::new(target), GroupingPreference::RawFirst);
        assert_eq!(raw_first.group_kind, Some(PairedGroupKind::RawAndJpeg));
        assert_eq!(
            raw_first.affected_paths,
            paths(&[
                "album/img_0001.cr2",
                "album/IMG_0001.JPG",
                "album/img_0001.jpeg",
                "album/img_0001.nef",
            ]),
            "target {target} must pull in every member with the RawFirst primary first"
        );
        assert_eq!(raw_first.len(), raw_first.affected_paths.len());
    }

    let solo = linked_operation_impact(
        &input,
        Path::new("album/other.jpg"),
        GroupingPreference::JpegFirst,
    );
    assert_eq!(solo.group_kind, None);
    assert_eq!(solo.affected_paths, paths(&["album/other.jpg"]));
    assert_eq!(solo.file_names(), owned(&["other.jpg"]));
    assert_eq!(solo.len(), 1);
    assert!(!solo.is_empty());

    let absent = linked_operation_impact(
        &input,
        Path::new("elsewhere/ghost.cr2"),
        GroupingPreference::RawFirst,
    );
    assert_eq!(absent.group_kind, None);
    assert_eq!(absent.affected_paths, paths(&["elsewhere/ghost.cr2"]));
    assert_eq!(absent.len(), 1);

    let empty = linked_operation_impact(
        &[],
        Path::new("album/solo.jpg"),
        GroupingPreference::JpegFirst,
    );
    assert_eq!(empty.group_kind, None);
    assert_eq!(empty.affected_paths, paths(&["album/solo.jpg"]));
}

#[test]
fn linked_operation_impact_for_psd_clip_always_lists_clip_sidecar() {
    let input = paths(&["art/cover.psd", "art/cover.clip", "art/extra.jpg"]);
    assert_eq!(
        FormatKind::from_path(Path::new("art/cover.clip")),
        None,
        ".clip is a sidecar only and must never be reported as a decodable format"
    );
    for target in ["art/cover.psd", "art/cover.clip"] {
        for preference in [GroupingPreference::JpegFirst, GroupingPreference::RawFirst] {
            let impact = linked_operation_impact(&input, Path::new(target), preference);
            assert_eq!(impact.group_kind, Some(PairedGroupKind::PsdAndClip));
            assert_eq!(
                impact.affected_paths,
                paths(&["art/cover.psd", "art/cover.clip"]),
                "target {target} must keep the .psd primary first and never omit the .clip sidecar"
            );
            assert_eq!(impact.file_names(), owned(&["cover.psd", "cover.clip"]));
            assert_eq!(impact.len(), 2);
        }
    }

    let psb = linked_operation_impact(
        &input,
        Path::new("art/cover.psb"),
        GroupingPreference::JpegFirst,
    );
    assert_eq!(psb.group_kind, None);
    assert_eq!(psb.affected_paths, paths(&["art/cover.psb"]));

    let default_impact = LinkedOperationImpact::default();
    assert_eq!(default_impact.group_kind, None);
    assert!(default_impact.is_empty());
    assert_eq!(default_impact.len(), 0);
    assert_eq!(default_impact.file_names(), Vec::<String>::new());
}

#[test]
fn grouping_module_is_public_and_core_symbols_are_reexported_at_crate_root() {
    assert!(rv_core::grouping::PairedFormat::Clip.is_sidecar());
    assert_eq!(
        rv_core::grouping::classify_paired_format(Path::new("a.CR2")),
        Some(PairedFormat::Raw)
    );
    assert_eq!(
        rv_core::grouping::GroupingSettings::default(),
        GroupingSettings::default()
    );
}

#[test]
fn collapse_paired_files_respects_preference_order_and_remaps_selection() {
    let input = paths(&[
        "album/a.jpg",
        "album/pair.cr2",
        "album/pair.jpg",
        "album/z.png",
    ]);

    // JpegFirst collapses pair.cr2 and remaps selection on pair.cr2 -> pair.jpg (index 1).
    let (collapsed_jpg, idx_from_raw) = collapse_paired_files(
        &input,
        Some(Path::new("album/pair.cr2")),
        GroupingPreference::JpegFirst,
    );
    assert_eq!(
        collapsed_jpg,
        paths(&["album/a.jpg", "album/pair.jpg", "album/z.png"])
    );
    assert_eq!(idx_from_raw, Some(1));

    // Visible selection preserves its index in the collapsed list.
    let (_, idx_from_z) = collapse_paired_files(
        &input,
        Some(Path::new("album/z.png")),
        GroupingPreference::JpegFirst,
    );
    assert_eq!(idx_from_z, Some(2));

    // RawFirst collapses pair.jpg and remaps selection on pair.jpg -> pair.cr2 (index 1).
    let (collapsed_raw, idx_from_jpg) = collapse_paired_files(
        &input,
        Some(Path::new("album/pair.jpg")),
        GroupingPreference::RawFirst,
    );
    assert_eq!(
        collapsed_raw,
        paths(&["album/a.jpg", "album/pair.cr2", "album/z.png"])
    );
    assert_eq!(idx_from_jpg, Some(1));

    // Multiple RAWs + JPEGs in the same group keep only the single preference primary.
    let multi = paths(&[
        "album/shot.dng",
        "album/shot.cr2",
        "album/shot.jpeg",
        "album/shot.jpg",
    ]);
    let (multi_raw, multi_raw_idx) = collapse_paired_files(
        &multi,
        Some(Path::new("album/shot.jpg")),
        GroupingPreference::RawFirst,
    );
    assert_eq!(multi_raw, paths(&["album/shot.cr2"]));
    assert_eq!(multi_raw_idx, Some(0));

    let (multi_jpg, multi_jpg_idx) = collapse_paired_files(
        &multi,
        Some(Path::new("album/shot.dng")),
        GroupingPreference::JpegFirst,
    );
    assert_eq!(multi_jpg, paths(&["album/shot.jpeg"]));
    assert_eq!(multi_jpg_idx, Some(0));
}

#[test]
fn collapse_paired_files_keeps_isolated_cross_dir_and_psd_clip_and_handles_empty() {
    let input = paths(&[
        "a/solo.cr2",
        "a/other.jpg",
        "a/shared.jpg",
        "b/shared.cr2",
        "a/art.psd",
        "a/art.clip",
    ]);

    let (collapsed, idx) = collapse_paired_files(&input, None, GroupingPreference::JpegFirst);
    assert_eq!(collapsed, input);
    assert_eq!(idx, Some(0));

    let (empty, empty_idx) = collapse_paired_files(
        &[],
        Some(Path::new("a/solo.cr2")),
        GroupingPreference::RawFirst,
    );
    assert!(empty.is_empty());
    assert_eq!(empty_idx, None);
}
