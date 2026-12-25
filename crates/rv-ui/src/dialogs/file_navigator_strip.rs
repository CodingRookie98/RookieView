// SPDX-License-Identifier: GPL-3.0-only
//! Thumbnail filmstrip embedded at the top of the `Enter` file navigator modal.
//!
//! Rendering only reads pre-fetched [`ThumbnailFrame`] values stored in [`ShellUiState`];
//! file I/O and thumbnail scheduling stay in event handlers via [`crate::shell`].

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, ImageSource, MouseButton, MouseDownEvent, RenderImage, SharedString, Window, div,
    img, prelude::*, px, rgb,
};
use rv_core::ViewSnapshot;

use crate::icons::{UiIcon, icon};
use crate::shell::ThumbnailFrame;
use crate::theme::ThemePalette;
use crate::ui_actions::UiAction;

use super::modal_controls::{DialogActionHost, DialogActions};

/// Maximum number of thumbnail tiles rendered at once in the strip.
pub const FILE_NAV_STRIP_WINDOW_SIZE: usize = 8;
/// Number of neighbor thumbnails requested on each side of the rendered window.
pub const FILE_NAV_STRIP_REQUEST_MARGIN: usize = 2;
/// Viewport width at or below which the strip switches to its compact narrow layout.
pub const STRIP_NARROW_WIDTH_PX: f32 = 640.0;
const TILE_ASPECT_WIDTH: f32 = 3.0;
const TILE_ASPECT_HEIGHT: f32 = 2.0;
const TILE_INSET_PX: f32 = 8.0;

/// Cache of GPUI `RenderImage` handles for the current filmstrip request window.
///
/// The map key is the thumbnail path; the stored pointer is `Arc::as_ptr(&frame.rgba8)`
/// so a hot-replaced frame rebuilds its handle while unchanged redraws reuse the same
/// `ImageId` without re-running RGBA to BGRA conversion.
#[derive(Debug, Default)]
pub struct ThumbnailRenderCache {
    entries: BTreeMap<PathBuf, (usize, Arc<RenderImage>)>,
}

impl ThumbnailRenderCache {
    /// Number of cached thumbnail handles.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache holds no thumbnail handles.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Return the cached handle for `frame`, or convert RGBA8 to BGRA8 once and insert it.
    ///
    /// When `path` already maps to a different `frame.rgba8` allocation, the replaced
    /// handle is passed to `drop_fn` so the caller can recycle it from the GPU atlas.
    pub fn get_or_build<F>(
        &mut self,
        path: &Path,
        frame: &ThumbnailFrame,
        mut drop_fn: F,
    ) -> Option<Arc<RenderImage>>
    where
        F: FnMut(Arc<RenderImage>),
    {
        if !frame.is_valid() {
            return None;
        }
        let frame_ptr = Arc::as_ptr(&frame.rgba8) as *const u8 as usize;
        if let Some((cached_ptr, cached)) = self.entries.get(path)
            && *cached_ptr == frame_ptr
        {
            return Some(Arc::clone(cached));
        }
        let image = build_thumbnail_render_image(frame)?;
        if let Some((_, old)) = self
            .entries
            .insert(path.to_path_buf(), (frame_ptr, Arc::clone(&image)))
        {
            drop_fn(old);
        }
        Some(image)
    }

    /// Keep only handles whose path is present in `keep`, recycling evicted handles via `drop_fn`.
    pub fn retain_paths<F>(&mut self, keep: &[PathBuf], mut drop_fn: F)
    where
        F: FnMut(Arc<RenderImage>),
    {
        let keep: BTreeSet<PathBuf> = keep.iter().cloned().collect();
        let stale: Vec<PathBuf> = self
            .entries
            .keys()
            .filter(|path| !keep.contains(path.as_path()))
            .cloned()
            .collect();
        for path in stale {
            if let Some((_, old)) = self.entries.remove(&path) {
                drop_fn(old);
            }
        }
    }

