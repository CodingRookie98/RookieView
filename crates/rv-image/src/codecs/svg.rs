// SPDX-License-Identifier: GPL-3.0-only
//! SVG (`.svg`) decoder backed by `resvg` / `usvg`.
//!
//! Hard security rails from `ADR-0010 §2.2 (A6)`:
//! * custom `resolve_string` and `resolve_data` resolvers return `None`, forbidding any
//!   local/external file or data-URI reads;
//! * `max_depth` is lowered from the 1024 default;
//! * pixel limits are enforced before allocating a [`resvg::tiny_skia::Pixmap`].

use std::sync::OnceLock;

use rv_core::{DecodedImage, FormatKind, ImageError};

use super::HeaderInfo;
use crate::DecodeLimits;

/// Reduced XML nesting cap (usvg default is 1024).
const SVG_MAX_DEPTH: u32 = 32;

fn system_fonts() -> &'static resvg::usvg::FontdbResolver {
    static FONTS: OnceLock<resvg::usvg::FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(resvg::usvg::FontdbResolver::system)
}

pub(crate) fn has_magic(bytes: &[u8]) -> bool {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let Some(start) = body.iter().position(|byte| !byte.is_ascii_whitespace()) else {
        return false;
    };
    if body.get(start) != Some(&b'<') {
        return false;
    }
    let limit = body.len().min(start + 8192);
    body[start..limit]
        .windows(4)
        .any(|window| window == b"<svg")
}

fn render_tree(bytes: &[u8]) -> Result<resvg::usvg::Tree, ImageError> {
    let options = resvg::usvg::Options {
        max_depth: SVG_MAX_DEPTH,
        resources_dir: None,
        ..resvg::usvg::Options::default()
    };
    let resolvers = resvg::usvg::Resolvers {
        image_href: resvg::usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: system_fonts() as &dyn resvg::usvg::FontResolver,
    };
    resvg::usvg::Tree::from_data(bytes, &options, &resolvers)
        .map_err(|error| ImageError::Decode(format!("invalid SVG: {error}")))
}

fn tree_dimensions(
    tree: &resvg::usvg::Tree,
    limits: DecodeLimits,
) -> Result<(u32, u32), ImageError> {
    let size = tree.size();
    let width = size.width();
    let height = size.height();
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(ImageError::Decode(format!(
            "invalid SVG dimensions: {width}x{height}"
        )));
    }
    let width = width.ceil();
    let height = height.ceil();
    if width > u32::MAX as f32 || height > u32::MAX as f32 {
        return Err(ImageError::TooLarge(
            "SVG dimensions exceed the u32 pixel coordinate range".into(),
        ));
    }
    let width = width as u32;
    let height = height as u32;
    crate::check_dimensions_with(width, height, limits)?;
    Ok((width, height))
}

pub(crate) fn decode(bytes: &[u8], limits: DecodeLimits) -> Result<DecodedImage, ImageError> {
    let tree = render_tree(bytes)?;
    let (width, height) = tree_dimensions(&tree, limits)?;
    let rgba_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    crate::check_memory_with(width, height, rgba_bytes, limits)?;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height).ok_or_else(|| {
        ImageError::TooLarge(format!("cannot allocate SVG pixmap for {width}x{height}"))
    })?;
    {
        let mut pixmap_mut = pixmap.as_mut();
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::default(),
            &mut pixmap_mut,
        );
    }
    let rgba8 = pixmap.take_demultiplied();
    let expected_len = usize::try_from(rgba_bytes)
        .map_err(|_| ImageError::TooLarge("SVG output buffer does not fit in memory".into()))?;
    if rgba8.len() != expected_len {
        return Err(ImageError::Decode(format!(
            "SVG renderer produced {} bytes, expected {expected_len}",
            rgba8.len()
        )));
    }
    Ok(DecodedImage::from_rgba8(
        width,
        height,
        rgba8,
        FormatKind::Svg,
    ))
}

