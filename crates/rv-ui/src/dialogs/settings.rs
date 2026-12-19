// SPDX-License-Identifier: GPL-3.0-only
//! Extensible Settings dialog: left category registry + right form sections.

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb, rgba,
};
use rv_core::{
    Command, DEFAULT_UPDATE_MANIFEST_URL, EscAction, InputProfile, MAX_PHOTO_FOLDERS,
    NavBoundaryPolicy, ThemePreference, UpdateChannel, UpdateMode, UpdateState, ViewSnapshot,
};

use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{SettingsSection, ShellUiState, UiAction, UiModalKind};

/// Declarative Settings category registration entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsSectionSpec {
    pub section: SettingsSection,
    pub title_key: &'static str,
    pub icon: UiIcon,
}

/// Registered Settings categories. Future versions extend this registry and add a render arm.
pub const SETTINGS_SECTIONS: &[SettingsSectionSpec] = &[
    SettingsSectionSpec {
        section: SettingsSection::General,
        title_key: "settings-section-general",
        icon: UiIcon::Info,
    },
    SettingsSectionSpec {
        section: SettingsSection::ViewInput,
        title_key: "settings-section-view-input",
        icon: UiIcon::Image,
    },
    SettingsSectionSpec {
        section: SettingsSection::PhotoFolders,
        title_key: "settings-section-photo-folders",
        icon: UiIcon::Folder,
    },
    SettingsSectionSpec {
        section: SettingsSection::Updates,
        title_key: "settings-section-updates",
        icon: UiIcon::RotateCw,
    },
    SettingsSectionSpec {
        section: SettingsSection::Diagnostics,
        title_key: "settings-section-diagnostics",
        icon: UiIcon::List,
    },
];

/// Reserved future extension slots rendered as inactive placeholders in the sidebar.
pub const RESERVED_SETTINGS_SLOTS: &[&str] = &[
    "settings-slot-decoding",
    "settings-slot-color-hdr",
    "settings-slot-associations",
    "settings-slot-context-menu",
    "settings-slot-shortcuts",
];

/// Applies one linked checkbox toggle to the current [`UpdateMode`].
///
/// Level 1 = automatic checks, level 2 = automatic download, level 3 = apply on exit.
/// Checking a deeper level implies all shallower levels; unchecking disables deeper ones.
pub fn mode_after_toggle(current: UpdateMode, level: u8, checked: bool) -> UpdateMode {
    match (level, checked) {
        (1, true) => UpdateMode::CheckOnly,
        (1, false) => UpdateMode::Manual,
        (2, true) => UpdateMode::AutoDownload,
        (2, false) => UpdateMode::CheckOnly,
        (3, true) => UpdateMode::AutoApplyOnExit,
        (3, false) => UpdateMode::AutoDownload,
        _ => current,
    }
}

fn option_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.btn_bg
    };
    let border = if active {
        palette.btn_active_border
    } else {
        palette.btn_border
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.btn_text
    };
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.btn_hover
    };
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .text_xs()
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(label.into())
        .into_any_element()
}

fn icon_button(
    id: impl Into<gpui::ElementId>,
    glyph: UiIcon,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let hover_bg = palette.btn_active_hover;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(palette.btn_bg))
        .text_color(rgb(palette.btn_text))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(glyph, 12.0, palette.btn_text))
        .into_any_element()
}

fn heading(label: String, palette: &ThemePalette) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(palette.text_muted))
        .child(label)
        .into_any_element()
}

fn button_row(children: Vec<AnyElement>) -> AnyElement {
    let mut row = div().flex().flex_row().flex_wrap().gap_1();
    for child in children {
        row = row.child(child);
    }
    row.into_any_element()
}

