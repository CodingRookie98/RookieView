// SPDX-License-Identifier: GPL-3.0-only
//! Directory image collection and document navigation state.
//!
//! This module is UI-independent: it reads one directory layer and keeps the ordered image
//! paths plus the current position.

use std::borrow::Cow;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::ports::DateTakenProvider;
use crate::reading::{SortEntry, SortOrder, compare_sort_entries};
use crate::settings::NavBoundaryPolicy;
use crate::{FormatKind, ImageError};

pub use crate::natural_sort::natural_cmp;

/// Result of a bounded or wrapping navigation step inside [`DocumentList`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavOutcome {
    /// Successfully moved to the returned image path.
    Moved(PathBuf),
    /// Hit the beginning of the list under [`NavBoundaryPolicy::StopWithHint`].
    HitFirst,
    /// Hit the end of the list under [`NavBoundaryPolicy::StopWithHint`].
    HitLast,
    /// The document list is empty.
    Empty,
}

/// Collect supported image files directly inside `dir`.
///
/// Only immediate children are inspected. Non-files (including directories whose names end in
/// an image extension) and files whose extensions are not recognized by
/// [`FormatKind::from_path`] are skipped. Results are sorted with [`natural_cmp`] on the file
/// name, with the full path as a final deterministic tie-break.
///
/// # Errors
///
/// Returns [`ImageError::Io`] if `dir` cannot be read or an entry cannot be inspected.
pub fn collect_images(dir: &Path) -> Result<Vec<PathBuf>, ImageError> {
    let mut images = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        if FormatKind::from_path(&path).is_none() {
            continue;
        }
        images.push(path);
    }

    images.sort_by(|left, right| {
        let left_name = left
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let right_name = right
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        natural_cmp(&left_name, &right_name).then_with(|| left.cmp(right))
    });

    Ok(images)
}

/// Ordered image files from one directory and the current position in that list.
///
/// A non-empty list always has a current index. Navigation wraps around; an empty list has no
/// current file, and all navigation methods return `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentList {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) current: Option<usize>,
}

impl DocumentList {
    /// Build a list directly from an ordered slice of paths in memory (zero disk I/O).
    ///
    /// When `files` is empty, `current` is `None`. Otherwise, an out-of-range or `None`
    /// selection falls back to `Some(0)`.
    pub fn from_paths(files: Vec<PathBuf>, current: Option<usize>) -> Self {
        let current = if files.is_empty() {
            None
        } else {
            Some(current.filter(|&index| index < files.len()).unwrap_or(0))
        };
        Self { files, current }
    }

