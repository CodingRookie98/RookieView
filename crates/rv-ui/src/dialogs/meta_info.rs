// SPDX-License-Identifier: GPL-3.0-only
//! Full read-only `MetaInformation` modal: file, image, capture/EXIF, and copyright/GPS groups.

use fluent_bundle::FluentValue;
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb};
use rv_core::{
    ColorInfo, ColorManagementMode, ColorPrimaries, GainMapInfo, GainMapStandard, ImageMetadata,
    LoadState, PixelBuffer, TransferFunction, ViewSnapshot,
};

use super::modal_controls::{
    ButtonLayout, ButtonVariant, DialogActionHost, DialogActions, backdrop, card, text_button,
};
use crate::i18n::Translator;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;
use crate::widgets::modal_frame;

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

/// Localized display name for the actual decoded pixel buffer format.
pub fn format_meta_pixel_format(buffer: &PixelBuffer, tr: &Translator) -> String {
    match buffer {
        PixelBuffer::Rgba8(_) => tr.t("meta-value-pixel-format-rgba8"),
        PixelBuffer::Rgba16F(_) => tr.t("meta-value-pixel-format-rgba16f"),
    }
}

fn format_meta_primaries(primaries: ColorPrimaries, tr: &Translator) -> String {
    tr.t(match primaries {
        ColorPrimaries::Bt709 => "meta-color-primaries-bt709",
        ColorPrimaries::DisplayP3 => "meta-color-primaries-display-p3",
        ColorPrimaries::AdobeRgb => "meta-color-primaries-adobe-rgb",
        ColorPrimaries::DciP3 => "meta-color-primaries-dci-p3",
        ColorPrimaries::Bt2020 => "meta-color-primaries-bt2020",
        ColorPrimaries::Unknown => "meta-color-primaries-unknown",
    })
}

fn format_meta_transfer(transfer: TransferFunction, tr: &Translator) -> String {
    tr.t(match transfer {
        TransferFunction::Pq => "meta-color-transfer-pq",
        TransferFunction::Hlg => "meta-color-transfer-hlg",
        TransferFunction::Srgb | TransferFunction::Linear | TransferFunction::Unknown => {
            "meta-value-color-srgb"
        }
    })
}

/// Localized color-space/ICC summary for an actual decoded image's [`ColorInfo`].
pub fn format_meta_color_summary(color: &ColorInfo, tr: &Translator) -> String {
    if color.has_icc_profile() {
        if let Some(name) = color
            .icc_description
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            return tr.t_args("meta-value-color-icc", &[("name", FluentValue::from(name))]);
        }
        return tr.t("meta-value-color-embedded-icc");
    }
    let primaries = format_meta_primaries(color.primaries, tr);
    if color.primaries == ColorPrimaries::Bt709 && color.transfer == TransferFunction::Srgb {
        return tr.t("meta-value-color-srgb");
    }
    if color.transfer == TransferFunction::Linear {
        let key = if color.is_hdr {
            "meta-value-color-linear-hdr"
        } else {
            "meta-value-color-linear-sdr"
        };
        return tr.t_args(key, &[("primaries", FluentValue::from(primaries))]);
    }
    if matches!(color.transfer, TransferFunction::Pq | TransferFunction::Hlg) {
        let transfer = format_meta_transfer(color.transfer, tr);
        return tr.t_args(
            "meta-value-color-hdr-cicp",
            &[
                ("primaries", FluentValue::from(primaries)),
                ("transfer", FluentValue::from(transfer)),
            ],
        );
    }
    if color.is_hdr {
        return tr.t_args(
            "meta-value-color-hdr",
            &[("primaries", FluentValue::from(primaries))],
        );
    }
    primaries
}

/// Localized name of the currently active ICC color-management mode.
pub fn format_meta_icc_mode(mode: ColorManagementMode, tr: &Translator) -> String {
    tr.t(match mode {
        ColorManagementMode::Off => "meta-value-icc-mode-off",
        ColorManagementMode::Srgb => "meta-value-icc-mode-srgb",
        ColorManagementMode::Monitor => "meta-value-icc-mode-monitor",
    })
}

/// Localized luminance value (cd/m²) for HDR MaxCLL/MaxFALL rows.
pub fn format_meta_nits(value: u32, tr: &Translator) -> String {
    tr.t_args(
        "meta-value-nits",
        &[("value", FluentValue::from(value.to_string()))],
    )
}

/// Localized read-only summary for a probed Ultra HDR / ISO 21496-1 Gain Map payload.
pub fn format_meta_gain_map(info: &GainMapInfo, tr: &Translator) -> String {
    let standard = tr.t(match info.standard {
        GainMapStandard::Iso21496_1 => "meta-gain-map-std-iso",
        GainMapStandard::UltraHdrXmp => "meta-gain-map-std-xmp",
        GainMapStandard::Both => "meta-gain-map-std-both",
    });
    let channels = tr.t(if info.is_multichannel {
        "meta-gain-map-ch-rgb"
    } else {
        "meta-gain-map-ch-mono"
    });
    let mut parts = vec![standard, channels];
    if let Some(max_stops) = info.gain_map_max_stops
        && max_stops.is_finite()
    {
        parts.push(tr.t_args(
            "meta-gain-map-max-stops",
            &[("stops", FluentValue::from(format!("{max_stops:.2}")))],
        ));
    }
    if let (Some(cmin), Some(cmax)) = (info.hdr_capacity_min, info.hdr_capacity_max)
        && cmin.is_finite()
        && cmax.is_finite()
    {
        parts.push(tr.t_args(
            "meta-gain-map-capacity",
            &[
                ("min", FluentValue::from(format!("{cmin:.2}"))),
                ("max", FluentValue::from(format!("{cmax:.2}"))),
            ],
        ));
    }
    parts.push(tr.t("meta-gain-map-probe-only"));
    parts.join(" · ")
}

