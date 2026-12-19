// SPDX-License-Identifier: GPL-3.0-only
//! Port traits defining seams between `rv-core` and external adapters.

use std::path::Path;

use crate::{AnimationFrame, DecodedImage, FormatKind, ImageError, ImageMetadata};

/// Object-safe image decoding seam implemented by pixel-pipeline backends (e.g. `rv-image`)
/// or deterministic test doubles.
pub trait ImageDecoder: Send + Sync {
    /// Decode a supported image file from disk.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Io`] on read failures, [`ImageError::Unsupported`] for
    /// unsupported extensions, [`ImageError::TooLarge`] if resource limits are exceeded,
    /// and [`ImageError::Decode`] for corrupt or mismatched data.
    fn decode_path(&self, path: &Path) -> Result<DecodedImage, ImageError>;

    /// Decode an image from an in-memory byte slice, optionally validating against `declared`.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Unsupported`] when `declared` is `None` and the signature is
    /// unrecognized, [`ImageError::TooLarge`] on limit violations, and [`ImageError::Decode`]
    /// on corrupt or mismatched content.
    fn decode_bytes(
        &self,
        bytes: &[u8],
        declared: Option<FormatKind>,
    ) -> Result<DecodedImage, ImageError>;
}

/// Object-safe metadata/EXIF extraction seam decoupled from full pixel decoding.
pub trait MetadataExtractor: Send + Sync {
    /// Extract file and EXIF metadata from `path`.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Io`] if the file cannot be stat'd or opened, or
    /// [`ImageError::Decode`] / [`ImageError::Unsupported`] if header parsing fails irreparably.
    fn extract(&self, path: &Path) -> Result<ImageMetadata, ImageError>;
}

/// Object-safe source of comparable capture timestamps for date-taken sorting.
pub trait DateTakenProvider: std::fmt::Debug + Send + Sync {
    /// Return the capture time of `path` in Unix seconds, or `None` when unavailable.
    fn taken_key(&self, path: &Path) -> Option<i64>;
}

/// Object-safe streaming decoder for animated images (GIF, animated WebP).
pub trait AnimatedImageStream: Send {
    /// Best-effort hint of total frame count, if known up front.
    fn frame_count_hint(&self) -> Option<usize>;

    /// Loop count where `None` indicates infinite looping and `Some(n)` finite repeats.
    fn loop_count(&self) -> Option<u32>;

    /// Decode and return the next composited frame, or `Ok(None)` at stream end.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::TooLarge`] if frame limits are exceeded or
    /// [`ImageError::Decode`] on corrupt stream data.
    fn next_frame(&mut self) -> Result<Option<AnimationFrame>, ImageError>;

    /// Rewind the animation stream back to frame 0.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError`] if resetting the underlying stream fails.
    fn reset(&mut self) -> Result<(), ImageError>;
}

/// Object-safe factory seam for opening an animated image as a streaming decoder.
pub trait AnimationOpener: Send + Sync {
    /// Open `path` as an animation stream, returning `Ok(None)` for static images.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Io`] on read failures, [`ImageError::Unsupported`] for
    /// unsupported formats, or [`ImageError::Decode`] / [`ImageError::TooLarge`] on bad inputs.
    fn open_animation(
        &self,
        path: &Path,
    ) -> Result<Option<Box<dyn AnimatedImageStream>>, ImageError>;
}
