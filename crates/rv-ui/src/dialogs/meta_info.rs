// SPDX-License-Identifier: GPL-3.0-only
//! Full read-only `MetaInformation` modal: file, image, capture/EXIF, and copyright/GPS groups.

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px, rgb, rgba,
};
use rv_core::{ImageMetadata, ViewSnapshot};

use crate::i18n::Translator;
use crate::shell::ViewerShell;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

/// Stable section key for the file group.
pub const META_SECTION_FILE: &str = "file";
/// Stable section key for the image properties group.
pub const META_SECTION_IMAGE: &str = "image";
/// Stable section key for the capture / EXIF group.
pub const META_SECTION_EXIF: &str = "exif";
/// Stable section key for the copyright / notes / GPS group.
pub const META_SECTION_NOTES: &str = "notes";

/// One localized key-value row in the metadata modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaRow {
    pub label: String,
    pub value: String,
}

/// One grouped block of metadata rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaSection {
    pub key: &'static str,
    pub title: String,
    pub rows: Vec<MetaRow>,
}

/// Format a byte count into a readable binary-unit size string.
pub fn format_file_size_human(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Format Unix seconds as `YYYY-MM-DD HH:MM:SS UTC` without external date dependencies.
pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    (year, month as u32, day as u32)
}

/// Valid WGS84 coordinates from `meta` that can be opened in the external map action.
pub fn map_coordinates(meta: &ImageMetadata) -> Option<(f64, f64)> {
    let (lat, lon) = meta.gps_lat_lon?;
    crate::shell::open_map_url(lat, lon).map(|_| (lat, lon))
}

/// Redact a path for logging, preserving only the extension unless debug logging is enabled.
pub fn meta_path_for_log(path: &std::path::Path, debug_log: bool) -> String {
    crate::shell::redact_path_for_log(path, debug_log)
}

fn missing(tr: &Translator) -> String {
    tr.t("meta-value-missing")
}

fn or_missing(value: Option<String>, fallback: &str) -> String {
    value.unwrap_or_else(|| fallback.to_owned())
}