/// Build the four grouped read-only sections for the current snapshot.
pub fn build_meta_information(snap: &ViewSnapshot<'_>, tr: &Translator) -> Vec<MetaSection> {
    let fallback = missing(tr);
    let meta = snap.document.metadata;
    let row = |label_key: &str, value: String| MetaRow {
        label: tr.t(label_key),
        value,
    };

    let file_name = meta
        .map(|m| m.file_name.trim())
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            snap.document
                .file_name
                .as_deref()
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| tr.t("exif-unknown-name"));
    let path_value = snap
        .document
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
    let ready_image = match snap.state {
        LoadState::Ready { image, .. } => Some(image.as_ref()),
        _ => None,
    };
    let pixel_format_value = ready_image
        .map(|image| format_meta_pixel_format(&image.pixels, tr))
        .unwrap_or_else(|| or_missing(meta.and_then(|m| m.pixel_format.clone()), &fallback));
    let color_space_value = ready_image
        .map(|image| format_meta_color_summary(&image.color, tr))
        .unwrap_or_else(|| or_missing(meta.and_then(|m| m.color_space.clone()), &fallback));
    let mut image_rows = vec![
        row("meta-label-dimensions", dimensions),
        row("meta-label-format", format_value),
        row("meta-label-bit-depth", bit_depth),
        row("meta-label-pixel-format", pixel_format_value),
        row("meta-label-color-space", color_space_value),
    ];
    // Color-pipeline rows are meaningful only once a decoded pixel buffer is present.
    if ready_image.is_some() {
        image_rows.push(row(
            "meta-label-icc-mode",
            format_meta_icc_mode(snap.config.color_management_mode, tr),
        ));
        if let Some(hdr) = ready_image.and_then(|image| image.color.hdr_metadata) {
            if let Some(max_cll) = hdr.max_cll {
                image_rows.push(row("meta-label-max-cll", format_meta_nits(max_cll, tr)));
            }
            if let Some(max_fall) = hdr.max_fall {
                image_rows.push(row("meta-label-max-fall", format_meta_nits(max_fall, tr)));
            }
        }
    }
    if let Some(gain_map) = meta
        .and_then(|m| m.gain_map)
        .or_else(|| ready_image.and_then(|image| image.color.gain_map))
    {
        image_rows.push(row(
            "meta-label-gain-map",
            format_meta_gain_map(&gain_map, tr),
        ));
    }
    image_rows.push(row(
        "meta-label-orientation",
        meta.and_then(|m| m.orientation)
            .map(|value| value.to_string())
            .unwrap_or_else(|| fallback.clone()),
    ));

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
pub fn render_meta_info_modal<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    cx: &mut Context<C>,
) -> AnyElement {
    let sections = build_meta_information(snap, tr);
    let map_coords = snap.document.metadata.and_then(map_coordinates);
    let actions = DialogActions::from_context(cx);
    render_meta_info_sections(sections, map_coords, view_w, view_h, tr, palette, &actions)
}

/// Render precomputed metadata sections (cached by the lazy `MetaInfoModalView` entity).
pub(crate) fn render_meta_info_sections<C: DialogActionHost>(
    sections: Vec<MetaSection>,
    map_coords: Option<(f64, f64)>,
    view_w: f32,
    view_h: f32,
    tr: &Translator,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let (modal_w, modal_h) = meta_modal_size(view_w, view_h);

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
            section_col = section_col.child(div().pt_1().child(text_button(
                "rv-meta-open-map",
                tr.t("meta-open-in-map"),
                ButtonVariant::Default,
                ButtonLayout::Roomy,
                palette,
                UiAction::OpenMap { lat, lon },
                actions,
            )));
        }
        body = body.child(section_col);
    }

    let footer = div()
        .flex_shrink_0()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_2()
        .child(text_button(
            "rv-meta-copy-all",
            tr.t("meta-copy-all"),
            ButtonVariant::Active,
            ButtonLayout::Roomy,
            palette,
            UiAction::CopyMetaInfoToClipboard,
            actions,
        ))
        .child(text_button(
            "rv-meta-close",
            tr.t("dialog-close"),
            ButtonVariant::Default,
            ButtonLayout::Roomy,
            palette,
            UiAction::CloseModal,
            actions,
        ));

    let card = card("rv-meta-info-modal", modal_w, palette)
        .h(px(modal_h))
        .overflow_hidden()
        .child(modal_frame::title_bar(tr.t("meta-dialog-title"), None))
        .child(body)
        .child(footer);
    backdrop("rv-meta-backdrop", palette, actions, card)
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
