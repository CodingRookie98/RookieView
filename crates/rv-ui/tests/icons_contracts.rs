// SPDX-License-Identifier: GPL-3.0-only
//! Contract tests for the embedded monochrome UI icon set.

use std::fs;
use std::path::{Path, PathBuf};

use rv_ui::icons::{ALL, UiIcon, icon, icon_svg_bytes};

const EXPECTED_VARIANTS: &[UiIcon] = &[
    UiIcon::X,
    UiIcon::Copy,
    UiIcon::List,
    UiIcon::Image,
    UiIcon::Folder,
    UiIcon::Pencil,
    UiIcon::Save,
    UiIcon::ExternalLink,
    UiIcon::Info,
    UiIcon::MapPin,
    UiIcon::Minus,
    UiIcon::Plus,
    UiIcon::RotateCw,
    UiIcon::ChevronLeft,
    UiIcon::ChevronRight,
    UiIcon::Play,
    UiIcon::Pause,
    UiIcon::SkipBack,
    UiIcon::SkipForward,
    UiIcon::RotateCcw,
    UiIcon::Maximize,
    UiIcon::Minimize,
    UiIcon::Expand,
    UiIcon::Shrink,
    UiIcon::Lock,
    UiIcon::Unlock,
    UiIcon::Square,
];

fn expected_file_name(icon: UiIcon) -> &'static str {
    match icon {
        UiIcon::X => "x.svg",
        UiIcon::Copy => "copy.svg",
        UiIcon::List => "list.svg",
        UiIcon::Image => "image.svg",
        UiIcon::Folder => "folder.svg",
        UiIcon::Pencil => "pencil.svg",
        UiIcon::Save => "save.svg",
        UiIcon::ExternalLink => "external-link.svg",
        UiIcon::Info => "info.svg",
        UiIcon::MapPin => "map-pin.svg",
        UiIcon::Minus => "minus.svg",
        UiIcon::Plus => "plus.svg",
        UiIcon::RotateCw => "rotate-cw.svg",
        UiIcon::ChevronLeft => "chevron-left.svg",
        UiIcon::ChevronRight => "chevron-right.svg",
        UiIcon::Play => "play.svg",
        UiIcon::Pause => "pause.svg",
        UiIcon::SkipBack => "skip-back.svg",
        UiIcon::SkipForward => "skip-forward.svg",
        UiIcon::RotateCcw => "rotate-ccw.svg",
        UiIcon::Maximize => "maximize.svg",
        UiIcon::Minimize => "minimize.svg",
        UiIcon::Expand => "expand.svg",
        UiIcon::Shrink => "shrink.svg",
        UiIcon::Lock => "lock.svg",
        UiIcon::Unlock => "unlock.svg",
        UiIcon::Square => "square.svg",
    }
}

fn icons_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("icons")
        .join("ui")
}

fn attribute_values<'a>(svg: &'a str, attribute: &str) -> Vec<&'a str> {
    let needle = format!("{attribute}=\"");
    let mut values = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find(&needle) {
        let after = &rest[start + needle.len()..];
        let Some(end) = after.find('"') else {
            break;
        };
        values.push(&after[..end]);
        rest = &after[end + 1..];
    }
    values
}

fn contains_emoji_or_pictograph(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{1F000}'..='\u{1FAFF}'
                | '\u{2600}'..='\u{27BF}'
                | '\u{2B00}'..='\u{2BFF}'
                | '\u{FE0F}'
                | '\u{20E3}'
        )
    })
}

#[test]
fn all_variants_are_enumerated_once_without_omissions() {
    assert_eq!(ALL.len(), EXPECTED_VARIANTS.len());
    let mut unique = Vec::new();
    for &variant in ALL {
        assert!(
            !unique.contains(&variant),
            "ALL contains duplicate variant {variant:?}"
        );
        unique.push(variant);
    }
    for expected in EXPECTED_VARIANTS {
        assert!(
            unique.contains(expected),
            "missing variant {expected:?} from ALL"
        );
    }
    // Exhaustive match: adding a variant without updating this test fails to compile.
    for &variant in ALL {
        assert!(!expected_file_name(variant).is_empty());
    }
}

#[test]
fn every_variant_embeds_its_svg_asset_from_disk() {
    let dir = icons_dir();
    for &variant in ALL {
        let file_name = expected_file_name(variant);
        let path = dir.join(file_name);
        let on_disk =
            fs::read(&path).unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        let embedded = icon_svg_bytes(variant);
        assert_eq!(
            embedded,
            on_disk.as_slice(),
            "embedded bytes differ from {file_name}"
        );
        assert!(!embedded.is_empty(), "empty SVG for {file_name}");
    }
}

#[test]
fn asset_directory_contains_only_registered_svg_files() {
    let dir = icons_dir();
    let mut registered: Vec<String> = ALL
        .iter()
        .map(|&variant| expected_file_name(variant).to_owned())
        .collect();
    registered.sort();
    let mut found: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", dir.display()))
        .map(|entry| {
            entry
                .unwrap_or_else(|err| panic!("cannot enumerate {}: {err}", dir.display()))
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".svg"))
        .collect();
    found.sort();
    assert_eq!(found, registered);
}

