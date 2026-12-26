// SPDX-License-Identifier: GPL-3.0-only
//! Top-left non-blocking EXIF / file metadata overlay (persists in fullscreen).

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, MouseButton, div, prelude::*, px, rgb, rgba};
use rv_core::{Command, FitPolicy, ImageMetadata, LoadState, ReadingMode, ViewSnapshot};

use super::osd_and_status::{
    top_banner_exif_clearance, update_notice_visible, whats_new_banner_visible,
};
use super::{ChromeFrameParams, top_chrome_height};
use crate::dialogs::meta_info::format_unix_utc;
use crate::i18n::Translator;
use crate::icons::{UiIcon, icon};
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::{ShellUiState, UiAction, UiModalKind};

/// Whether the top-left EXIF overlay should be rendered for `snap`.
fn exif_overlay_visible(snap: &ViewSnapshot<'_>) -> bool {
    snap.chrome.exif_visible && snap.document.has_list && snap.document.current_path.is_some()
}

pub(super) fn render_exif_overlay(
    snap: &ViewSnapshot<'_>,
    ui: &ShellUiState,
    params: ChromeFrameParams<'_>,
    cx: &mut Context<ViewerShell>,
) -> Option<AnyElement> {
    if !exif_overlay_visible(snap) {
        return None;
    }

    let tr = params.translator;
    let palette = params.palette;
    let top_visible = ui.is_top_bar_visible(snap, params.is_fullscreen);
    let notice_visible = update_notice_visible(snap);
    let whats_new_visible = whats_new_banner_visible(ui);
    let top_offset = top_chrome_height(snap, top_visible)
        + 12.0
        + top_banner_exif_clearance(params.view_w, notice_visible, whats_new_visible);
    let is_failed = matches!(snap.state, LoadState::Failed { .. });

    let pos = match snap.document.reading_mode {
        ReadingMode::Single => snap.position,
        ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. } => {
            snap.document.spread_position.or(snap.position)
        }
    };
    let name_line = match (snap.document.file_name.as_deref(), pos) {
        (Some(name), Some((i, n))) => format!("{name} [{i}/{n}]"),
        (Some(name), None) => name.to_owned(),
        _ => tr.t("exif-unknown-name"),
    };

    let mut card = div()
        .id("rv-exif-overlay")
        .occlude()
        .absolute()
        .top(px(top_offset))
        .left(px(12.0))
        .w(px(270.0))
        .p_3()
        .rounded_lg()
        .bg(rgba(palette.overlay_rgba))
        .border_1()
        .border_color(rgb(palette.surface_border))
        .flex()
        .flex_col()
        .gap_1()
        .text_xs()
        .text_color(rgb(palette.text_secondary))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .pb_1()
                .child(circle_btn(
                    "rv-exif-close",
                    UiIcon::X,
                    palette,
                    UiAction::Dispatch(Command::ToggleExifOverlay),
                    cx,
                ))
                .child(circle_btn(
                    "rv-exif-copy",
                    UiIcon::Copy,
                    palette,
                    UiAction::CopyExifToClipboard,
                    cx,
                ))
                .child(circle_btn(
                    "rv-exif-meta",
                    UiIcon::Info,
                    palette,
                    UiAction::OpenModal(UiModalKind::MetaInformation),
                    cx,
                )),
        )
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(palette.text_primary))
                .child(name_line),
        );

    card = append_primary_details(card, snap, is_failed, tr, palette);

    if snap.config.group_paired_files
        && let Some(path) = snap.document.current_path
        && let Some(badge) = ui.paired_index.badge_for_path(path, tr)
    {
        card = card.child(
            div()
                .text_xs()
                .text_color(rgb(palette.accent_text))
                .child(badge.label),
        );
        if let Some(note) = badge.sidecar_note {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(palette.text_muted))
                    .child(note),
            );
        }
    }

    if snap.document.reading_mode != ReadingMode::Single
        && let Some(sec_name) = snap.document.secondary_file_name.as_deref()
    {
        card = card
            .child(
                div()
                    .my_1()
                    .border_t_1()
                    .border_dashed()
                    .border_color(rgb(palette.surface_border)),
            )
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text_secondary))
                    .child(tr.t_args(
                        "exif-secondary-header",
                        &[("name", FluentValue::from(sec_name))],
                    )),
            );
        if let Some(sec_meta) = snap.document.secondary_metadata {
            card = append_metadata_lines(card, sec_meta, true, tr, palette);
        }
    }

    Some(card.into_any_element())
}