    /// Remove every cached handle and pass each to `drop_fn`.
    pub fn clear_with<F>(&mut self, mut drop_fn: F)
    where
        F: FnMut(Arc<RenderImage>),
    {
        for (_, (_, old)) in std::mem::take(&mut self.entries) {
            drop_fn(old);
        }
    }
}

/// Whether the 120 ms thumbnail poll must keep running for the given window paths.
///
/// Paths with a valid ready frame or an explicit decode failure are settled; any
/// other path keeps the poll alive until `refresh_thumbnail_strip` issues a new request.
pub fn should_continue_thumbnail_poll(
    request_paths: &[PathBuf],
    frames: &BTreeMap<PathBuf, ThumbnailFrame>,
    failures: &BTreeSet<PathBuf>,
) -> bool {
    request_paths.iter().any(|path| {
        let ready = frames.get(path).is_some_and(ThumbnailFrame::is_valid);
        !ready && !failures.contains(path)
    })
}

/// Decode state of one strip tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripTileStatus {
    /// A valid thumbnail frame is available.
    Ready,
    /// A provider is attached and the thumbnail is still decoding.
    Decoding,
    /// No provider is attached, the frame is invalid, or decoding failed.
    Unavailable,
}

/// Pure visual decision for one strip tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripTileStyle {
    pub selected: bool,
    pub status: StripTileStatus,
}

/// Pure layout metrics for the strip at a given viewport width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripLayout {
    pub narrow: bool,
    pub horizontal_scroll: bool,
    pub tile_width_px: f32,
    pub tile_height_px: f32,
    pub strip_height_px: f32,
    pub max_body_height_px: f32,
    pub min_body_height_px: f32,
}

/// Bounded window of file indices rendered by the strip around `selected`.
pub fn compute_strip_window(total_len: usize, selected: usize) -> Range<usize> {
    super::file_navigator::compute_file_nav_window(total_len, selected, FILE_NAV_STRIP_WINDOW_SIZE)
}

/// Expand a rendered window by [`FILE_NAV_STRIP_REQUEST_MARGIN`] neighbors on both sides.
pub fn strip_request_range(total_len: usize, window: &Range<usize>) -> Range<usize> {
    if total_len == 0 || window.is_empty() {
        return 0..0;
    }
    let start = window
        .start
        .min(total_len)
        .saturating_sub(FILE_NAV_STRIP_REQUEST_MARGIN);
    let end = window
        .end
        .min(total_len)
        .saturating_add(FILE_NAV_STRIP_REQUEST_MARGIN)
        .min(total_len);
    if start >= end { 0..0 } else { start..end }
}

/// Paths to request from the thumbnail provider for the strip window (bounded slice only).
pub fn strip_request_paths(files: &[PathBuf], window: &Range<usize>) -> Vec<PathBuf> {
    let range = strip_request_range(files.len(), window);
    files
        .get(range)
        .map(<[PathBuf]>::to_vec)
        .unwrap_or_default()
}

/// Resolve the strip tile decode status from provider attachment and a cached frame.
pub fn strip_tile_status(
    provider_attached: bool,
    frame: Option<&ThumbnailFrame>,
) -> StripTileStatus {
    match frame {
        Some(frame) if frame.is_valid() => StripTileStatus::Ready,
        Some(_) => StripTileStatus::Unavailable,
        None if provider_attached => StripTileStatus::Decoding,
        None => StripTileStatus::Unavailable,
    }
}

/// Resolve the strip tile decode status, treating an explicit failure as Unavailable
/// unless a valid frame is already available.
pub fn strip_tile_status_with_failure(
    provider_attached: bool,
    frame: Option<&ThumbnailFrame>,
    failed: bool,
) -> StripTileStatus {
    if matches!(frame, Some(frame) if frame.is_valid()) {
        return StripTileStatus::Ready;
    }
    if failed {
        return StripTileStatus::Unavailable;
    }
    strip_tile_status(provider_attached, frame)
}