/// Build the four grouped read-only sections for the current snapshot.
pub fn build_meta_information(snap: &ViewSnapshot<'_>, tr: &Translator) -> Vec<MetaSection> {
    let fallback = missing(tr);
    let meta = snap.metadata;
    let row = |label_key: &str, value: String| MetaRow {
        label: tr.t(label_key),
        value,
    };

    let file_name = meta
        .map(|m| m.file_name.trim())
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            snap.file_name
                .as_deref()
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| tr.t("exif-unknown-name"));
    let path_value = snap
        .current_path
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| fallback.clone());
    let size_value = meta
        .map(|m| format_file_size_human(m.file_size_bytes))
        .unwrap_or_else(|| fallback.clone());
    let modified_value = meta
        .and_then(|m| m.modified_unix_secs)
        .map(format_unix_utc)
        .unwrap_or_else(|| fallback.clone());
    let file_rows = vec![
        row("meta-label-file-name", file_name),
        row("meta-label-file-path", path_value),
        row("meta-label-file-size", size_value),
        row("meta-label-file-modified", modified_value),
    ];

    let dimensions = meta
        .and_then(|m| match (m.width, m.height) {
            (Some(width), Some(height)) => Some(tr.t_args(
                "meta-value-dimensions",
                &[
                    ("width", FluentValue::from(width.to_string())),
                    ("height", FluentValue::from(height.to_string())),
                ],
            )),
            _ => None,
        })
        .unwrap_or_else(|| fallback.clone());
    let format_value = meta
        .and_then(|m| m.format)
        .map(|format| format.display_name().to_owned())
        .unwrap_or_else(|| fallback.clone());
    let bit_depth = meta
        .and_then(|m| m.bit_depth)
        .map(|bits| {
            tr.t_args(
                "meta-value-bit-depth",
                &[("bits", FluentValue::from(bits.to_string()))],
            )
        })
        .unwrap_or_else(|| fallback.clone());
    let image_rows = vec![
        row("meta-label-dimensions", dimensions),
        row("meta-label-format", format_value),
        row("meta-label-bit-depth", bit_depth),
        row(
            "meta-label-pixel-format",
            or_missing(meta.and_then(|m| m.pixel_format.clone()), &fallback),
        ),
        row(
            "meta-label-color-space",
            or_missing(meta.and_then(|m| m.color_space.clone()), &fallback),
        ),
        row(
            "meta-label-orientation",
            meta.and_then(|m| m.orientation)
                .map(|value| value.to_string())
                .unwrap_or_else(|| fallback.clone()),
        ),
    ];

    let exif_rows = vec![
        row(
            "meta-label-camera-make",
            or_missing(meta.and_then(|m| m.camera_make.clone()), &fallback),
        ),
        row(
            "meta-label-camera-model",
            or_missing(meta.and_then(|m| m.camera_model.clone()), &fallback),
        ),
        row(
            "meta-label-lens-model",
            or_missing(meta.and_then(|m| m.lens_model.clone()), &fallback),
        ),
        row(
            "meta-label-software",
            or_missing(meta.and_then(|m| m.software.clone()), &fallback),
        ),
        row(
            "meta-label-taken",
            or_missing(meta.and_then(|m| m.taken_at.clone()), &fallback),
        ),
        row(
            "meta-label-exposure",
            or_missing(meta.and_then(|m| m.exposure_time.clone()), &fallback),
        ),
        row(
            "meta-label-aperture",
            or_missing(meta.and_then(|m| m.f_number.clone()), &fallback),
        ),
        row(
            "meta-label-iso",
            meta.and_then(|m| m.iso)
                .map(|iso| iso.to_string())
                .unwrap_or_else(|| fallback.clone()),
        ),
        row(
            "meta-label-focal",
            or_missing(meta.and_then(|m| m.focal_length.clone()), &fallback),
        ),
        row(
            "meta-label-exposure-program",
            or_missing(meta.and_then(|m| m.exposure_program.clone()), &fallback),
        ),
        row(
            "meta-label-metering-mode",
            or_missing(meta.and_then(|m| m.metering_mode.clone()), &fallback),
        ),
        row(
            "meta-label-flash",
            or_missing(meta.and_then(|m| m.flash.clone()), &fallback),
        ),
        row(
            "meta-label-white-balance",
            or_missing(meta.and_then(|m| m.white_balance.clone()), &fallback),
        ),
    ];

    let gps_value = meta
        .and_then(map_coordinates)
        .map(|(lat, lon)| format!("{lat:.6}, {lon:.6}"))
        .unwrap_or_else(|| fallback.clone());
    let notes_rows = vec![
        row(
            "meta-label-artist",
            or_missing(meta.and_then(|m| m.artist.clone()), &fallback),
        ),
        row(
            "meta-label-copyright",
            or_missing(meta.and_then(|m| m.copyright.clone()), &fallback),
        ),
        row("meta-label-gps", gps_value),
    ];

    vec![
        MetaSection {
            key: META_SECTION_FILE,
            title: tr.t("meta-section-file"),
            rows: file_rows,
        },
        MetaSection {
            key: META_SECTION_IMAGE,
            title: tr.t("meta-section-image"),
            rows: image_rows,
        },
        MetaSection {
            key: META_SECTION_EXIF,
            title: tr.t("meta-section-exif"),
            rows: exif_rows,
        },
        MetaSection {
            key: META_SECTION_NOTES,
            title: tr.t("meta-section-notes"),
            rows: notes_rows,
        },
    ]
}

/// Format every displayed row into localized clipboard text suitable for "Copy All".
pub fn format_meta_information_clipboard_text(snap: &ViewSnapshot<'_>, tr: &Translator) -> String {
    let mut lines = vec![tr.t("meta-dialog-title")];
    for section in build_meta_information(snap, tr) {
        lines.push(String::new());
        lines.push(tr.t_args(
            "meta-copy-section",
            &[("title", FluentValue::from(section.title))],
        ));
        for row in section.rows {
            lines.push(tr.t_args(
                "meta-copy-row",
                &[
                    ("label", FluentValue::from(row.label)),
                    ("value", FluentValue::from(row.value)),
                ],
            ));
        }
    }
    lines.join("\n")
}