#[test]
fn svg_assets_are_monochrome_24px_stroke_icons() {
    for &variant in ALL {
        let file_name = expected_file_name(variant);
        let text = std::str::from_utf8(icon_svg_bytes(variant))
            .unwrap_or_else(|err| panic!("{file_name} is not UTF-8: {err}"));
        assert!(text.contains("<svg"), "{file_name}: missing <svg");
        assert!(text.contains("</svg>"), "{file_name}: missing </svg>");
        assert!(
            text.contains("viewBox=\"0 0 24 24\""),
            "{file_name}: viewBox must be 0 0 24 24"
        );
        assert!(
            !text.contains("<text") && !text.contains("<image") && !text.contains("style="),
            "{file_name}: must be pure outline vector markup"
        );
        assert!(
            !text.contains('#'),
            "{file_name}: hex colors are not allowed"
        );
        assert!(
            !contains_emoji_or_pictograph(text),
            "{file_name}: emoji or pictographs are not allowed"
        );

        let fills = attribute_values(text, "fill");
        assert!(!fills.is_empty(), "{file_name}: missing fill attribute");
        assert!(
            fills.iter().all(|value| *value == "none"),
            "{file_name}: fill must be none, got {fills:?}"
        );

        let strokes = attribute_values(text, "stroke");
        assert!(!strokes.is_empty(), "{file_name}: missing stroke attribute");
        assert!(
            strokes
                .iter()
                .all(|value| matches!(*value, "currentColor" | "black")),
            "{file_name}: stroke must be currentColor or black, got {strokes:?}"
        );

        let widths = attribute_values(text, "stroke-width");
        assert!(!widths.is_empty(), "{file_name}: missing stroke-width");
        for width in widths {
            let parsed: f32 = width
                .parse()
                .unwrap_or_else(|_| panic!("{file_name}: invalid stroke-width {width}"));
            assert!(
                (1.5..=2.5).contains(&parsed),
                "{file_name}: stroke-width {parsed} out of range"
            );
        }

        let linecaps = attribute_values(text, "stroke-linecap");
        assert!(!linecaps.is_empty(), "{file_name}: missing stroke-linecap");
        assert!(
            linecaps.iter().all(|value| *value == "round"),
            "{file_name}: stroke-linecap must be round"
        );
        let linejoins = attribute_values(text, "stroke-linejoin");
        assert!(
            !linejoins.is_empty(),
            "{file_name}: missing stroke-linejoin"
        );
        assert!(
            linejoins.iter().all(|value| *value == "round"),
            "{file_name}: stroke-linejoin must be round"
        );
    }
}

#[test]
fn icon_helper_builds_svg_elements_for_every_variant() {
    for &variant in ALL {
        let element: gpui::Svg = icon(variant, 16.0, 0xe5e7eb);
        drop(element);
    }
}

#[test]
fn lucide_license_is_present_with_copyright_and_grant() {
    let license_path = icons_dir().join("LICENSE-lucide.txt");
    let license = fs::read_to_string(&license_path)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", license_path.display()));
    assert!(license.contains("ISC License"));
    assert!(license.contains("Lucide Icons and Contributors"));
    assert!(license.contains("Permission to use, copy, modify"));
}

const LEGACY_UI_GLYPHS: &[char] = &[
    '🖼', '📁', '📋', '☰', '✏', 'ⓘ', '✕', '⧉', '↻', '◀', '▶', '⛶', '⤢', '×', '—', '－', '＋', '−',
    '❐', '□',
];

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn scanned_ui_source_files() -> Vec<PathBuf> {
    let src = src_dir();
    let chrome = src.join("chrome");
    let mut files: Vec<PathBuf> = fs::read_dir(&chrome)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", chrome.display()))
        .map(|entry| {
            entry
                .unwrap_or_else(|err| panic!("cannot enumerate {}: {err}", chrome.display()))
                .path()
        })
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "chrome source directory is empty");
    files.push(src.join("modes").join("animation_bar.rs"));
    for dialog in [
        "about.rs",
        "photo_folders.rs",
        "bookmarks.rs",
        "file_navigator.rs",
    ] {
        files.push(src.join("dialogs").join(dialog));
    }
    files
}

fn icon_replacement_source_files() -> Vec<PathBuf> {
    let src = src_dir();
    let mut files = vec![
        src.join("chrome").join("context_menu.rs"),
        src.join("chrome").join("exif_overlay.rs"),
        src.join("chrome").join("hover_bar.rs"),
        src.join("chrome").join("menubar.rs"),
        src.join("chrome").join("titlebar.rs"),
        src.join("modes").join("animation_bar.rs"),
    ];
    for dialog in [
        "about.rs",
        "photo_folders.rs",
        "bookmarks.rs",
        "file_navigator_chrome.rs",
    ] {
        files.push(src.join("dialogs").join(dialog));
    }
    files
}

#[test]
fn ui_sources_are_free_of_legacy_symbol_glyphs() {
    for path in scanned_ui_source_files() {
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        for &glyph in LEGACY_UI_GLYPHS {
            assert!(
                !source.contains(glyph),
                "{} still contains legacy glyph {glyph:?}",
                path.display()
            );
        }
    }
}

#[test]
fn icon_replacement_sites_use_the_icons_module() {
    for path in icon_replacement_source_files() {
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        assert!(
            source.contains("crate::icons"),
            "{} does not import the icons module",
            path.display()
        );
        assert!(
            source.contains("UiIcon::"),
            "{} does not reference a UiIcon variant",
            path.display()
        );
        assert!(
            source.contains("icon(") || source.contains("icon_action_button("),
            "{} does not render an embedded SVG icon",
            path.display()
        );
    }
}