/// Combine selection and decode status for one strip tile.
pub fn strip_tile_style(
    index: usize,
    selected: usize,
    provider_attached: bool,
    frame: Option<&ThumbnailFrame>,
) -> StripTileStyle {
    StripTileStyle {
        selected: index == selected,
        status: strip_tile_status(provider_attached, frame),
    }
}

/// Combine selection and failure-aware status for one strip tile.
pub fn strip_tile_style_with_failure(
    index: usize,
    selected: usize,
    provider_attached: bool,
    frame: Option<&ThumbnailFrame>,
    failed: bool,
) -> StripTileStyle {
    StripTileStyle {
        selected: index == selected,
        status: strip_tile_status_with_failure(provider_attached, frame, failed),
    }
}

/// Compute responsive strip metrics; narrow windows keep horizontal scrolling and reserve height
/// for the list/grid body below.
pub fn strip_layout(view_w: f32) -> StripLayout {
    let narrow = view_w.is_finite() && view_w <= STRIP_NARROW_WIDTH_PX;
    let (tile_width_px, strip_height_px, max_body_height_px, min_body_height_px) = if narrow {
        (84.0, 74.0, 240.0, 140.0)
    } else {
        (96.0, 84.0, 300.0, 160.0)
    };
    StripLayout {
        narrow,
        horizontal_scroll: true,
        tile_width_px,
        tile_height_px: tile_width_px * TILE_ASPECT_HEIGHT / TILE_ASPECT_WIDTH,
        strip_height_px,
        max_body_height_px,
        min_body_height_px,
    }
}

/// Fit `width x height` proportionally into `max_w x max_h` without upscaling.
pub fn fit_thumbnail_dimensions(width: u32, height: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if width == 0 || height == 0 || max_w == 0 || max_h == 0 {
        return (0, 0);
    }
    if width <= max_w && height <= max_h {
        return (width, height);
    }
    let (src_w, src_h) = (u64::from(width), u64::from(height));
    let (slot_w, slot_h) = (u64::from(max_w), u64::from(max_h));
    if slot_w.saturating_mul(src_h) <= slot_h.saturating_mul(src_w) {
        let out_h = ((src_h.saturating_mul(slot_w).saturating_add(src_w / 2)) / src_w)
            .clamp(1, slot_h) as u32;
        (max_w, out_h)
    } else {
        let out_w = ((src_w.saturating_mul(slot_h).saturating_add(src_h / 2)) / src_h)
            .clamp(1, slot_w) as u32;
        (out_w, max_h)
    }
}

fn build_thumbnail_render_image(frame: &ThumbnailFrame) -> Option<Arc<RenderImage>> {
    if !frame.is_valid() {
        return None;
    }
    let mut bytes = frame.rgba8.to_vec();
    crate::viewport_lite::rgba_to_bgra_in_place(&mut bytes);
    crate::presenter::bgra8_to_render_image(frame.width, frame.height, bytes).ok()
}

fn placeholder_tile(status: StripTileStatus, palette: &ThemePalette) -> AnyElement {
    match status {
        StripTileStatus::Decoding => div()
            .size_full()
            .rounded_sm()
            .bg(rgb(palette.row_bg))
            .into_any_element(),
        StripTileStatus::Unavailable | StripTileStatus::Ready => div()
            .size_full()
            .rounded_sm()
            .bg(rgb(palette.row_bg))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(UiIcon::Image, 18.0, palette.text_muted))
            .into_any_element(),
    }
}

