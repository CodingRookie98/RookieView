// SPDX-License-Identifier: GPL-3.0-only
//! Viewport state and math for image display.
//!
//! Coordinate system: `(0, 0)` is the top-left corner of the viewport; `offset_*` is the
//! logical-pixel offset of the displayed image's top-left corner relative to the viewport's
//! top-left corner; `zoom` is the absolute scale relative to original image pixels (`1.0 = 1:1`).

use crate::effects::ZoomLockState;
use crate::reading::FitPolicy;

/// Lower bound for manual zoom (absolute scale, 5%).
pub const MIN_ZOOM: f32 = 0.05;
/// Upper bound for manual zoom (absolute scale, 12000%).
pub const MAX_ZOOM: f32 = 120.0;
/// Scale multiplier per wheel notch (Windows 120 delta).
pub const WHEEL_ZOOM_STEP: f32 = 1.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// Fit to window; refits automatically on resize.
    Fit,
    /// Free zoom/pan (after wheel/1:1/pan); resize preserves scale and center image anchor.
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportState {
    image_w: u32,
    image_h: u32,
    view_w: f32,
    view_h: f32,
    zoom: f32,
    offset_x: f32,
    offset_y: f32,
    mode: ViewMode,
    fit_policy: FitPolicy,
    stretch_small: bool,
    zoom_lock: ZoomLockState,
    pending_fix_zoom: Option<f32>,
    pending_fix_offset: Option<(f32, f32)>,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewportState {
    /// Create an empty viewport initialized to [`ViewMode::Fit`] and [`FitPolicy::FitWindow`].
    pub fn new() -> Self {
        Self {
            image_w: 0,
            image_h: 0,
            view_w: 0.0,
            view_h: 0.0,
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            mode: ViewMode::Fit,
            fit_policy: FitPolicy::FitWindow,
            stretch_small: true,
            zoom_lock: ZoomLockState::default(),
            pending_fix_zoom: None,
            pending_fix_offset: None,
        }
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// Return the active [`FitPolicy`].
    pub fn fit_policy(&self) -> FitPolicy {
        self.fit_policy
    }

    /// Return whether images smaller than the viewport are scaled up in fit modes.
    pub fn stretch_small(&self) -> bool {
        self.stretch_small
    }

    /// Return the active page-change zoom/scroll lock toggles.
    pub fn zoom_lock(&self) -> ZoomLockState {
        self.zoom_lock
    }

    /// Replace the page-change zoom/scroll lock toggles.
    pub fn set_zoom_lock(&mut self, zoom_lock: ZoomLockState) {
        self.zoom_lock = zoom_lock;
    }

    /// Toggle preserving the current zoom level across page changes (`Ctrl+K`).
    pub fn toggle_fix_zoom_level(&mut self) {
        self.zoom_lock.fix_zoom_level = !self.zoom_lock.fix_zoom_level;
    }

    /// Toggle preserving the current pan offset (clamped) across page changes.
    pub fn toggle_fix_scroll_position(&mut self) {
        self.zoom_lock.fix_scroll_position = !self.zoom_lock.fix_scroll_position;
    }

    /// Update [`FitPolicy`] and immediately apply it to the current image.
    pub fn set_fit_policy(&mut self, policy: FitPolicy) {
        self.clear_pending_restore();
        self.fit_policy = policy;
        match policy {
            FitPolicy::FitWindow | FitPolicy::FitWidth | FitPolicy::FitHeight => {
                self.mode = ViewMode::Fit;
                self.apply_fit();
            }
            FitPolicy::ActualSize => {
                self.mode = ViewMode::Free;
                self.zoom = 1.0;
                self.center();
            }
            FitPolicy::Free => {
                self.mode = ViewMode::Free;
            }
        }
    }

    /// Set whether small images are stretched up to fit the viewport.
    pub fn set_stretch_small(&mut self, stretch: bool) {
        if self.stretch_small == stretch {
            return;
        }
        self.stretch_small = stretch;
        if self.mode == ViewMode::Fit {
            self.apply_fit();
        }
    }

    pub fn offset(&self) -> (f32, f32) {
        (self.offset_x, self.offset_y)
    }

    pub fn image_size(&self) -> (u32, u32) {
        (self.image_w, self.image_h)
    }

    pub fn viewport_size(&self) -> (f32, f32) {
        (self.view_w, self.view_h)
    }

    /// Displayed image dimensions in logical pixels.
    pub fn display_size(&self) -> (f32, f32) {
        if self.image_w == 0 || self.image_h == 0 {
            return (0.0, 0.0);
        }
        (
            self.image_w as f32 * self.zoom,
            self.image_h as f32 * self.zoom,
        )
    }

    fn valid_image(&self) -> bool {
        self.image_w > 0 && self.image_h > 0
    }

    fn valid_view(&self) -> bool {
        self.view_w.is_finite() && self.view_h.is_finite() && self.view_w > 0.0 && self.view_h > 0.0
    }

    /// Clear any not-yet-applied page-change zoom or scroll restoration.
    fn clear_pending_restore(&mut self) {
        self.pending_fix_zoom = None;
        self.pending_fix_offset = None;
    }

    /// Reset viewport presentation for a newly loaded image.
    ///
    /// Without locks this returns to [`ViewMode::Fit`] and discards prior `Free` zoom/pan. With
    /// [`ZoomLockState::fix_zoom_level`] the previous zoom is preserved (centered on the new
    /// image); with [`ZoomLockState::fix_scroll_position`] the previous offset is restored and
    /// clamped to the new image's bounds when [`Self::set_image`] receives its dimensions.
    pub fn reset_for_new_image(&mut self, image_w: u32, image_h: u32) {
        let had_image = self.valid_image();
        let prev_zoom = self.zoom;
        let prev_offset = (self.offset_x, self.offset_y);
        let preserve_zoom =
            self.zoom_lock.fix_zoom_level && had_image && prev_zoom.is_finite() && prev_zoom > 0.0;
        let preserve_scroll = self.zoom_lock.fix_scroll_position && had_image && self.valid_view();
        self.pending_fix_zoom = preserve_zoom.then_some(prev_zoom);
        self.pending_fix_offset = preserve_scroll.then_some(prev_offset);
        if preserve_zoom {
            self.mode = ViewMode::Free;
            self.fit_policy = FitPolicy::Free;
        } else {
            if matches!(self.fit_policy, FitPolicy::Free | FitPolicy::ActualSize) {
                self.fit_policy = FitPolicy::FitWindow;
            }
            self.mode = ViewMode::Fit;
            self.zoom = 1.0;
        }
        self.offset_x = 0.0;
        self.offset_y = 0.0;
        self.set_image(image_w, image_h);
    }

    /// Update the image dimensions; refits in `Fit` mode or re-centers in `Free` mode.
    pub fn set_image(&mut self, image_w: u32, image_h: u32) {
        self.image_w = image_w;
        self.image_h = image_h;
        if !self.valid_image() {
            if self.pending_fix_zoom.is_none() {
                self.zoom = 1.0;
            }
            if self.pending_fix_offset.is_none() {
                self.offset_x = 0.0;
                self.offset_y = 0.0;
            }
            return;
        }
        match self.mode {
            ViewMode::Fit => {
                self.pending_fix_zoom = None;
                self.apply_fit();
            }
            ViewMode::Free => {
                if let Some(zoom) = self.pending_fix_zoom.take() {
                    self.zoom = zoom;
                }
                self.center();
            }
        }
        if let Some((offset_x, offset_y)) = self.pending_fix_offset.take()
            && self.valid_view()
        {
            self.offset_x = offset_x;
            self.offset_y = offset_y;
            self.clamp_offsets();
        }
    }

    /// Update the viewport dimensions: refits in `Fit` mode, or preserves the center anchor in `Free` mode.
    pub fn set_viewport_size(&mut self, view_w: f32, view_h: f32) {
        let view_w = if view_w.is_finite() && view_w > 0.0 {
            view_w
        } else {
            0.0
        };
        let view_h = if view_h.is_finite() && view_h > 0.0 {
            view_h
        } else {
            0.0
        };
        if self.view_w == view_w && self.view_h == view_h {
            return;
        }
        let old_w = self.view_w;
        let old_h = self.view_h;
        if self.mode == ViewMode::Fit || !self.valid_image() || self.zoom <= 0.0 {
            self.view_w = view_w;
            self.view_h = view_h;
            if self.valid_image() {
                self.apply_fit();
            } else {
                self.center();
            }
            return;
        }
        let (cx_img, cy_img) = if old_w > 0.0 && old_h > 0.0 {
            (
                (old_w * 0.5 - self.offset_x) / self.zoom,
                (old_h * 0.5 - self.offset_y) / self.zoom,
            )
        } else {
            (self.image_w as f32 * 0.5, self.image_h as f32 * 0.5)
        };
        self.view_w = view_w;
        self.view_h = view_h;
        self.offset_x = view_w * 0.5 - cx_img * self.zoom;
        self.offset_y = view_h * 0.5 - cy_img * self.zoom;
        self.clamp_offsets();
    }

    /// Fit the image inside the viewport using [`FitPolicy::FitWindow`].
    pub fn fit(&mut self) {
        self.set_fit_policy(FitPolicy::FitWindow);
    }

    /// Switch to 1:1 actual pixel zoom centered in the viewport.
    pub fn actual_size(&mut self) {
        self.set_fit_policy(FitPolicy::ActualSize);
    }

    fn apply_fit(&mut self) {
        if !self.valid_image() || !self.valid_view() {
            return;
        }
        let raw_z = match self.fit_policy {
            FitPolicy::FitWindow => {
                (self.view_w / self.image_w as f32).min(self.view_h / self.image_h as f32)
            }
            FitPolicy::FitWidth => self.view_w / self.image_w as f32,
            FitPolicy::FitHeight => self.view_h / self.image_h as f32,
            FitPolicy::ActualSize | FitPolicy::Free => return,
        };
        if !raw_z.is_finite() || raw_z <= 0.0 {
            return;
        }
        let z = if !self.stretch_small && raw_z > 1.0 {
            1.0
        } else {
            raw_z
        };
        self.zoom = z;
        self.mode = ViewMode::Fit;
        self.center();
    }

    fn center(&mut self) {
        if !self.valid_image() || !self.valid_view() {
            self.offset_x = 0.0;
            self.offset_y = 0.0;
            return;
        }
        let (dw, dh) = self.display_size();
        self.offset_x = (self.view_w - dw) * 0.5;
        self.offset_y = (self.view_h - dh) * 0.5;
    }

    /// Clamp offsets: center along axes smaller than the viewport; keep edges flush when larger.
    fn clamp_offsets(&mut self) {
        if !self.valid_image() || !self.valid_view() {
            return;
        }
        let (dw, dh) = self.display_size();
        if dw <= self.view_w {
            self.offset_x = (self.view_w - dw) * 0.5;
        } else {
            self.offset_x = self.offset_x.clamp(self.view_w - dw, 0.0);
        }
        if dh <= self.view_h {
            self.offset_y = (self.view_h - dh) * 0.5;
        } else {
            self.offset_y = self.offset_y.clamp(self.view_h - dh, 0.0);
        }
    }

    fn apply_zoom_at(&mut self, new_zoom: f32, cursor_x: f32, cursor_y: f32) -> bool {
        if !new_zoom.is_finite()
            || new_zoom <= 0.0
            || !cursor_x.is_finite()
            || !cursor_y.is_finite()
            || !self.valid_image()
            || !self.valid_view()
            || self.zoom <= 0.0
        {
            return false;
        }
        if (new_zoom - self.zoom).abs() < 1e-6 {
            return false;
        }
        self.clear_pending_restore();
        let img_x = (cursor_x - self.offset_x) / self.zoom;
        let img_y = (cursor_y - self.offset_y) / self.zoom;
        self.zoom = new_zoom;
        self.mode = ViewMode::Free;
        self.fit_policy = FitPolicy::Free;
        self.offset_x = cursor_x - img_x * new_zoom;
        self.offset_y = cursor_y - img_y * new_zoom;
        self.clamp_offsets();
        true
    }

    /// Zoom around cursor `(cursor_x, cursor_y)` keeping the image point under the cursor fixed.
    pub fn zoom_at(&mut self, notches: f32, cursor_x: f32, cursor_y: f32) -> bool {
        if !notches.is_finite() || notches == 0.0 {
            return false;
        }
        let raw = self.zoom * WHEEL_ZOOM_STEP.powf(notches);
        if !raw.is_finite() {
            return false;
        }
        let min_allowed = MIN_ZOOM.min(self.zoom);
        let new_zoom = raw.clamp(min_allowed, MAX_ZOOM);
        self.apply_zoom_at(new_zoom, cursor_x, cursor_y)
    }

    /// Fine-adjust zoom by integer percentage points (`delta_pct`, e.g. `±1`) around `(cx, cy)`.
    pub fn zoom_fine_pct(&mut self, delta_pct: i32, cx: f32, cy: f32) -> bool {
        if delta_pct == 0 || !self.valid_image() || !self.valid_view() || self.zoom <= 0.0 {
            return false;
        }
        let raw = self.zoom + (delta_pct as f32) * 0.01;
        let min_allowed = if delta_pct < 0 {
            MIN_ZOOM.min(self.zoom)
        } else {
            MIN_ZOOM
        };
        let new_zoom = raw.clamp(min_allowed, MAX_ZOOM);
        self.apply_zoom_at(new_zoom, cx, cy)
    }

    /// Zoom directly to `target` scale clamped to [`MIN_ZOOM`]..=[`MAX_ZOOM`] around `(cx, cy)`.
    pub fn zoom_to(&mut self, target: f32, cx: f32, cy: f32) -> bool {
        if !target.is_finite() || target <= 0.0 {
            return false;
        }
        let new_zoom = target.clamp(MIN_ZOOM, MAX_ZOOM);
        self.apply_zoom_at(new_zoom, cx, cy)
    }

    /// Pan by `(dx, dy)` logical pixels, clamped to image edges.
    pub fn pan_by(&mut self, dx: f32, dy: f32) -> bool {
        if !dx.is_finite() || !dy.is_finite() || !self.valid_image() || !self.valid_view() {
            return false;
        }
        let old_x = self.offset_x;
        let old_y = self.offset_y;
        self.offset_x += dx;
        self.offset_y += dy;
        self.clamp_offsets();
        (self.offset_x - old_x).abs() > 1e-6 || (self.offset_y - old_y).abs() > 1e-6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    #[test]
    fn fit_fills_and_centers() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1200.0, 800.0);
        v.set_image(6000, 4000);
        approx(v.zoom(), 0.2);
        approx(v.offset().0, 0.0);
        approx(v.offset().1, 0.0);
        assert_eq!(v.mode(), ViewMode::Fit);
        assert_eq!(v.display_size(), (1200.0, 800.0));
    }

    #[test]
    fn fit_smaller_image_is_centered() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1200.0, 800.0);
        v.set_image(600, 400);
        approx(v.zoom(), 2.0);
        assert_eq!(v.display_size(), (1200.0, 800.0));
        let mut w = ViewportState::new();
        w.set_viewport_size(1000.0, 1000.0);
        w.set_image(200, 100);
        approx(w.zoom(), 5.0);
        approx(w.offset().0, 0.0);
        approx(w.offset().1, 250.0);
    }

    #[test]
    fn actual_size_is_one_to_one_and_centered() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1200.0, 800.0);
        v.set_image(6000, 4000);
        v.actual_size();
        assert_eq!(v.zoom(), 1.0);
        assert_eq!(v.mode(), ViewMode::Free);
        approx(v.offset().0, -2400.0);
        approx(v.offset().1, -1600.0);
    }

    #[test]
    fn reset_for_new_image_returns_to_fit_from_free_mode() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1200.0, 800.0);
        v.set_image(4000, 2000);
        v.actual_size();
        v.pan_by(150.0, 80.0);
        assert_eq!(v.mode(), ViewMode::Free);
        assert_eq!(v.zoom(), 1.0);

        v.reset_for_new_image(6000, 4000);
        assert_eq!(v.mode(), ViewMode::Fit);
        assert_eq!(v.image_size(), (6000, 4000));
        approx(v.zoom(), 0.2);
        approx(v.offset().0, 0.0);
        approx(v.offset().1, 0.0);

        v.reset_for_new_image(0, 0);
        assert_eq!(v.mode(), ViewMode::Fit);
        assert_eq!(v.image_size(), (0, 0));
        assert_eq!(v.zoom(), 1.0);
    }

    #[test]
    fn wheel_zoom_keeps_anchor_image_point_fixed() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(4000, 3000);
        v.actual_size();
        let (cx, cy) = (700.0, 300.0);
        let before = (
            (cx - v.offset().0) / v.zoom(),
            (cy - v.offset().1) / v.zoom(),
        );
        assert!(v.zoom_at(2.0, cx, cy));
        let after = (
            (cx - v.offset().0) / v.zoom(),
            (cy - v.offset().1) / v.zoom(),
        );
        approx(before.0, after.0);
        approx(before.1, after.1);
        assert!(v.zoom() > 1.0);
        assert_eq!(v.mode(), ViewMode::Free);
    }

    #[test]
    fn wheel_zoom_clamps_to_manual_range() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(400, 300);
        v.fit();
        for _ in 0..100 {
            v.zoom_at(1.0, 500.0, 400.0);
        }
        approx(v.zoom(), MAX_ZOOM);
        assert!(!v.zoom_at(1.0, 500.0, 400.0));
        for _ in 0..200 {
            v.zoom_at(-1.0, 500.0, 400.0);
        }
        approx(v.zoom(), MIN_ZOOM);
        assert!(!v.zoom_at(-1.0, 500.0, 400.0));
    }

    #[test]
    fn pan_clamps_at_edges_and_centers_when_small() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(4000, 3000);
        v.actual_size();
        let start = v.offset();
        assert!(v.pan_by(5000.0, 5000.0));
        approx(v.offset().0, 0.0);
        approx(v.offset().1, 0.0);
        assert!(v.pan_by(-100000.0, -100000.0));
        approx(v.offset().0, 1000.0 - 4000.0);
        approx(v.offset().1, 800.0 - 3000.0);
        assert!(v.offset() != start);
        let mut small = ViewportState::new();
        small.set_viewport_size(1000.0, 800.0);
        small.set_image(400, 300);
        small.fit();
        assert!(!small.pan_by(50.0, 50.0));
        approx(small.offset().0, 0.0);
    }

    #[test]
    fn resize_refits_in_fit_mode_and_preserves_center_in_free_mode() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(4000, 3000);
        v.fit();
        approx(v.zoom(), 0.25);
        v.set_viewport_size(500.0, 500.0);
        approx(v.zoom(), 0.125);
        assert_eq!(v.mode(), ViewMode::Fit);
        v.actual_size();
        let before_center = (
            (500.0 * 0.5 - v.offset().0) / v.zoom(),
            (500.0 * 0.5 - v.offset().1) / v.zoom(),
        );
        v.set_viewport_size(1000.0, 800.0);
        let after_center = (
            (1000.0 * 0.5 - v.offset().0) / v.zoom(),
            (800.0 * 0.5 - v.offset().1) / v.zoom(),
        );
        approx(before_center.0, after_center.0);
        approx(before_center.1, after_center.1);
        assert_eq!(v.zoom(), 1.0);
    }

    #[test]
    fn zero_or_nan_inputs_are_safe() {
        let mut v = ViewportState::new();
        v.set_viewport_size(0.0, f32::NAN);
        v.set_image(0, 0);
        assert!(!v.zoom_at(f32::NAN, 1.0, 1.0));
        assert!(!v.pan_by(f32::NAN, 1.0));
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(400, 300);
        assert!(!v.zoom_at(0.0, 500.0, 400.0));
        assert!(!v.zoom_at(1.0, f32::NAN, 400.0));
        approx(v.zoom(), 2.5);
    }

    #[test]
    fn zoom_fine_pct_steps_one_percent_keeps_anchor_and_clamps() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(1000, 800);
        v.actual_size();
        let (cx, cy) = (640.0, 300.0);
        let before = (
            (cx - v.offset().0) / v.zoom(),
            (cy - v.offset().1) / v.zoom(),
        );
        assert!(v.zoom_fine_pct(1, cx, cy));
        assert!((v.zoom() - 1.01).abs() < 1e-5);
        let after = (
            (cx - v.offset().0) / v.zoom(),
            (cy - v.offset().1) / v.zoom(),
        );
        approx(before.0, after.0);
        approx(before.1, after.1);
        assert!(v.zoom_fine_pct(-1, cx, cy));
        assert!((v.zoom() - 1.0).abs() < 1e-5);
        assert!(v.zoom_to(0.05, cx, cy));
        assert!(!v.zoom_fine_pct(-1, cx, cy));
        assert!(v.zoom_to(120.0, cx, cy));
        assert!(!v.zoom_fine_pct(1, cx, cy));
        assert_eq!(v.mode(), ViewMode::Free);
        assert!((v.zoom() - MAX_ZOOM).abs() < 1e-4);
    }

    #[test]
    fn fix_zoom_level_preserves_zoom_across_page_change_and_centers_new_image() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(4000, 3000);
        v.actual_size();
        assert!(v.zoom_to(2.0, 500.0, 400.0));
        approx(v.zoom(), 2.0);
        assert_eq!(v.mode(), ViewMode::Free);

        v.toggle_fix_zoom_level();
        assert!(v.zoom_lock().fix_zoom_level);
        v.reset_for_new_image(0, 0);
        approx(v.zoom(), 2.0);
        assert_eq!(v.mode(), ViewMode::Free);
        v.set_image(2000, 1600);
        approx(v.zoom(), 2.0);
        assert_eq!(v.mode(), ViewMode::Free);
        assert_eq!(v.fit_policy(), FitPolicy::Free);
        // 2000x1600 at 200% is 4000x3200, centered inside the 1000x800 viewport.
        approx(v.offset().0, -1500.0);
        approx(v.offset().1, -1200.0);

        // Turning the lock off restores the legacy fit-on-page-change behavior.
        v.toggle_fix_zoom_level();
        assert!(!v.zoom_lock().fix_zoom_level);
        v.reset_for_new_image(0, 0);
        v.set_image(2000, 1600);
        assert_eq!(v.mode(), ViewMode::Fit);
        approx(v.zoom(), 0.5);
        approx(v.offset().0, 0.0);
        approx(v.offset().1, 0.0);
    }

    #[test]
    fn fix_scroll_position_preserves_offset_and_clamps_to_new_image_bounds() {
        let mut v = ViewportState::new();
        v.set_viewport_size(1000.0, 800.0);
        v.set_image(4000, 3000);
        v.actual_size();
        v.set_zoom_lock(ZoomLockState {
            fix_zoom_level: true,
            fix_scroll_position: true,
        });
        assert!(v.zoom_lock().fix_scroll_position);
        // Zoom 2x inside a 2000x1600 page: display is 4000x3200, pan to (-1100, -800).
        v.reset_for_new_image(0, 0);
        v.set_image(2000, 1600);
        v.actual_size();
        v.toggle_fix_scroll_position();
        assert!(!v.zoom_lock().fix_scroll_position);
        v.toggle_fix_scroll_position();
        assert!(v.zoom_lock().fix_scroll_position);
        assert!(v.zoom_to(2.0, 500.0, 400.0));
        assert!(v.pan_by(400.0, 400.0));
        let saved = v.offset();
        approx(saved.0, -1100.0);
        approx(saved.1, -800.0);

        // Next page at 200% (2000x1600) keeps the saved offset inside legal bounds.
        v.reset_for_new_image(0, 0);
        v.set_image(2000, 1600);
        approx(v.zoom(), 2.0);
        approx(v.offset().0, -1100.0);
        approx(v.offset().1, -800.0);

        // Push to the far corner, then page to a smaller image: offset clamps to the new bounds.
        assert!(v.pan_by(-10_000.0, -10_000.0));
        approx(v.offset().0, -3000.0);
        approx(v.offset().1, -2400.0);
        v.reset_for_new_image(0, 0);
        v.set_image(1000, 800);
        approx(v.zoom(), 2.0);
        approx(v.offset().0, -1000.0);
        approx(v.offset().1, -800.0);
    }
}