fn checkbox_row(
    id: impl Into<gpui::ElementId>,
    label: String,
    checked: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let box_border = if checked {
        palette.btn_active_border
    } else {
        palette.btn_border
    };
    let hover_bg = palette.row_alt_bg;
    let mut indicator = div()
        .w(px(14.0))
        .h(px(14.0))
        .rounded_sm()
        .border_1()
        .border_color(rgb(box_border))
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(palette.surface_bg));
    if checked {
        indicator = indicator.child(
            div()
                .w(px(8.0))
                .h(px(8.0))
                .rounded_sm()
                .bg(rgb(palette.accent_text)),
        );
    }
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .py_1()
        .rounded_sm()
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(indicator)
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_primary))
                .child(label),
        )
        .into_any_element()
}

fn restart_badge(tr: &Translator, palette: &ThemePalette) -> AnyElement {
    div()
        .px_2()
        .py(px(2.0))
        .rounded_sm()
        .bg(rgb(palette.btn_active_bg))
        .text_xs()
        .text_color(rgb(palette.accent_text))
        .child(tr.t("settings-restart-required"))
        .into_any_element()
}

fn section_tab(
    spec: &SettingsSectionSpec,
    active: bool,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let bg = if active {
        palette.btn_active_bg
    } else {
        palette.row_bg
    };
    let hover_bg = if active {
        palette.btn_active_hover
    } else {
        palette.row_alt_bg
    };
    let text_color = if active {
        palette.btn_active_text
    } else {
        palette.text_secondary
    };
    let action = UiAction::SetSettingsSection(spec.section);
    let id = SharedString::from(format!("rv-settings-tab-{:?}", spec.section).to_lowercase());
    div()
        .id(id)
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .text_xs()
        .text_color(rgb(text_color))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(spec.icon, 13.0, text_color))
        .child(tr.t(spec.title_key))
        .into_any_element()
}