fn render_strip_tile<C: DialogActionHost>(
    index: usize,
    frame: Option<&ThumbnailFrame>,
    render_image: Option<&Arc<RenderImage>>,
    style: StripTileStyle,
    layout: StripLayout,
    palette: &ThemePalette,
    actions: &DialogActions<C>,
) -> AnyElement {
    let border_color = if style.selected {
        palette.btn_active_border
    } else {
        palette.surface_border
    };
    let border_width = if style.selected { 2.0 } else { 1.0 };
    let hover_bg = palette.row_alt_bg;
    let inner_max_w = (layout.tile_width_px - TILE_INSET_PX).max(1.0) as u32;
    let inner_max_h = (layout.tile_height_px - TILE_INSET_PX).max(1.0) as u32;
    let content = match (style.status, frame, render_image) {
        (StripTileStatus::Ready, Some(frame), Some(render_image)) => {
            let fit = fit_thumbnail_dimensions(frame.width, frame.height, inner_max_w, inner_max_h);
            if fit.0 > 0 && fit.1 > 0 {
                let source: ImageSource = Arc::clone(render_image).into();
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(img(source).w(px(fit.0 as f32)).h(px(fit.1 as f32)))
                    .into_any_element()
            } else {
                placeholder_tile(StripTileStatus::Unavailable, palette)
            }
        }
        _ => placeholder_tile(style.status, palette),
    };
    let tile_id: SharedString = format!("rv-nav-strip-tile-{index}").into();
    div()
        .id(tile_id)
        .w(px(layout.tile_width_px))
        .h(px(layout.tile_height_px))
        .flex_none()
        .p(px(2.0))
        .rounded_sm()
        .bg(rgb(palette.row_alt_bg))
        .border(px(border_width))
        .border_color(rgb(border_color))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(hover_bg)))
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, {
            let actions = actions.clone();
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                actions.dispatch(UiAction::SelectFileNavIndex(index), window, cx);
                if event.click_count >= 2 {
                    actions.dispatch(UiAction::ConfirmFileNavJump, window, cx);
                }
            }
        })
        .child(content)
        .into_any_element()
}