const SVG_PROBE_PREFIX_BYTES: usize = 65_536;

#[derive(Default)]
struct SvgRootAttributes<'a> {
    width: Option<&'a str>,
    height: Option<&'a str>,
    view_box: Option<&'a str>,
}

fn skip_doctype(input: &str) -> Option<&str> {
    let rest = input.strip_prefix("<!DOCTYPE")?;
    let mut bracket_depth = 0usize;
    let mut quote: Option<char> = None;
    for (offset, ch) in rest.char_indices() {
        if let Some(open) = quote {
            if ch == open {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' => bracket_depth = bracket_depth.saturating_add(1),
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '>' if bracket_depth == 0 => return Some(&rest[offset + ch.len_utf8()..]),
            _ => {}
        }
    }
    None
}

fn find_tag_end(input: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (offset, ch) in input.char_indices() {
        if let Some(open) = quote {
            if ch == open {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '>' {
            return Some(offset);
        }
    }
    None
}

fn parse_svg_attributes(tag: &str) -> Option<SvgRootAttributes<'_>> {
    let mut rest = tag.strip_prefix("<svg")?;
    let mut attrs = SvgRootAttributes::default();
    loop {
        rest = rest.trim_start();
        if rest.starts_with("/>") {
            return Some(attrs);
        }
        if rest.starts_with('>') {
            return Some(attrs);
        }
        if let Some(after) = rest.strip_prefix('/') {
            rest = after;
            continue;
        }
        if rest.is_empty() {
            return None;
        }
        let name_end = rest
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '=' | '/' | '>'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            return None;
        }
        let name = &rest[..name_end];
        rest = rest[name_end..].trim_start();
        rest = rest.strip_prefix('=')?;
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        let (value, after) = if matches!(first, '"' | '\'') {
            let body = &rest[first.len_utf8()..];
            let end = body.find(first)?;
            (&body[..end], &body[end + first.len_utf8()..])
        } else {
            let end = rest
                .find(|ch: char| ch.is_whitespace() || matches!(ch, '/' | '>'))
                .unwrap_or(rest.len());
            if end == 0 {
                return None;
            }
            (&rest[..end], &rest[end..])
        };
        rest = after;
        match name {
            "width" => attrs.width = Some(value),
            "height" => attrs.height = Some(value),
            "viewBox" => attrs.view_box = Some(value),
            _ => {}
        }
    }
}

fn parse_svg_length(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.ends_with('%') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let (number, factor) = if let Some(value) = lower.strip_suffix("px") {
        (value, 1.0)
    } else if let Some(value) = lower.strip_suffix("pt") {
        (value, 4.0 / 3.0)
    } else if let Some(value) = lower.strip_suffix("pc") {
        (value, 16.0)
    } else if let Some(value) = lower.strip_suffix("in") {
        (value, 96.0)
    } else if let Some(value) = lower.strip_suffix("cm") {
        (value, 96.0 / 2.54)
    } else if let Some(value) = lower.strip_suffix("mm") {
        (value, 96.0 / 25.4)
    } else {
        (lower.as_str(), 1.0)
    };
    let value: f64 = number.trim().parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let scaled = value * factor;
    if scaled.is_finite() && scaled > 0.0 {
        Some(scaled)
    } else {
        None
    }
}

fn parse_view_box(raw: &str) -> Option<(f64, f64)> {
    let mut values = Vec::new();
    for part in raw
        .split(|ch: char| ch.is_whitespace() || ch == ',')
        .filter(|part| !part.is_empty())
    {
        let value: f64 = part.parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        values.push(value);
    }
    if values.len() != 4 {
        return None;
    }
    let width = values[2];
    let height = values[3];
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some((width, height))
}

fn rounded_svg_dimensions(width: f64, height: f64) -> Option<(u32, u32)> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let width = width.round().max(1.0);
    let height = height.round().max(1.0);
    if width > u32::MAX as f64 || height > u32::MAX as f64 {
        return None;
    }
    Some((width as u32, height as u32))
}