    /// Build a list from the parent directory of `path` and select `path`.
    ///
    /// The file name is matched against the collected image files in its parent directory.
    /// An empty parent (for example `image.png`) is treated as the current directory.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Unsupported`] when `path` has an unsupported extension (checked
    /// before reading the directory), and [`ImageError::Io`] when the parent directory cannot
    /// be read or `path` is not a collected image file in that directory.
    pub fn from_file(path: &Path) -> Result<Self, ImageError> {
        if FormatKind::from_path(path).is_none() {
            return Err(ImageError::Unsupported(format!(
                "unsupported file extension: {}",
                path.display()
            )));
        }

        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let files = collect_images(parent)?;
        let name = path.file_name().ok_or_else(|| {
            ImageError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("file has no name: {}", path.display()),
            ))
        })?;
        let current = files
            .iter()
            .position(|candidate| candidate.file_name() == Some(name))
            .ok_or_else(|| {
                ImageError::Io(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("image not found in directory: {}", path.display()),
                ))
            })?;

        Ok(Self::from_paths(files, Some(current)))
    }

    /// Build a list from the image files directly inside `dir`.
    ///
    /// The first file is selected when the directory contains images; an empty directory
    /// produces an empty list.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError::Io`] when `dir` cannot be read or an entry cannot be inspected.
    pub fn from_dir(dir: &Path) -> Result<Self, ImageError> {
        let files = collect_images(dir)?;
        Ok(Self::from_paths(files, None))
    }

    /// Return all collected image paths in natural order.
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// Return the number of images in the list.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Return `true` when the list contains no images.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Return the zero-based index of the current image, or `None` for an empty list.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// Return the current image path, or `None` for an empty list.
    pub fn current(&self) -> Option<&Path> {
        let index = self.current?;
        self.files.get(index).map(PathBuf::as_path)
    }

    /// Move to the next image, wrapping from the last image to the first.
    ///
    /// Returns the new current path, or `None` if the list is empty.
    #[expect(
        clippy::should_implement_trait,
        reason = "wrapping navigation returns a borrowed &Path and does not match Iterator::next semantics"
    )]
    pub fn next(&mut self) -> Option<&Path> {
        self.step(1)
    }

    /// Move to the previous image, wrapping from the first image to the last.
    ///
    /// Returns the new current path, or `None` if the list is empty.
    pub fn prev(&mut self) -> Option<&Path> {
        self.step(-1)
    }

    /// Select the first image and return it, or `None` if the list is empty.
    pub fn first(&mut self) -> Option<&Path> {
        self.jump(0)
    }

    /// Select the last image and return it, or `None` if the list is empty.
    pub fn last(&mut self) -> Option<&Path> {
        let index = self.files.len().checked_sub(1)?;
        self.jump(index)
    }

    /// Move by `delta` images with modulo wrapping (positive forward, negative backward).
    ///
    /// For example, `step(10)` moves ten positions forward and `step(-10)` ten positions
    /// backward; values larger than the list length wrap. Returns the new current path, or
    /// `None` if the list is empty.
    pub fn step(&mut self, delta: isize) -> Option<&Path> {
        let len = self.files.len();
        if len == 0 {
            return None;
        }
        let len = len as i128;
        let current = self.current.unwrap_or(0) as i128;
        let index = (current + delta as i128).rem_euclid(len) as usize;
        self.current = Some(index);
        self.current()
    }

    /// Select the image at `index`.
    ///
    /// An out-of-range index returns `None` and leaves the current selection unchanged.
    /// Returns the selected path on success; an empty list always returns `None`.
    pub fn jump(&mut self, index: usize) -> Option<&Path> {
        if index >= self.files.len() {
            return None;
        }
        self.current = Some(index);
        self.current()
    }

    /// Return the current image's file name without formatting decorations.
    pub fn file_name(&self) -> Option<Cow<'_, str>> {
        let path = self.current()?;
        Some(path.file_name()?.to_string_lossy())
    }

    /// Return the parent folder name of the current image, if available.
    pub fn folder_name(&self) -> Option<Cow<'_, str>> {
        let path = self.current()?;
        let parent = path.parent()?;
        let name = parent.file_name()?;
        Some(name.to_string_lossy())
    }

    /// Return the 1-based `(index, total)` position in the list, or `None` if empty.
    pub fn position(&self) -> Option<(usize, usize)> {
        let index = self.current?;
        if self.files.is_empty() {
            return None;
        }
        Some((index + 1, self.files.len()))
    }

    /// Move to the next image according to `policy`.
    pub fn next_with(&mut self, policy: NavBoundaryPolicy) -> NavOutcome {
        self.step_with(1, policy)
    }

    /// Move to the previous image according to `policy`.
    pub fn prev_with(&mut self, policy: NavBoundaryPolicy) -> NavOutcome {
        self.step_with(-1, policy)
    }

    /// Move by `delta` images according to `policy`.
    pub fn step_with(&mut self, delta: isize, policy: NavBoundaryPolicy) -> NavOutcome {
        let Some(current) = self.current else {
            return NavOutcome::Empty;
        };
        let len = self.files.len();
        if len == 0 {
            return NavOutcome::Empty;
        }
        match policy {
            NavBoundaryPolicy::Wrap => {
                let index = (current as i128 + delta as i128).rem_euclid(len as i128) as usize;
                self.current = Some(index);
                NavOutcome::Moved(self.files[index].clone())
            }
            NavBoundaryPolicy::StopWithHint => {
                let target = current as i128 + delta as i128;
                if target < 0 {
                    if current == 0 {
                        return NavOutcome::HitFirst;
                    }
                    self.current = Some(0);
                    return NavOutcome::Moved(self.files[0].clone());
                }
                if target >= len as i128 {
                    let last = len - 1;
                    if current == last {
                        return NavOutcome::HitLast;
                    }
                    self.current = Some(last);
                    return NavOutcome::Moved(self.files[last].clone());
                }
                let index = target as usize;
                self.current = Some(index);
                NavOutcome::Moved(self.files[index].clone())
            }
        }
    }

    /// Re-sort the list deterministically by `order`, preserving the current image selection.
    pub fn sort_by(&mut self, order: SortOrder) {
        self.sort_by_with_provider(order, None);
    }

    /// Re-sort by `order`, using `provider` for `Taken*` keys, preserving the current image.
    pub fn sort_by_with_provider(
        &mut self,
        order: SortOrder,
        provider: Option<&dyn DateTakenProvider>,
    ) {
        if self.files.len() <= 1 {
            return;
        }
        let selected_path = self.current.and_then(|idx| self.files.get(idx).cloned());

        let mut entries: Vec<SortEntry> = self
            .files
            .drain(..)
            .map(|path| SortEntry::load(path, order, provider))
            .collect();

        entries.sort_by(|left, right| compare_sort_entries(left, right, order));
        self.files = entries.into_iter().map(|entry| entry.path).collect();

        self.current = selected_path
            .and_then(|path| self.files.iter().position(|candidate| candidate == &path))
            .or_else(|| (!self.files.is_empty()).then_some(0));
    }

    /// Return up to `2 * radius` neighboring paths ordered by `+1, -1, +2, -2, ...` priority.
    pub fn neighbor_paths(&self, radius: usize) -> Vec<PathBuf> {
        let Some(cur) = self.current else {
            return Vec::new();
        };
        let len = self.files.len();
        if len == 0 || radius == 0 {
            return Vec::new();
        }
        let mut neighbors = Vec::with_capacity(radius.saturating_mul(2));
        for offset in 1..=radius {
            if let Some(next_idx) = cur.checked_add(offset)
                && next_idx < len
            {
                neighbors.push(self.files[next_idx].clone());
            }
            if let Some(prev_idx) = cur.checked_sub(offset) {
                neighbors.push(self.files[prev_idx].clone());
            }
        }
        neighbors
    }
}
