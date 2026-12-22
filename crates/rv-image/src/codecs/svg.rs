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
    Ok(DecodedImage {
        width,
        height,
        rgba8,
        format: FormatKind::Svg,
    })
}

pub(crate) fn probe_header(bytes: &[u8]) -> HeaderInfo {
    let Ok(tree) = render_tree(bytes) else {
        return HeaderInfo::default();
    };
    match tree_dimensions(&tree, DecodeLimits::DEFAULT) {
        Ok((width, height)) => HeaderInfo::with_dims(width, height),
        Err(_) => HeaderInfo::default(),
    }
}