fn render_general_section(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let theme_buttons = vec![
        option_button(
            "rv-settings-theme-system",
            tr.t("settings-theme-system"),
            snap.theme == ThemePreference::System,
            palette,
            UiAction::Dispatch(Command::SetTheme(ThemePreference::System)),
            cx,
        ),
        option_button(
            "rv-settings-theme-dark",
            tr.t("settings-theme-dark"),
            snap.theme == ThemePreference::Dark,
            palette,
            UiAction::Dispatch(Command::SetTheme(ThemePreference::Dark)),
            cx,
        ),
        option_button(
            "rv-settings-theme-light",
            tr.t("settings-theme-light"),
            snap.theme == ThemePreference::Light,
            palette,
            UiAction::Dispatch(Command::SetTheme(ThemePreference::Light)),
            cx,
        ),
    ];
    let is_auto = matches!(snap.language, rv_core::LanguagePreference::Auto);
    let is_en = matches!(
        snap.language,
        rv_core::LanguagePreference::Explicit(code) if code.eq_ignore_ascii_case("en")
    );
    let is_zh = matches!(
        snap.language,
        rv_core::LanguagePreference::Explicit(code) if code.eq_ignore_ascii_case("zh-cn")
    );
    let lang_buttons = vec![
        option_button(
            "rv-settings-lang-auto",
            tr.t("settings-language-auto"),
            is_auto,
            palette,
            UiAction::Dispatch(Command::SetLanguage(rv_core::LanguagePreference::Auto)),
            cx,
        ),
        option_button(
            "rv-settings-lang-en",
            tr.t("settings-language-en"),
            is_en,
            palette,
            UiAction::Dispatch(Command::SetLanguage(rv_core::LanguagePreference::Explicit(
                "en".to_owned(),
            ))),
            cx,
        ),
        option_button(
            "rv-settings-lang-zh",
            tr.t("settings-language-zh-cn"),
            is_zh,
            palette,
            UiAction::Dispatch(Command::SetLanguage(rv_core::LanguagePreference::Explicit(
                "zh-CN".to_owned(),
            ))),
            cx,
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(heading(tr.t("settings-theme-label"), palette))
        .child(button_row(theme_buttons))
        .child(heading(tr.t("settings-language-label"), palette))
        .child(button_row(lang_buttons))
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-instant-apply-hint")),
        )
        .into_any_element()
}

fn render_view_input_section(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let profile_buttons = vec![
        option_button(
            "rv-settings-profile-default",
            tr.t("settings-input-profile-default"),
            snap.input_profile == InputProfile::BandiViewDefault,
            palette,
            UiAction::Dispatch(Command::SetInputProfile(InputProfile::BandiViewDefault)),
            cx,
        ),
        option_button(
            "rv-settings-profile-classic",
            tr.t("settings-input-profile-classic"),
            snap.input_profile == InputProfile::ClassicZoom,
            palette,
            UiAction::Dispatch(Command::SetInputProfile(InputProfile::ClassicZoom)),
            cx,
        ),
    ];
    let esc_buttons = vec![
        option_button(
            "rv-settings-esc-exit",
            tr.t("settings-esc-exit-app"),
            snap.esc_action == EscAction::ExitApp,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitApp)),
            cx,
        ),
        option_button(
            "rv-settings-esc-fs-only",
            tr.t("settings-esc-exit-fullscreen-only"),
            snap.esc_action == EscAction::ExitFullscreenOnly,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitFullscreenOnly)),
            cx,
        ),
        option_button(
            "rv-settings-esc-fs-then-app",
            tr.t("settings-esc-exit-fullscreen-then-app"),
            snap.esc_action == EscAction::ExitFullscreenThenApp,
            palette,
            UiAction::Dispatch(Command::SetEscAction(EscAction::ExitFullscreenThenApp)),
            cx,
        ),
    ];
    let nav_buttons = vec![
        option_button(
            "rv-settings-nav-stop",
            tr.t("settings-nav-boundary-stop"),
            snap.nav_boundary == NavBoundaryPolicy::StopWithHint,
            palette,
            UiAction::Dispatch(Command::SetNavBoundary(NavBoundaryPolicy::StopWithHint)),
            cx,
        ),
        option_button(
            "rv-settings-nav-wrap",
            tr.t("settings-nav-boundary-wrap"),
            snap.nav_boundary == NavBoundaryPolicy::Wrap,
            palette,
            UiAction::Dispatch(Command::SetNavBoundary(NavBoundaryPolicy::Wrap)),
            cx,
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(heading(tr.t("settings-input-profile-label"), palette))
        .child(button_row(profile_buttons))
        .child(heading(tr.t("settings-esc-action-label"), palette))
        .child(button_row(esc_buttons))
        .child(heading(tr.t("settings-nav-boundary-label"), palette))
        .child(button_row(nav_buttons))
        .into_any_element()
}

fn render_photo_folders_section(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let count = snap.photo_folders.len();
    let at_limit = count >= MAX_PHOTO_FOLDERS;
    let count_label = tr.t_args(
        "settings-photo-folders-count",
        &[
            ("count", FluentValue::from(count.to_string())),
            ("max", FluentValue::from(MAX_PHOTO_FOLDERS.to_string())),
        ],
    );
    let mut body = div().flex().flex_col().gap_2().child(
        div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(count_label),
            )
            .child(if at_limit {
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(tr.t("settings-photo-folders-limit"))
                    .into_any_element()
            } else {
                option_button(
                    "rv-settings-photo-add",
                    tr.t("settings-photo-folders-add"),
                    true,
                    palette,
                    UiAction::PickPhotoFolder,
                    cx,
                )
            }),
    );
    if snap.photo_folders.is_empty() {
        body = body.child(
            div()
                .py_2()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-photo-folders-empty")),
        );
        return body.into_any_element();
    }
    let mut list = div().flex().flex_col().gap(px(2.0));
    for (index, path) in snap.photo_folders.iter().enumerate() {
        let row_id = SharedString::from(format!("rv-settings-photo-{index}"));
        let remove_id = SharedString::from(format!("rv-settings-photo-remove-{index}"));
        let display: SharedString = path.display().to_string().into();
        let action = UiAction::Dispatch(Command::RemovePhotoFolder(index));
        list = list.child(
            div()
                .id(row_id)
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py(px(2.0))
                .rounded_sm()
                .bg(rgb(palette.row_alt_bg))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(rgb(palette.text_primary))
                        .child(display),
                )
                .child(
                    div()
                        .id(remove_id)
                        .flex()
                        .items_center()
                        .justify_center()
                        .px_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(rgb(palette.btn_bg))
                        .hover({
                            let hover = palette.btn_hover;
                            move |style| style.bg(rgb(hover))
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.handle_ui_action(action.clone(), window, cx);
                        }))
                        .child(icon(UiIcon::X, 11.0, palette.btn_text)),
                ),
        );
    }
    body.child(list).into_any_element()
}

