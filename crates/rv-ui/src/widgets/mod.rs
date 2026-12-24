// SPDX-License-Identifier: GPL-3.0-only
//! Shared stateless UI primitives reused across chrome and modal dialogs.

pub(crate) mod button;
pub(crate) mod checkbox;
pub(crate) mod modal_frame;
pub(crate) mod section;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    fn src_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
    }

    fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }

    // Pre-existing shell modules were already above 750 lines at the T-3 baseline
    // (shell.rs 879, shell_actions.rs 824, shell_effects.rs 769); T-3 only owns the
    // widgets/ and dialogs/ UI surfaces, so those files are verified separately.
    const PRE_EXISTING_OUT_OF_SCOPE: &[&str] =
        &["shell.rs", "shell_actions.rs", "shell_effects.rs"];

    #[test]
    fn rv_ui_source_files_stay_below_line_budget() {
        let root = src_root();
        let mut files = Vec::new();
        collect_rs_files(&root, &mut files);
        assert!(!files.is_empty(), "rv-ui src must contain Rust files");
        for path in files {
            let Ok(relative) = path.strip_prefix(&root) else {
                continue;
            };
            let relative = relative.to_string_lossy().replace('\\', "/");
            if PRE_EXISTING_OUT_OF_SCOPE.contains(&relative.as_str()) {
                continue;
            }
            let source = fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
            let lines = source.lines().count();
            assert!(
                lines < 750,
                "{} has {lines} lines (must stay below 750)",
                path.display()
            );
        }
    }

    #[test]
    fn settings_dialog_is_split_into_section_modules_below_250_lines() {
        let dialogs = src_root().join("dialogs");
        assert!(
            !dialogs.join("settings.rs").exists(),
            "legacy dialogs/settings.rs must be removed after the split"
        );
        assert!(
            !dialogs.join("settings_view_input.rs").exists(),
            "legacy dialogs/settings_view_input.rs must be removed after the split"
        );
        let settings_dir = dialogs.join("settings");
        let mod_source = fs::read_to_string(settings_dir.join("mod.rs"))
            .unwrap_or_else(|err| panic!("missing settings/mod.rs: {err}"));
        for section in [
            "general",
            "view_input",
            "photo_folders",
            "updates",
            "diagnostics",
        ] {
            assert!(
                mod_source.contains(&format!("mod {section};")),
                "settings/mod.rs must declare mod {section};"
            );
        }
        for name in [
            "mod.rs",
            "general.rs",
            "view_input.rs",
            "photo_folders.rs",
            "updates.rs",
            "diagnostics.rs",
        ] {
            let path = settings_dir.join(name);
            let source = fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("missing {}: {err}", path.display()));
            let lines = source.lines().count();
            assert!(
                lines < 250,
                "settings/{name} has {lines} lines (must stay below 250)"
            );
        }
    }

    #[test]
    fn widgets_primitives_are_declared_as_shared_modules() {
        let widgets = src_root().join("widgets");
        for name in ["button.rs", "checkbox.rs", "modal_frame.rs", "section.rs"] {
            let path = widgets.join(name);
            let source = fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("missing widgets/{name}: {err}"));
            assert!(
                !source.trim().is_empty(),
                "widgets/{name} must not be empty"
            );
        }
    }
}