fn probe_svg_root_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let prefix = bytes.get(..bytes.len().min(SVG_PROBE_PREFIX_BYTES))?;
    let mut rest = std::str::from_utf8(prefix).ok()?;
    rest = rest.strip_prefix('\u{FEFF}').unwrap_or(rest).trim_start();
    loop {
        if let Some(after_open) = rest.strip_prefix("<?") {
            let end = after_open.find("?>")?;
            rest = after_open[end + 2..].trim_start();
        } else if let Some(after_open) = rest.strip_prefix("<!--") {
            let end = after_open.find("-->")?;
            rest = after_open[end + 3..].trim_start();
        } else if rest.starts_with("<!DOCTYPE") {
            rest = skip_doctype(rest)?.trim_start();
        } else {
            break;
        }
    }
    let after_name = rest.strip_prefix("<svg")?;
    let next = after_name.chars().next()?;
    if !next.is_whitespace() && next != '/' && next != '>' {
        return None;
    }
    let tag_end = find_tag_end(rest)?;
    let attrs = parse_svg_attributes(&rest[..=tag_end])?;
    if let (Some(width), Some(height)) = (attrs.width, attrs.height)
        && let (Some(width), Some(height)) = (parse_svg_length(width), parse_svg_length(height))
    {
        return rounded_svg_dimensions(width, height);
    }
    let (width, height) = parse_view_box(attrs.view_box?)?;
    rounded_svg_dimensions(width, height)
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    match probe_svg_root_dimensions(bytes) {
        Some((width, height)) => HeaderInfo::with_dims(width, height),
        None => HeaderInfo::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::probe_svg_root_dimensions;

    #[test]
    fn probe_svg_root_dimensions_reads_units_viewbox_and_prelude() {
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"37\" height=\"19\"></svg>"),
            Some((37, 19))
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width='10pt' height='10mm'>"),
            Some((13, 38))
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"2pc\" height=\"1in\" />"),
            Some((32, 96))
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"2.54cm\" height=\"25.4mm\"/>"),
            Some((96, 96))
        );
        assert_eq!(
            probe_svg_root_dimensions(
                b"<svg width=\"100%\" height=\"50%\" viewBox=\"0,0,40,20\"></svg>"
            ),
            Some((40, 20))
        );
        assert_eq!(
            probe_svg_root_dimensions(
                b"<?xml version=\"1.0\"?><!-- lead --><!DOCTYPE svg [ <!ENTITY x \"a>b\"> ]><svg viewBox='0 0 24 16'>"
            ),
            Some((24, 16))
        );
        assert_eq!(
            probe_svg_root_dimensions("\u{FEFF}<svg width='8' height='6'/>".as_bytes()),
            Some((8, 6))
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg data-x=\">\" width=\"5\" height=\"4\"></svg>"),
            Some((5, 4))
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"10\" viewBox=\"0 0 5 5\">"),
            Some((5, 5))
        );
    }

    #[test]
    fn probe_svg_root_dimensions_rejects_unsafe_or_incomplete_inputs() {
        assert_eq!(
            probe_svg_root_dimensions(b"<svgx width=\"10\" height=\"10\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"0\" height=\"10\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"NaN\" height=\"10\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"10em\" height=\"10\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"1e100\" height=\"10\" viewBox=\"0 0 5 5\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"10\" height=\"0\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<?xml version=\"1.0\" <svg width=\"1\" height=\"1\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<!-- no close <svg width=\"1\" height=\"1\">"),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(
                b"<!DOCTYPE svg [ <!ENTITY x \"y\"> <svg width=\"1\" height=\"1\">"
            ),
            None
        );
        assert_eq!(
            probe_svg_root_dimensions(b"<svg width=\"10\" height=\"10\""),
            None
        );
        assert_eq!(probe_svg_root_dimensions(&[0xFF, 0xFE, b'<']), None);
    }
}
