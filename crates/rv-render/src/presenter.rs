// SPDX-License-Identifier: GPL-3.0-only

//! Presentation seam (`ViewportPresenter`) decoupling tile rendering from window presentation.
//!
//! `v0.1.0` uses [`OffscreenViewportPresenter`] for GPUI `RenderImage` composition while
//! `v0.3.0` can plug in a native HDR10 swapchain presenter without altering tile planning or WGSL.

use rv_core::ImageError;

use crate::effects::RenderEffects;
use crate::validate_target_dimensions;
use crate::wgpu_engine::{RenderScene, RenderedFrame, ViewportRenderSession};

/// Seam abstracting frame rendering and presentation so `v0.1.0` composes offscreen BGRA8 frames
/// via GPUI while `v0.3.0` can plug in a native HDR10 swapchain presenter without altering tile
/// planning or WGSL shaders.
pub trait ViewportPresenter: Send {
    /// Render `scene` into a frame representation.
    fn render_frame(&mut self, scene: &RenderScene<'_>) -> Result<RenderedFrame, ImageError>;

    /// Present a previously rendered frame to the target surface/window.
    fn present(&mut self, frame: &RenderedFrame) -> Result<(), ImageError>;
}

/// Default offscreen presenter backing `v0.1.0` GPUI readback composition.
pub struct OffscreenViewportPresenter {
    session: ViewportRenderSession,
    last_frame: Option<RenderedFrame>,
}

impl OffscreenViewportPresenter {
    /// Wrap a [`ViewportRenderSession`] in a [`ViewportPresenter`] implementation.
    #[must_use]
    pub fn new(session: ViewportRenderSession) -> Self {
        Self {
            session,
            last_frame: None,
        }
    }

    /// Borrow the inner render session.
    #[must_use]
    pub fn session(&self) -> &ViewportRenderSession {
        &self.session
    }

    /// Mutably borrow the inner render session.
    pub fn session_mut(&mut self) -> &mut ViewportRenderSession {
        &mut self.session
    }

    /// Inspect the most recently presented frame.
    #[must_use]
    pub fn last_frame(&self) -> Option<&RenderedFrame> {
        self.last_frame.as_ref()
    }

    /// Render with explicit linear-light filters, adjustments, tone mapping and output seam.
    pub fn render_frame_with_effects(
        &mut self,
        scene: &RenderScene<'_>,
        effects: &RenderEffects,
    ) -> Result<RenderedFrame, ImageError> {
        self.session.render_frame_with_effects(scene, effects)
    }
}

impl ViewportPresenter for OffscreenViewportPresenter {
    fn render_frame(&mut self, scene: &RenderScene<'_>) -> Result<RenderedFrame, ImageError> {
        self.session.render_frame(scene)
    }

    fn present(&mut self, frame: &RenderedFrame) -> Result<(), ImageError> {
        validate_target_dimensions(frame.width, frame.height)?;
        let expected_bytes = (frame.width as usize)
            .saturating_mul(frame.height as usize)
            .saturating_mul(4);
        if frame.bgra8.len() != expected_bytes {
            return Err(ImageError::Decode(format!(
                "presented frame buffer length {} does not match {}x{} BGRA8 ({expected_bytes})",
                frame.bgra8.len(),
                frame.width,
                frame.height
            )));
        }
        self.last_frame = Some(frame.clone());
        Ok(())
    }
}
