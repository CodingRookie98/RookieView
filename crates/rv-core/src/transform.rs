// SPDX-License-Identifier: GPL-3.0-only
//! Pure image geometric transform state: quarter-turn clockwise rotation and horizontal/vertical flips.
//!
//! Transform order is fixed as **flip first, then rotate**: horizontal and vertical flips
//! apply in source-image coordinates (commutative), followed by clockwise rotation of
//! `rotation()` degrees.

/// Pure geometric transform state (zero pixel buffers, zero UI dependencies).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageTransform {
    rotation: u16,
    flip_horizontal: bool,
    flip_vertical: bool,
}

impl Default for ImageTransform {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageTransform {
    /// Create the identity transform: 0° rotation, no flips.
    pub fn new() -> Self {
        Self {
            rotation: 0,
            flip_horizontal: false,
            flip_vertical: false,
        }
    }

    /// Current clockwise rotation in degrees (`0`, `90`, `180`, or `270`).
    pub fn rotation(&self) -> u16 {
        self.rotation
    }

    /// Whether horizontal flip (mirror across the vertical axis) is active.
    pub fn is_flip_horizontal(&self) -> bool {
        self.flip_horizontal
    }

    /// Whether vertical flip (mirror across the horizontal axis) is active.
    pub fn is_flip_vertical(&self) -> bool {
        self.flip_vertical
    }

    /// Rotate 90° clockwise.
    pub fn rotate_cw(&mut self) -> &mut Self {
        self.rotation = (self.rotation + 90) % 360;
        self
    }

    /// Rotate 90° counter-clockwise.
    pub fn rotate_ccw(&mut self) -> &mut Self {
        self.rotation = (self.rotation + 270) % 360;
        self
    }

    /// Toggle horizontal flip.
    pub fn flip_horizontal(&mut self) -> &mut Self {
        self.flip_horizontal = !self.flip_horizontal;
        self
    }

    /// Toggle vertical flip.
    pub fn flip_vertical(&mut self) -> &mut Self {
        self.flip_vertical = !self.flip_vertical;
        self
    }

    /// Reset to the identity transform.
    pub fn reset(&mut self) -> &mut Self {
        *self = Self::new();
        self
    }

    /// Whether the effective pixel mapping is the identity transform.
    pub fn is_identity(&self) -> bool {
        match (self.flip_horizontal, self.flip_vertical) {
            (false, false) => self.rotation == 0,
            (true, true) => self.rotation == 180,
            _ => false,
        }
    }

    /// Output dimensions after applying this transform (`90°`/`270°` swap width and height).
    pub fn size_after(&self, width: u32, height: u32) -> (u32, u32) {
        if matches!(self.rotation, 90 | 270) {
            (height, width)
        } else {
            (width, height)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_and_default_are_identity_and_reset_restores_it() {
        let mut transform = ImageTransform::new();
        assert_eq!(transform, ImageTransform::default());
        assert_eq!(transform.rotation(), 0);
        assert!(!transform.is_flip_horizontal());
        assert!(!transform.is_flip_vertical());
        assert!(transform.is_identity());

        transform.rotate_cw().flip_horizontal().flip_vertical();
        assert!(!transform.is_identity());

        transform.reset();
        assert_eq!(transform, ImageTransform::new());
        assert!(transform.is_identity());
    }

    #[test]
    fn four_clockwise_rotations_restore_identity() {
        let mut transform = ImageTransform::new();
        for _ in 0..4 {
            transform.rotate_cw();
        }
        assert!(transform.is_identity());
        assert_eq!(transform, ImageTransform::new());

        transform.flip_horizontal();
        let flipped = transform;
        for _ in 0..4 {
            transform.rotate_cw();
        }
        assert_eq!(transform, flipped);

        transform.rotate_ccw();
        assert_eq!(transform.rotation(), 270);
        assert_eq!(transform.rotate_cw().rotation(), 0);
    }

    #[test]
    fn rotation_swaps_dimensions_for_quarter_turns() {
        let mut transform = ImageTransform::new();
        assert_eq!(transform.size_after(3, 2), (3, 2));
        transform.rotate_cw();
        assert_eq!(transform.rotation(), 90);
        assert_eq!(transform.size_after(3, 2), (2, 3));
        transform.rotate_cw();
        assert_eq!(transform.rotation(), 180);
        assert_eq!(transform.size_after(3, 2), (3, 2));
        transform.rotate_cw();
        assert_eq!(transform.rotation(), 270);
        assert_eq!(transform.size_after(3, 2), (2, 3));
        transform.rotate_cw();
        assert_eq!(transform.rotation(), 0);
        assert_eq!(transform.size_after(3, 2), (3, 2));

        transform.flip_horizontal();
        transform.flip_vertical();
        assert_eq!(transform.size_after(3, 2), (3, 2));
        transform.rotate_cw();
        assert_eq!(transform.size_after(3, 2), (2, 3));
    }

    #[test]
    fn double_flip_plus_half_turn_is_identity() {
        let mut transform = ImageTransform::new();
        transform.flip_horizontal().flip_vertical();
        transform.rotate_cw().rotate_cw();
        assert_eq!(transform.rotation(), 180);
        assert!(transform.is_flip_horizontal());
        assert!(transform.is_flip_vertical());
        assert!(transform.is_identity());
    }
}