fn dialog_button(
    id: &'static str,
    label: impl Into<SharedString>,
    primary: bool,
    palette: &ThemePalette,
    action: UiAction,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let (bg, border, text_color, hover_bg) = if primary {
        (
            palette.btn_active_bg,
            palette.btn_active_border,
            palette.btn_active_text,
            palette.btn_active_hover,
        )
    } else {
        (
            palette.btn_bg,
            palette.btn_border,
            palette.btn_text,
            palette.btn_hover,
        )
    };
    div()
        .id(id)
        .px_3()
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

/// Compute the metadata modal size while keeping tiny viewports inside the window.
pub fn meta_modal_size(view_w: f32, view_h: f32) -> (f32, f32) {
    let width = if view_w.is_finite() {
        (view_w - 24.0).clamp(1.0, 620.0)
    } else {
        620.0
    };
    let height = if view_h.is_finite() {
        (view_h - 24.0).clamp(1.0, 640.0)
    } else {
        640.0
    };
    (width, height)
}

/// Render the read-only `MetaInformation` modal dialog.
pub fn render_meta_info_modal(
    snap: &ViewSnapshot<'_>,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<ViewerShell>,
) -> AnyElement {
    let (modal_w, modal_h) = meta_modal_size(view_w, view_h);
    let sections = build_meta_information(snap, tr);
    let map_coords = snap.metadata.and_then(map_coordinates);

    let mut body = div()
        .id("rv-meta-scroll")
        .flex()
        .flex_col()
        .gap_3()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pr_1();
    for section in sections {
        let is_notes = section.key == META_SECTION_NOTES;
        let mut rows_col = div().flex().flex_col().gap_1();
        for row in section.rows {
            rows_col = rows_col.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(rgb(palette.text_muted))
                            .child(row.label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_right()
                            .whitespace_normal()
                            .text_color(rgb(palette.text_primary))
                            .child(row.value),
                    ),
            );
        }
        let mut section_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.accent_text))
                    .child(section.title),
            )
            .child(rows_col);
        if is_notes && let Some((lat, lon)) = map_coords {
            section_col = section_col.child(div().pt_1().child(dialog_button(
                "rv-meta-open-map",
                tr.t("meta-open-in-map"),
                false,
                palette,
                UiAction::OpenMap { lat, lon },
                cx,
            )));
        }
        body = body.child(section_col);
    }

    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_2()
        .child(dialog_button(
            "rv-meta-copy-all",
            tr.t("meta-copy-all"),
            true,
            palette,
            UiAction::CopyMetaInfoToClipboard,
            cx,
        ))
        .child(dialog_button(
            "rv-meta-close",
            tr.t("dialog-close"),
            false,
            palette,
            UiAction::CloseModal,
            cx,
        ));

    div()
        .id("rv-meta-backdrop")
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
                .id("rv-meta-info-modal")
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
                        .flex_shrink_0()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr.t("meta-dialog-title")),
                )
                .child(body)
                .child(footer),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_unix_utc_handles_epoch_leap_day_and_sample_timestamp() {
        assert_eq!(format_unix_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_unix_utc(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(format_unix_utc(1_700_000_000), "2023-11-14 22:13:20 UTC");
    }

    #[test]
    fn format_file_size_human_matches_overlay_units() {
        assert_eq!(format_file_size_human(0), "0 B");
        assert_eq!(format_file_size_human(1023), "1023 B");
        assert_eq!(format_file_size_human(1024), "1.0 KB");
        assert_eq!(format_file_size_human(1536), "1.5 KB");
        assert_eq!(format_file_size_human(1_048_576), "1.00 MB");
        assert_eq!(format_file_size_human(1_572_864), "1.50 MB");
    }

    #[test]
    fn meta_path_for_log_redacts_paths_unless_debug_logging_is_enabled() {
        let path = std::path::Path::new("C:/private/album/cover.jpg");
        assert_eq!(meta_path_for_log(path, false), "<redacted>.jpg");
        assert_eq!(meta_path_for_log(path, true), "C:/private/album/cover.jpg");
        assert_eq!(
            meta_path_for_log(std::path::Path::new("C:/private/noext"), false),
            "<redacted>"
        );
    }
}