fn update_status_text(snap: &ViewSnapshot<'_>, tr: &Translator) -> Option<String> {
    match snap.update_state {
        UpdateState::Idle => None,
        UpdateState::Checking => Some(tr.t("update-status-checking")),
        UpdateState::UpToDate => Some(tr.t("update-status-up-to-date-settings")),
        UpdateState::Unavailable(err) => Some(tr.t_args(
            "update-status-failed",
            &[("error", FluentValue::from(err.as_str()))],
        )),
        UpdateState::Available(info) => Some(tr.t_args(
            "update-available",
            &[("version", FluentValue::from(info.version.as_str()))],
        )),
        UpdateState::Downloading(progress) => Some(tr.t_args(
            "update-downloading-progress",
            &[
                ("version", FluentValue::from(progress.version.as_str())),
                (
                    "percent",
                    FluentValue::from(download_percent(
                        progress.downloaded_bytes,
                        progress.total_bytes,
                    )),
                ),
            ],
        )),
        UpdateState::ReadyToInstall(info) => Some(tr.t_args(
            "update-ready-to-install",
            &[("version", FluentValue::from(info.version.as_str()))],
        )),
        UpdateState::Failed(err) => Some(tr.t_args(
            "update-install-failed",
            &[("error", FluentValue::from(err.as_str()))],
        )),
    }
}

fn download_percent(downloaded: u64, total: u64) -> String {
    if total == 0 {
        return "0%".to_owned();
    }
    let pct = downloaded.min(total).saturating_mul(100) / total;
    format!("{pct}%")
}