/// Render the horizontal thumbnail strip for the active file navigator window.
#[expect(
    clippy::too_many_arguments,
    reason = "strip render forwards snapshot, selected index, thumbnail state, viewport, palette, cache, window, and actions"
)]
pub(crate) fn render_file_navigator_strip<C: DialogActionHost>(
    snap: &ViewSnapshot<'_>,
    selected: usize,
    frames: &BTreeMap<PathBuf, ThumbnailFrame>,
    failures: &BTreeSet<PathBuf>,
    pool_attached: bool,
    view_w: f32,
    palette: &ThemePalette,
    cache: &mut ThumbnailRenderCache,
    window: &mut Window,
    actions: &DialogActions<C>,
) -> Option<AnyElement> {
    let total = snap.document.files.len();
    if total == 0 {
        return None;
    }
    let selected = selected.min(total - 1);
    let window_range = compute_strip_window(total, selected);
    if window_range.is_empty() {
        return None;
    }
    let layout = strip_layout(view_w);
    let mut strip = div()
        .id("rv-file-nav-strip")
        .flex_shrink_0()
        .w_full()
        .h(px(layout.strip_height_px))
        .overflow_x_scroll()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_1()
        .border_b_1()
        .border_color(rgb(palette.surface_divider));
    for index in window_range {
        let Some(path) = snap.document.files.get(index) else {
            continue;
        };
        let frame = frames.get(path);
        let style = strip_tile_style_with_failure(
            index,
            selected,
            pool_attached,
            frame,
            failures.contains(path),
        );
        let render_image = match (style.status, frame) {
            (StripTileStatus::Ready, Some(frame)) => cache.get_or_build(path, frame, |old| {
                let _ = window.drop_image(old);
            }),
            _ => None,
        };
        strip = strip.child(render_strip_tile(
            index,
            frame,
            render_image.as_ref(),
            style,
            layout,
            palette,
            actions,
        ));
    }
    Some(strip.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_window_and_request_range_stay_bounded() {
        assert_eq!(compute_strip_window(0, 0), 0..0);
        assert_eq!(compute_strip_window(100, 50), 46..54);
        assert_eq!(strip_request_range(100, &(46..54)), 44..56);
        assert_eq!(strip_request_range(8, &(0..8)), 0..8);
        assert_eq!(strip_request_range(0, &(0..0)), 0..0);
    }

    #[test]
    fn tile_statuses_degrade_when_no_provider_is_attached() {
        let frame = ThumbnailFrame {
            width: 1,
            height: 1,
            rgba8: std::sync::Arc::from([1_u8, 2, 3, 255]),
        };
        assert_eq!(
            strip_tile_status(true, Some(&frame)),
            StripTileStatus::Ready
        );
        assert_eq!(strip_tile_status(true, None), StripTileStatus::Decoding);
        assert_eq!(strip_tile_status(false, None), StripTileStatus::Unavailable);
        let invalid = ThumbnailFrame {
            width: 2,
            height: 2,
            rgba8: std::sync::Arc::from([0_u8; 4]),
        };
        assert_eq!(
            strip_tile_status(true, Some(&invalid)),
            StripTileStatus::Unavailable
        );
        let style = strip_tile_style(2, 2, false, Some(&frame));
        assert!(style.selected);
        assert_eq!(style.status, StripTileStatus::Ready);
    }

    #[test]
    fn strip_layout_keeps_fixed_aspect_and_narrow_scrolling() {
        for width in [320.0_f32, 480.0, 640.0, 641.0, 1200.0] {
            let layout = strip_layout(width);
            assert!(layout.horizontal_scroll);
            assert!(
                (layout.tile_width_px / layout.tile_height_px - 1.5).abs() < 1e-6,
                "aspect drifted at {width}: {layout:?}"
            );
            assert!(layout.min_body_height_px > 0.0);
            assert!(layout.max_body_height_px > layout.min_body_height_px);
        }
        assert!(strip_layout(640.0).narrow);
        assert!(!strip_layout(641.0).narrow);
    }

    #[test]
    fn thumbnail_fit_preserves_aspect_without_upscaling() {
        assert_eq!(fit_thumbnail_dimensions(160, 120, 160, 120), (160, 120));
        assert_eq!(fit_thumbnail_dimensions(320, 200, 160, 120), (160, 100));
        assert_eq!(fit_thumbnail_dimensions(200, 400, 160, 120), (60, 120));
        assert_eq!(fit_thumbnail_dimensions(0, 400, 160, 120), (0, 0));
        assert_eq!(fit_thumbnail_dimensions(20, 10, 0, 10), (0, 0));
    }

    #[test]
    fn strip_tile_status_with_failure_maps_failed_to_unavailable_and_prefers_valid_frame() {
        let valid = ThumbnailFrame {
            width: 1,
            height: 1,
            rgba8: std::sync::Arc::from([10_u8, 20, 30, 255]),
        };
        let invalid = ThumbnailFrame {
            width: 2,
            height: 2,
            rgba8: std::sync::Arc::from([0_u8; 4]),
        };
        assert_eq!(
            strip_tile_status_with_failure(true, None, true),
            StripTileStatus::Unavailable
        );
        assert_eq!(
            strip_tile_status_with_failure(true, Some(&invalid), true),
            StripTileStatus::Unavailable
        );
        assert_eq!(
            strip_tile_status_with_failure(true, Some(&valid), true),
            StripTileStatus::Ready
        );
        assert_eq!(
            strip_tile_status_with_failure(true, None, false),
            StripTileStatus::Decoding
        );
        assert_eq!(
            strip_tile_status_with_failure(false, None, true),
            StripTileStatus::Unavailable
        );
        let failed_style = strip_tile_style_with_failure(4, 3, true, None, true);
        assert!(!failed_style.selected);
        assert_eq!(failed_style.status, StripTileStatus::Unavailable);
        let ready_style = strip_tile_style_with_failure(3, 3, true, Some(&valid), true);
        assert!(ready_style.selected);
        assert_eq!(ready_style.status, StripTileStatus::Ready);
    }
}