fn append_primary_details(
    mut card: gpui::Stateful<gpui::Div>,
    snap: &ViewSnapshot<'_>,
    is_failed: bool,
    tr: &Translator,
    palette: &ThemePalette,
) -> gpui::Stateful<gpui::Div> {
    if is_failed {
        if let Some(meta) = snap.document.metadata
            && let Some(ts) = meta.modified_unix_secs
        {
            card = card.child(meta_line(
                &tr.t("exif-modified"),
                &format_unix_utc(ts),
                palette,
            ));
        }
        return card;
    }

    if let Some(meta) = snap.document.metadata {
        card = card.child(meta_line(
            &tr.t("exif-size"),
            &format_file_size(meta.file_size_bytes),
            palette,
        ));
        if let (Some(w), Some(h)) = (meta.width, meta.height) {
            let fmt = meta.format.map_or_else(
                || tr.t("exif-image-fallback"),
                |f| f.display_name().to_owned(),
            );
            card = card.child(meta_line(
                &tr.t("exif-info"),
                &format!("{w}x{h} ({fmt})"),
                palette,
            ));
        } else if let Some((w, h)) = snap.display_dimensions {
            card = card.child(meta_line(&tr.t("exif-info"), &format!("{w}x{h}"), palette));
        }
    } else if let Some((w, h)) = snap.display_dimensions {
        card = card.child(meta_line(&tr.t("exif-info"), &format!("{w}x{h}"), palette));
    }

    if snap.fit_policy != FitPolicy::FitWindow {
        let pct = (snap.viewport.zoom() * 100.0).round() as u32;
        card = card.child(meta_line(&tr.t("exif-zoom"), &format!("{pct}%"), palette));
    }

    if let Some(meta) = snap.document.metadata {
        card = append_metadata_lines(card, meta, false, tr, palette);
    }

    card
}

fn append_metadata_lines(
    mut card: gpui::Stateful<gpui::Div>,
    meta: &ImageMetadata,
    include_basic: bool,
    tr: &Translator,
    palette: &ThemePalette,
) -> gpui::Stateful<gpui::Div> {
    if include_basic {
        card = card.child(meta_line(
            &tr.t("exif-size"),
            &format_file_size(meta.file_size_bytes),
            palette,
        ));
        if let (Some(w), Some(h)) = (meta.width, meta.height) {
            let fmt = meta.format.map_or_else(
                || tr.t("exif-image-fallback"),
                |f| f.display_name().to_owned(),
            );
            card = card.child(meta_line(
                &tr.t("exif-info"),
                &format!("{w}x{h} ({fmt})"),
                palette,
            ));
        }
    }

    let has_exif = meta.camera_make.is_some()
        || meta.camera_model.is_some()
        || meta.software.is_some()
        || meta.taken_at.is_some()
        || meta.exposure_time.is_some()
        || meta.f_number.is_some()
        || meta.iso.is_some()
        || meta.focal_length.is_some();

    if has_exif {
        card = card.child(div().h(px(4.0)));
    }
    if let Some(make) = &meta.camera_make {
        card = card.child(meta_line(&tr.t("exif-make"), make, palette));
    }
    if let Some(model) = &meta.camera_model {
        card = card.child(meta_line(&tr.t("exif-model"), model, palette));
    }
    if let Some(sw) = &meta.software {
        card = card.child(meta_line(&tr.t("exif-software"), sw, palette));
    }
    if let Some(taken) = &meta.taken_at {
        card = card.child(meta_line(&tr.t("exif-taken"), taken, palette));
    }
    if let Some(exp) = &meta.exposure_time {
        card = card.child(meta_line(&tr.t("exif-exposure"), exp, palette));
    }
    if let Some(f) = &meta.f_number {
        card = card.child(meta_line(&tr.t("exif-aperture"), f, palette));
    }
    if let Some(iso) = meta.iso {
        card = card.child(meta_line(&tr.t("exif-iso"), &iso.to_string(), palette));
    }
    if let Some(fl) = &meta.focal_length {
        card = card.child(meta_line(&tr.t("exif-focal"), fl, palette));
    }
    card
}

fn meta_line(label: &str, value: &str, palette: &ThemePalette) -> gpui::Div {
    div()
        .flex()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(label.to_owned()),
        )
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(rgb(palette.text_secondary))
                .child(value.to_owned()),
        )
}

fn circle_btn(
    id: &'static str,
    glyph: UiIcon,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> impl IntoElement {
    let hover_bg = palette.btn_hover;
    div()
        .id(id)
        .w(px(22.0))
        .h(px(22.0))
        .rounded_full()
        .bg(rgb(palette.btn_bg))
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(palette.btn_text))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover_bg)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            this.handle_ui_action(action.clone(), window, cx);
        }))
        .child(icon(glyph, 13.0, palette.btn_text))
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rv_core::{AppConfig, DocumentList, ViewerSession};

    use super::exif_overlay_visible;

    #[test]
    fn exif_overlay_hides_for_empty_list_and_shows_for_current_image() {
        let mut empty_list = ViewerSession::with_config(AppConfig::default());
        empty_list.with_open_list(DocumentList::from_paths(Vec::new(), None));
        let had_exif_visible_default = empty_list.snapshot().chrome.exif_visible;
        let empty_snap = empty_list.snapshot();
        assert!(had_exif_visible_default);
        assert!(
            empty_snap.document.has_list,
            "empty folder still has a document list"
        );
        assert!(empty_snap.document.current_path.is_none());
        assert!(
            !exif_overlay_visible(&empty_snap),
            "empty-screen EXIF card must not render without a current image"
        );

        let mut with_image = ViewerSession::with_config(AppConfig::default());
        with_image.with_open_list(DocumentList::from_paths(
            vec![PathBuf::from("photo.png")],
            Some(0),
        ));
        let mut image_snap = with_image.snapshot();
        assert!(exif_overlay_visible(&image_snap));
        image_snap.chrome.exif_visible = false;
        assert!(!exif_overlay_visible(&image_snap));
    }
}