fn render_updates_section(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let channel_buttons = vec![
        option_button(
            "rv-settings-channel-stable",
            tr.t("settings-update-channel-stable"),
            snap.update_channel == UpdateChannel::Stable,
            palette,
            UiAction::Dispatch(Command::SetUpdateChannel(UpdateChannel::Stable)),
            cx,
        ),
        option_button(
            "rv-settings-channel-preview",
            tr.t("settings-update-channel-preview"),
            snap.update_channel == UpdateChannel::Preview,
            palette,
            UiAction::Dispatch(Command::SetUpdateChannel(UpdateChannel::Preview)),
            cx,
        ),
    ];
    let mode = snap.update_mode;
    let check_rows = vec![
        checkbox_row(
            "rv-settings-mode-check",
            tr.t("settings-update-mode-check"),
            mode.auto_check(),
            palette,
            UiAction::Dispatch(Command::SetUpdateMode(mode_after_toggle(
                mode,
                1,
                !mode.auto_check(),
            ))),
            cx,
        ),
        checkbox_row(
            "rv-settings-mode-download",
            tr.t("settings-update-mode-download"),
            mode.auto_download(),
            palette,
            UiAction::Dispatch(Command::SetUpdateMode(mode_after_toggle(
                mode,
                2,
                !mode.auto_download(),
            ))),
            cx,
        ),
        checkbox_row(
            "rv-settings-mode-apply",
            tr.t("settings-update-mode-apply"),
            mode.auto_apply_on_exit(),
            palette,
            UiAction::Dispatch(Command::SetUpdateMode(mode_after_toggle(
                mode,
                3,
                !mode.auto_apply_on_exit(),
            ))),
            cx,
        ),
    ];
    let mut check_col = div().flex().flex_col().gap_1();
    for row in check_rows {
        check_col = check_col.child(row);
    }

    let mut section = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(heading(tr.t("settings-update-channel-label"), palette))
        .child(button_row(channel_buttons))
        .child(heading(tr.t("settings-update-mode-label"), palette))
        .child(check_col)
        .child(
            div()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t("settings-update-mode-note")),
        );
    if let Some(status) = update_status_text(snap, tr) {
        section = section.child(
            div()
                .text_xs()
                .text_color(rgb(palette.accent_text))
                .child(status),
        );
    }
    let mut action_buttons = Vec::new();
    if !matches!(
        snap.update_state,
        UpdateState::Downloading(_) | UpdateState::ReadyToInstall(_)
    ) {
        action_buttons.push(option_button(
            "rv-settings-check-now",
            tr.t("update-check-now"),
            matches!(snap.update_state, UpdateState::Checking),
            palette,
            UiAction::Dispatch(Command::CheckForUpdates { manual: true }),
            cx,
        ));
    }
    action_buttons.push(option_button(
        "rv-settings-open-update",
        tr.t("settings-open-update-dialog"),
        true,
        palette,
        UiAction::OpenModal(UiModalKind::Update),
        cx,
    ));
    action_buttons.push(option_button(
        "rv-settings-update-advanced",
        if ui.show_update_advanced {
            tr.t("settings-update-advanced-hide")
        } else {
            tr.t("settings-update-advanced-show")
        },
        ui.show_update_advanced,
        palette,
        UiAction::ToggleUpdateAdvanced,
        cx,
    ));
    section = section.child(button_row(action_buttons));
    if ui.show_update_advanced {
        section = section
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(tr.t("settings-update-manifest-url")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_secondary))
                    .child(SharedString::from(snap.update_manifest_url.to_owned())),
            )
            .child(button_row(vec![option_button(
                "rv-settings-update-url-reset",
                tr.t("settings-update-manifest-reset"),
                false,
                palette,
                UiAction::Dispatch(Command::SetUpdateManifestUrl(
                    DEFAULT_UPDATE_MANIFEST_URL.to_owned(),
                )),
                cx,
            )]));
    }
    section.into_any_element()
}

fn render_diagnostics_section(
    snap: &ViewSnapshot<'_>,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let gpu_presets = [128u32, 256, 512];
    let mut gpu_buttons = Vec::new();
    for preset in gpu_presets {
        gpu_buttons.push(option_button(
            SharedString::from(format!("rv-settings-gpu-{preset}")),
            format!("{preset} MiB"),
            snap.gpu_tile_budget_mib == preset,
            palette,
            UiAction::Dispatch(Command::SetCacheBudgets {
                gpu_tile_budget_mib: preset,
                prefetch_budget_mib: snap.prefetch_budget_mib,
            }),
            cx,
        ));
    }
    let prefetch_presets = [64u32, 128, 192, 256];
    let mut prefetch_buttons = Vec::new();
    for preset in prefetch_presets {
        prefetch_buttons.push(option_button(
            SharedString::from(format!("rv-settings-prefetch-{preset}")),
            format!("{preset} MiB"),
            snap.prefetch_budget_mib == preset,
            palette,
            UiAction::Dispatch(Command::SetCacheBudgets {
                gpu_tile_budget_mib: snap.gpu_tile_budget_mib,
                prefetch_budget_mib: preset,
            }),
            cx,
        ));
    }
    let debug_checked = snap.debug_log;
    let debug_row = checkbox_row(
        "rv-settings-debug-log",
        tr.t("settings-debug-log-label"),
        debug_checked,
        palette,
        UiAction::Dispatch(Command::SetDebugLog(!debug_checked)),
        cx,
    );
    let restart_button = option_button(
        "rv-settings-restart-now",
        tr.t("settings-restart-now"),
        true,
        palette,
        UiAction::Dispatch(Command::RestartApp),
        cx,
    );
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(heading(tr.t("settings-restart-section"), palette))
                .child(button_row(vec![restart_badge(tr, palette), restart_button])),
        )
        .child(debug_row)
        .child(heading(
            format!(
                "{} ({} MiB)",
                tr.t("settings-gpu-budget-label"),
                snap.gpu_tile_budget_mib
            ),
            palette,
        ))
        .child(button_row(gpu_buttons))
        .child(heading(
            format!(
                "{} ({} MiB)",
                tr.t("settings-prefetch-budget-label"),
                snap.prefetch_budget_mib
            ),
            palette,
        ))
        .child(button_row(prefetch_buttons))
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(rgb(palette.surface_divider))
                .child(button_row(vec![option_button(
                    "rv-settings-open-logs",
                    tr.t("settings-open-logs"),
                    false,
                    palette,
                    UiAction::Dispatch(Command::OpenLogsDir),
                    cx,
                )])),
        )
        .into_any_element()
}

