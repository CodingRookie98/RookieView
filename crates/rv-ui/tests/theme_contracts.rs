// SPDX-License-Identifier: GPL-3.0-only
//! BL-019 theme palette/clear-color contract and hardcoded source color guard.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rv_core::ThemePreference;
use rv_ui::theme::{ThemePalette, rgb_u32_to_rgba_f32};

#[test]
fn theme_preference_and_os_appearance_drive_distinct_render_keys_and_clear_colors() {
    let dark = ThemePalette::from_preference(ThemePreference::Dark, false);
    let light = ThemePalette::from_preference(ThemePreference::Light, false);
    assert_ne!(dark.canvas_bg, light.canvas_bg);
    assert_ne!(
        rgb_u32_to_rgba_f32(dark.canvas_bg),
        rgb_u32_to_rgba_f32(light.canvas_bg)
    );

    let system_dark = ThemePalette::from_preference(ThemePreference::System, true);
    let system_light = ThemePalette::from_preference(ThemePreference::System, false);
    assert_ne!(system_dark.canvas_bg, system_light.canvas_bg);
    assert_ne!(
        rgb_u32_to_rgba_f32(system_dark.canvas_bg),
        rgb_u32_to_rgba_f32(system_light.canvas_bg)
    );

    let dark_os_light = ThemePalette::from_preference(ThemePreference::Dark, false);
    let dark_os_dark = ThemePalette::from_preference(ThemePreference::Dark, true);
    assert_eq!(dark_os_light.canvas_bg, dark_os_dark.canvas_bg);
    assert_eq!(
        rgb_u32_to_rgba_f32(dark_os_light.canvas_bg),
        rgb_u32_to_rgba_f32(dark_os_dark.canvas_bg)
    );
}

fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_rust_files(&path, out);
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.ends_with(".rs") || name == "theme.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        out.push(path);
    }
}

fn strip_cfg_test_blocks(source: &str) -> String {
    const ATTR: &str = "#[cfg(test)]";
    let bytes = source.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if source[i..].starts_with(ATTR) {
            let mut j = i + ATTR.len();
            while j < bytes.len() && bytes[j] != b'{' && bytes[j] != b';' {
                j += 1;
            }
            if j >= bytes.len() {
                break;
            }
            if bytes[j] == b';' {
                i = j + 1;
                continue;
            }
            let mut depth = 0usize;
            while j < bytes.len() {
                match bytes[j] {
                    b'{' => {
                        depth += 1;
                        j += 1;
                    }
                    b'}' => {
                        depth = depth.saturating_sub(1);
                        j += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    b'"' => {
                        j += 1;
                        while j < bytes.len() {
                            if bytes[j] == b'\\' {
                                j = (j + 2).min(bytes.len());
                            } else if bytes[j] == b'"' {
                                j += 1;
                                break;
                            } else {
                                j += 1;
                            }
                        }
                    }
                    b'\'' => {
                        if j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                            let mut k = j + 2;
                            while k < bytes.len() && bytes[k] != b'\'' && bytes[k] != b'\n' {
                                k += 1;
                            }
                            if k < bytes.len() && bytes[k] == b'\'' {
                                j = k + 1;
                            } else {
                                j += 1;
                            }
                        } else if j + 2 < bytes.len() && bytes[j + 2] == b'\'' {
                            j += 3;
                        } else {
                            j += 1;
                        }
                    }
                    b'/' if j + 1 < bytes.len() && bytes[j + 1] == b'/' => {
                        j += 2;
                        while j < bytes.len() && bytes[j] != b'\n' {
                            j += 1;
                        }
                    }
                    b'/' if j + 1 < bytes.len() && bytes[j + 1] == b'*' => {
                        j += 2;
                        while j + 1 < bytes.len() && !(bytes[j] == b'*' && bytes[j + 1] == b'/') {
                            j += 1;
                        }
                        j = (j + 2).min(bytes.len());
                    }
                    _ => j += 1,
                }
            }
            out.push('\n');
            i = j;
            continue;
        }
        let Some(ch) = source[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn hardcoded_hex_colors(code: &str) -> Vec<String> {
    let lower = code.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let prefix_len = if bytes[i..].starts_with(b"rgba(0x") {
            7
        } else if bytes[i..].starts_with(b"rgb(0x") {
            6
        } else {
            i += 1;
            continue;
        };
        let start = i + prefix_len;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
            end += 1;
        }
        if end > start {
            out.push(lower[start..end].to_owned());
        }
        i = end.max(i + 1);
    }
    out
}

#[test]
fn ui_source_contains_no_unlisted_hardcoded_hex_colors() {
    let src_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rust_files(&src_root, &mut files);
    assert!(
        !files.is_empty(),
        "rv-ui src tree should contain Rust files"
    );

    let mut actual: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for path in files {
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let without_tests = strip_cfg_test_blocks(&source);
        let mut code = String::new();
        for line in without_tests.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            let code_part = line.split("//").next().unwrap_or(line);
            code.push_str(code_part);
            code.push('\n');
        }
        let colors = hardcoded_hex_colors(&code);
        if colors.is_empty() {
            continue;
        }
        let relative = path
            .strip_prefix(&src_root)
            .unwrap_or_else(|_| panic!("src path prefix: {}", path.display()))
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let entry = actual.entry(relative).or_default();
        for color in colors {
            *entry.entry(color).or_insert(0) += 1;
        }
    }

    let allowed: BTreeMap<String, BTreeMap<String, usize>> = [
        (
            "chrome/osd_and_status.rs",
            vec![
                ("1d4ed8e6", 1),
                ("60a5fa", 1),
                ("ffffff", 4),
                ("dc2626", 1),
                ("1e3a8a", 1),
                ("3b82f6", 1),
                ("14532d", 1),
                ("22c55e", 1),
            ],
        ),
        (
            "modes/slideshow_badge.rs",
            vec![("1f5faa", 1), ("3b82f6", 1), ("ffffff", 1)],
        ),
    ]
    .into_iter()
    .map(|(file, colors)| {
        (
            file.to_owned(),
            colors
                .into_iter()
                .map(|(color, count)| (color.to_owned(), count))
                .collect(),
        )
    })
    .collect();

    assert_eq!(
        actual, allowed,
        "hardcoded rgb(0x../rgba(0x.. colors must live in ThemePalette; only the known status components are allowed"
    );
}