/// Render the full Settings modal dialog.
pub fn render_settings_modal(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let modal_w = (view_w - 32.0).clamp(500.0, 760.0);
    let modal_h = (view_h - 48.0).clamp(360.0, 560.0);
    let mut sidebar = div()
        .w(px(168.0))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_1()
        .pr_2()
        .border_r_1()
        .border_color(rgb(palette.surface_divider));
    for spec in SETTINGS_SECTIONS {
        sidebar = sidebar.child(section_tab(
            spec,
            ui.settings_section == spec.section,
            tr,
            palette,
            cx,
        ));
    }
    sidebar = sidebar.child(
        div()
            .pt_2()
            .mt_2()
            .border_t_1()
            .border_color(rgb(palette.surface_divider))
            .text_xs()
            .text_color(rgb(palette.text_muted))
            .child(tr.t("settings-more-categories")),
    );
    for slot_key in RESERVED_SETTINGS_SLOTS {
        sidebar = sidebar.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(rgb(palette.text_muted))
                .child(tr.t(slot_key)),
        );
    }

    let content = match ui.settings_section {
        SettingsSection::General => render_general_section(snap, tr, palette, cx),
        SettingsSection::ViewInput => render_view_input_section(snap, tr, palette, cx),
        SettingsSection::PhotoFolders => render_photo_folders_section(snap, tr, palette, cx),
        SettingsSection::Updates => render_updates_section(snap, ui, tr, palette, cx),
        SettingsSection::Diagnostics => render_diagnostics_section(snap, tr, palette, cx),
    };

    div()
        .id("rv-settings-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(rgba(palette.modal_backdrop_rgba))
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, window, cx| {
            this.handle_ui_action(UiAction::CloseModal, window, cx);
        }))
        .child(
            div()
                .id("rv-settings-modal")
                .occlude()
                .w(px(modal_w))
                .h(px(modal_h))
                .bg(rgb(palette.surface_elevated_bg))
                .border_1()
                .border_color(rgb(palette.surface_border))
                .rounded_lg()
                .p_4()
                .flex()
                .flex_col()
                .gap_3()
                .overflow_hidden()
                .text_color(rgb(palette.text_primary))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr.t("dialog-settings-title")),
                        )
                        .child(icon_button(
                            "rv-settings-close-x",
                            UiIcon::X,
                            palette,
                            UiAction::CloseModal,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_h_0()
                        .gap_3()
                        .child(sidebar)
                        .child(
                            div()
                                .id("rv-settings-content")
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .overflow_hidden()
                                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(
                                    tr.t(match ui.settings_section {
                                        SettingsSection::General => "settings-section-general",
                                        SettingsSection::ViewInput => "settings-section-view-input",
                                        SettingsSection::PhotoFolders => {
                                            "settings-section-photo-folders"
                                        }
                                        SettingsSection::Updates => "settings-section-updates",
                                        SettingsSection::Diagnostics => {
                                            "settings-section-diagnostics"
                                        }
                                    }),
                                ))
                                .child(content),
                        ),
                ),
        )
        .into_any_element()
}
