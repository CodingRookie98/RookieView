// SPDX-License-Identifier: GPL-3.0-only
//! Directory image collection and document navigation state.
//!
//! This module is UI-independent: it reads one directory layer and keeps the ordered image
//! paths plus the current position.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fs;
use std::io;
use std::iter::Peekable;
use std::path::{Path, PathBuf};
use std::str::Chars;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::reading::{ReadingMode, SortOrder};
use crate::settings::NavBoundaryPolicy;
use crate::{FormatKind, ImageError};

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

/// Compare two strings naturally.
///
/// Consecutive ASCII digits are compared by numeric value (`img2` sorts before `img10`),
/// ignoring leading zeros for the numeric comparison. Other characters are compared
/// case-insensitively, one character at a time. When both keys are equal, the original
/// strings are compared lexicographically as a deterministic tie-break (`A` sorts before `a`,
/// and `img02` before `img2`).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }

    let a_lower = a.to_lowercase();
    let b_lower = b.to_lowercase();
    let mut a_chars = a_lower.chars().peekable();
    let mut b_chars = b_lower.chars().peekable();

    loop {
        match (a_chars.peek().copied(), b_chars.peek().copied()) {
            (Some(a_char), Some(b_char)) if a_char.is_ascii_digit() && b_char.is_ascii_digit() => {
                let a_run = take_digit_run(&mut a_chars);
                let b_run = take_digit_run(&mut b_chars);
                let ordering = compare_digit_runs(&a_run, &b_run);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (Some(a_char), Some(b_char)) => {
                if a_char != b_char {
                    return a_char.cmp(&b_char);
                }
                a_chars.next();
                b_chars.next();
            }
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

fn take_digit_run(chars: &mut Peekable<Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(&ch) = chars.peek() {
        if !ch.is_ascii_digit() {
            break;
        }
        digits.push(ch);
        chars.next();
    }
    digits
}

fn compare_digit_runs(a: &str, b: &str) -> Ordering {
    let a_significant = a.trim_start_matches('0');
    let b_significant = b.trim_start_matches('0');
    a_significant
        .len()
        .cmp(&b_significant.len())
        .then_with(|| a_significant.cmp(b_significant))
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
    files: Vec<PathBuf>,
    current: Option<usize>,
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

    /// Return the primary page index for `mode` (matching [`Self::spread_reading_indices`]).
    pub fn primary_index(&self, mode: ReadingMode) -> Option<usize> {
        self.spread_reading_indices(mode).map(|(first, _)| first)
    }

    /// Return the primary page path for `mode` (matching [`Self::spread_reading_indices`]).
    pub fn primary_path(&self, mode: ReadingMode) -> Option<&Path> {
        let idx = self.primary_index(mode)?;
        self.files.get(idx).map(PathBuf::as_path)
    }

    /// Return the primary page file name for `mode` (matching [`Self::spread_reading_indices`]).
    pub fn primary_file_name(&self, mode: ReadingMode) -> Option<Cow<'_, str>> {
        let path = self.primary_path(mode)?;
        Some(path.file_name()?.to_string_lossy())
    }

    /// Return the parent folder name of the current image, if available.
    pub fn folder_name(&self) -> Option<Cow<'_, str>> {
        let path = self.current()?;
        let parent = path.parent()?;
        let name = parent.file_name()?;
        Some(name.to_string_lossy())
    }

    /// Return the secondary spread page file name for `mode`, if a second page is active.
    pub fn secondary_file_name(&self, mode: ReadingMode) -> Option<Cow<'_, str>> {
        let cur = self.current?;
        let (_, _, _, second_idx) = spread_group_info(self.files.len(), cur, mode);
        let path = self.files.get(second_idx?)?;
        Some(path.file_name()?.to_string_lossy())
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
        if self.files.len() <= 1 {
            return;
        }
        let selected_path = self.current.and_then(|idx| self.files.get(idx).cloned());
        let needs_metadata = matches!(
            order,
            SortOrder::ModifiedAsc
                | SortOrder::ModifiedDesc
                | SortOrder::SizeAsc
                | SortOrder::SizeDesc
        );

        let mut entries: Vec<(PathBuf, u64, SystemTime)> = self
            .files
            .drain(..)
            .map(|path| {
                let (size, modified) = if needs_metadata {
                    read_sort_metadata(&path)
                } else {
                    (0, UNIX_EPOCH)
                };
                (path, size, modified)
            })
            .collect();

        entries.sort_by(|left, right| compare_sort_entries(left, right, order));
        self.files = entries.into_iter().map(|(path, _, _)| path).collect();

        self.current = selected_path
            .and_then(|path| self.files.iter().position(|candidate| candidate == &path))
            .or_else(|| (!self.files.is_empty()).then_some(0));
    }

    /// Compute the visual `(left_index, Option<right_index>)` spread indices for the current page.
    pub fn spread_indices(&self, mode: ReadingMode) -> Option<(usize, Option<usize>)> {
        let (first, second) = self.spread_reading_indices(mode)?;
        match mode {
            ReadingMode::Single | ReadingMode::DualLtr { .. } => Some((first, second)),
            ReadingMode::DualRtl { .. } => match second {
                Some(right) => Some((right, Some(first))),
                None => Some((first, None)),
            },
        }
    }

    /// Compute the reading-order `(primary_index, Option<secondary_index>)` spread indices.
    pub fn spread_reading_indices(&self, mode: ReadingMode) -> Option<(usize, Option<usize>)> {
        let cur = self.current?;
        let len = self.files.len();
        if len == 0 || cur >= len {
            return None;
        }
        let (_, _, first, second) = spread_group_info(len, cur, mode);
        Some((first, second))
    }

    /// Return the zero-based spread group index for `mode`, or `None` if empty.
    pub fn spread_group_index(&self, mode: ReadingMode) -> Option<usize> {
        let cur = self.current?;
        let len = self.files.len();
        if len == 0 || cur >= len {
            return None;
        }
        let (group_idx, _, _, _) = spread_group_info(len, cur, mode);
        Some(group_idx)
    }

    /// Return the total number of spread groups for `mode` (`0` if empty).
    pub fn spread_group_count(&self, mode: ReadingMode) -> usize {
        let len = self.files.len();
        if len == 0 {
            return 0;
        }
        let (_, total_groups, _, _) = spread_group_info(len, 0, mode);
        total_groups
    }

    /// Return the 1-based `(spread_group, total_spread_groups)` position for `mode`.
    pub fn spread_position(&self, mode: ReadingMode) -> Option<(usize, usize)> {
        let group_idx = self.spread_group_index(mode)?;
        let total_groups = self.spread_group_count(mode);
        Some((group_idx + 1, total_groups))
    }

    /// Step by `delta` spreads in `mode` respecting `policy`.
    pub fn step_spread_with(
        &mut self,
        delta: isize,
        mode: ReadingMode,
        policy: NavBoundaryPolicy,
    ) -> NavOutcome {
        if matches!(mode, ReadingMode::Single) {
            return self.step_with(delta, policy);
        }
        let Some(cur) = self.current else {
            return NavOutcome::Empty;
        };
        let len = self.files.len();
        if len == 0 {
            return NavOutcome::Empty;
        }
        let cover_separate = matches!(
            mode,
            ReadingMode::DualLtr {
                cover_separate: true
            } | ReadingMode::DualRtl {
                cover_separate: true
            }
        );
        let (group_idx, total_groups, _, _) = spread_group_info(len, cur, mode);
        let next_group = match policy {
            NavBoundaryPolicy::Wrap => {
                (group_idx as i128 + delta as i128).rem_euclid(total_groups as i128) as usize
            }
            NavBoundaryPolicy::StopWithHint => {
                let target = group_idx as i128 + delta as i128;
                if target < 0 {
                    if group_idx == 0 {
                        return NavOutcome::HitFirst;
                    }
                    0
                } else if target >= total_groups as i128 {
                    let last = total_groups - 1;
                    if group_idx == last {
                        return NavOutcome::HitLast;
                    }
                    last
                } else {
                    target as usize
                }
            }
        };
        let target_idx = spread_group_start(next_group, cover_separate);
        self.current = Some(target_idx);
        NavOutcome::Moved(self.files[target_idx].clone())
    }

    /// Jump to the last spread group under `mode` and return its canonical index path.
    pub fn last_in_mode(&mut self, mode: ReadingMode) -> Option<&Path> {
        let len = self.files.len();
        if len == 0 {
            return None;
        }
        let cover_separate = matches!(
            mode,
            ReadingMode::DualLtr {
                cover_separate: true
            } | ReadingMode::DualRtl {
                cover_separate: true
            }
        );
        let (_, total_groups, _, _) = spread_group_info(len, len - 1, mode);
        let target_idx = match mode {
            ReadingMode::Single => len - 1,
            ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. } => {
                spread_group_start(total_groups - 1, cover_separate)
            }
        };
        self.jump(target_idx)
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

fn spread_group_start(group_idx: usize, cover_separate: bool) -> usize {
    if cover_separate {
        if group_idx == 0 {
            0
        } else {
            1 + (group_idx - 1) * 2
        }
    } else {
        group_idx * 2
    }
}

fn spread_group_info(
    len: usize,
    cur: usize,
    mode: ReadingMode,
) -> (usize, usize, usize, Option<usize>) {
    match mode {
        ReadingMode::Single => (cur, len, cur, None),
        ReadingMode::DualLtr { cover_separate } | ReadingMode::DualRtl { cover_separate } => {
            if cover_separate {
                let total_groups = 1 + len.saturating_sub(1).div_ceil(2);
                if cur == 0 {
                    (0, total_groups, 0, None)
                } else {
                    let pair = (cur - 1) / 2;
                    let first = 1 + pair * 2;
                    let second = (first + 1 < len).then_some(first + 1);
                    (1 + pair, total_groups, first, second)
                }
            } else {
                let total_groups = len.div_ceil(2);
                let pair = cur / 2;
                let first = pair * 2;
                let second = (first + 1 < len).then_some(first + 1);
                (pair, total_groups, first, second)
            }
        }
    }
}

fn read_sort_metadata(path: &Path) -> (u64, SystemTime) {
    match fs::metadata(path) {
        Ok(meta) => (meta.len(), meta.modified().unwrap_or(UNIX_EPOCH)),
        Err(_) => (0, UNIX_EPOCH),
    }
}

fn compare_path_names(left: &Path, right: &Path) -> Ordering {
    let left_name = left
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let right_name = right
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    natural_cmp(&left_name, &right_name).then_with(|| left.cmp(right))
}

fn lower_extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn compare_sort_entries(
    left: &(PathBuf, u64, SystemTime),
    right: &(PathBuf, u64, SystemTime),
    order: SortOrder,
) -> Ordering {
    match order {
        SortOrder::NameAsc => compare_path_names(&left.0, &right.0),
        SortOrder::NameDesc => compare_path_names(&right.0, &left.0),
        SortOrder::ModifiedAsc => left
            .2
            .cmp(&right.2)
            .then_with(|| compare_path_names(&left.0, &right.0)),
        SortOrder::ModifiedDesc => right
            .2
            .cmp(&left.2)
            .then_with(|| compare_path_names(&left.0, &right.0)),
        SortOrder::SizeAsc => left
            .1
            .cmp(&right.1)
            .then_with(|| compare_path_names(&left.0, &right.0)),
        SortOrder::SizeDesc => right
            .1
            .cmp(&left.1)
            .then_with(|| compare_path_names(&left.0, &right.0)),
        SortOrder::TypeAsc => lower_extension(&left.0)
            .cmp(&lower_extension(&right.0))
            .then_with(|| compare_path_names(&left.0, &right.0)),
        SortOrder::TypeDesc => lower_extension(&right.0)
            .cmp(&lower_extension(&left.0))
            .then_with(|| compare_path_names(&left.0, &right.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::{DocumentList, collect_images, natural_cmp};
    use crate::ImageError;
    use std::cmp::Ordering;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_TEMP_ID.fetch_add(1, AtomicOrdering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock should be after the Unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "rookieview-rv-core-{label}-{}-{id}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create unique temporary directory");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_file(dir: &Path, name: &str) {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create fixture parent directory");
        }
        fs::write(path, b"fixture").expect("write fixture file");
    }

    fn make_twelve_images(label: &str) -> TempDir {
        let dir = TempDir::new(label);
        for index in 1..=12 {
            write_file(dir.path(), &format!("img{index}.png"));
        }
        dir
    }

    #[test]
    fn natural_cmp_orders_digit_runs_numerically() {
        assert_eq!(natural_cmp("img2", "img10"), Ordering::Less);
        assert_eq!(natural_cmp("img10", "img2"), Ordering::Greater);
        assert_eq!(natural_cmp("img2", "img2"), Ordering::Equal);
        assert_eq!(natural_cmp("a1b2", "a1b10"), Ordering::Less);
        assert_eq!(natural_cmp("a1b10", "a1b2"), Ordering::Greater);
        assert_eq!(natural_cmp("img2.png", "img10.png"), Ordering::Less);
        assert_eq!(
            natural_cmp("n99999999999999999999", "n100000000000000000000"),
            Ordering::Less
        );
    }

    #[test]
    fn natural_cmp_is_case_insensitive_with_stable_tie_break() {
        assert_eq!(natural_cmp("IMG2", "img10"), Ordering::Less);
        assert_eq!(natural_cmp("Photo.PNG", "photo.jpg"), Ordering::Greater);
        assert_eq!(natural_cmp("IMG", "img"), Ordering::Less);
        assert_eq!(natural_cmp("img", "IMG"), Ordering::Greater);
        assert_eq!(
            natural_cmp("img", "IMG").reverse(),
            natural_cmp("IMG", "img")
        );
        assert_eq!(natural_cmp("a-2", "a_2"), Ordering::Less);
    }

    #[test]
    fn natural_cmp_handles_leading_zeros_deterministically() {
        assert_eq!(natural_cmp("img02", "img2"), Ordering::Less);
        assert_eq!(natural_cmp("img2", "img02"), Ordering::Greater);
        assert_eq!(natural_cmp("img002", "img02"), Ordering::Less);
        assert_eq!(natural_cmp("img02", "img002"), Ordering::Greater);
        assert_eq!(natural_cmp("img02", "img10"), Ordering::Less);
        assert_eq!(natural_cmp("a001b", "a1a"), Ordering::Greater);
    }

    #[test]
    fn collect_images_filters_sorts_and_does_not_recurse() {
        let dir = TempDir::new("collect");
        for name in [
            "img10.PNG",
            "img2.png",
            "a1b10.jpg",
            "a1b2.jpeg",
            "IMG1.gif",
            "z.webp",
            "note.txt",
            "no_extension",
        ] {
            write_file(dir.path(), name);
        }
        write_file(dir.path(), "sub/nested.png");
        write_file(dir.path(), "folder.png/nested.png");

        let images = collect_images(dir.path()).expect("collect images");
        let expected: Vec<PathBuf> = [
            "a1b2.jpeg",
            "a1b10.jpg",
            "IMG1.gif",
            "img2.png",
            "img10.PNG",
            "z.webp",
        ]
        .into_iter()
        .map(|name| dir.path().join(name))
        .collect();
        assert_eq!(images, expected);
    }

    #[test]
    fn collect_images_maps_read_failures_to_io() {
        let dir = TempDir::new("collect-io");
        let missing = dir.path().join("missing");
        assert!(matches!(collect_images(&missing), Err(ImageError::Io(_))));

        write_file(dir.path(), "plain.txt");
        let file = dir.path().join("plain.txt");
        assert!(matches!(collect_images(&file), Err(ImageError::Io(_))));
    }

    #[test]
    fn from_file_selects_current_image_and_formats_title() {
        let dir = TempDir::new("from-file");
        let path = |name: &str| dir.path().join(name);
        for name in ["img1.png", "img2.png", "img10.png", "note.txt"] {
            write_file(dir.path(), name);
        }

        let mut list =
            DocumentList::from_file(&path("img2.png")).expect("open image in parent directory");
        assert_eq!(list.len(), 3);
        assert!(!list.is_empty());
        assert_eq!(list.current_index(), Some(1));
        assert_eq!(
            list.current().map(Path::to_path_buf),
            Some(path("img2.png"))
        );
        assert_eq!(list.file_name().as_deref(), Some("img2.png"));
        assert_eq!(list.position(), Some((2, 3)));
        let expected = vec![path("img1.png"), path("img2.png"), path("img10.png")];
        assert_eq!(list.files(), expected.as_slice());
        assert_eq!(list.next().map(Path::to_path_buf), Some(path("img10.png")));
        assert_eq!(list.prev().map(Path::to_path_buf), Some(path("img2.png")));
    }

    #[test]
    fn from_file_reports_unsupported_and_io_errors() {
        let dir = TempDir::new("from-file-errors");
        write_file(dir.path(), "note.txt");
        let path = |name: &str| dir.path().join(name);

        assert!(matches!(
            DocumentList::from_file(&path("note.txt")),
            Err(ImageError::Unsupported(_))
        ));
        assert!(matches!(
            DocumentList::from_file(&path("missing/note.txt")),
            Err(ImageError::Unsupported(_))
        ));
        assert!(matches!(
            DocumentList::from_file(&path("missing.png")),
            Err(ImageError::Io(_))
        ));
        assert!(matches!(
            DocumentList::from_file(&path("missing-dir/img.png")),
            Err(ImageError::Io(_))
        ));
    }

    #[test]
    fn navigation_wraps_and_first_last_work() {
        let dir = make_twelve_images("navigation-wrap");
        let path = |name: &str| dir.path().join(name);
        let mut list = DocumentList::from_dir(dir.path()).expect("build list");

        assert_eq!(list.len(), 12);
        assert_eq!(list.current_index(), Some(0));
        assert_eq!(
            list.current().map(Path::to_path_buf),
            Some(path("img1.png"))
        );
        assert_eq!(list.next().map(Path::to_path_buf), Some(path("img2.png")));
        assert_eq!(list.current_index(), Some(1));
        assert_eq!(list.prev().map(Path::to_path_buf), Some(path("img1.png")));
        assert_eq!(list.prev().map(Path::to_path_buf), Some(path("img12.png")));
        assert_eq!(list.current_index(), Some(11));
        assert_eq!(list.next().map(Path::to_path_buf), Some(path("img1.png")));
        assert_eq!(list.last().map(Path::to_path_buf), Some(path("img12.png")));
        assert_eq!(list.current_index(), Some(11));
        assert_eq!(list.first().map(Path::to_path_buf), Some(path("img1.png")));
        assert_eq!(list.current_index(), Some(0));
    }

    #[test]
    fn step_wraps_by_modulo_and_jump_keeps_state_on_out_of_range() {
        let dir = make_twelve_images("navigation-step");
        let path = |name: &str| dir.path().join(name);
        let mut list = DocumentList::from_dir(dir.path()).expect("build list");

        assert_eq!(list.file_name().as_deref(), Some("img1.png"));
        assert_eq!(list.position(), Some((1, 12)));
        assert_eq!(
            list.step(10).map(Path::to_path_buf),
            Some(path("img11.png"))
        );
        assert_eq!(list.current_index(), Some(10));
        assert_eq!(list.file_name().as_deref(), Some("img11.png"));
        assert_eq!(list.position(), Some((11, 12)));
        assert_eq!(list.step(10).map(Path::to_path_buf), Some(path("img9.png")));
        assert_eq!(list.current_index(), Some(8));
        assert_eq!(
            list.step(-10).map(Path::to_path_buf),
            Some(path("img11.png"))
        );
        assert_eq!(list.current_index(), Some(10));
        assert_eq!(
            list.step(-10).map(Path::to_path_buf),
            Some(path("img1.png"))
        );
        assert_eq!(list.current_index(), Some(0));
        assert_eq!(list.step(0).map(Path::to_path_buf), Some(path("img1.png")));

        assert_eq!(list.jump(5).map(Path::to_path_buf), Some(path("img6.png")));
        assert_eq!(list.current_index(), Some(5));
        assert_eq!(list.file_name().as_deref(), Some("img6.png"));
        assert_eq!(list.position(), Some((6, 12)));
        assert_eq!(list.jump(12), None);
        assert_eq!(list.current_index(), Some(5));
        assert_eq!(list.jump(usize::MAX), None);
        assert_eq!(
            list.current().map(Path::to_path_buf),
            Some(path("img6.png"))
        );
    }

    #[test]
    fn single_image_list_wraps_to_itself() {
        let dir = TempDir::new("navigation-single");
        write_file(dir.path(), "only.webp");
        let only = dir.path().join("only.webp");
        let mut list = DocumentList::from_dir(dir.path()).expect("build single-image list");

        assert_eq!(list.len(), 1);
        assert_eq!(list.next().map(Path::to_path_buf), Some(only.clone()));
        assert_eq!(list.prev().map(Path::to_path_buf), Some(only.clone()));
        assert_eq!(list.step(10).map(Path::to_path_buf), Some(only.clone()));
        assert_eq!(list.step(-10).map(Path::to_path_buf), Some(only.clone()));
        assert_eq!(list.jump(0).map(Path::to_path_buf), Some(only));
    }

    #[test]
    fn empty_directory_navigation_is_safe() {
        let dir = TempDir::new("navigation-empty");
        let mut list = DocumentList::from_dir(dir.path()).expect("build empty list");

        assert!(list.is_empty());
        assert_eq!(list.len(), 0);
        assert_eq!(list.current_index(), None);
        assert_eq!(list.current(), None);
        assert_eq!(list.file_name(), None);
        assert_eq!(list.position(), None);
        assert_eq!(list.next(), None);
        assert_eq!(list.prev(), None);
        assert_eq!(list.first(), None);
        assert_eq!(list.last(), None);
        assert_eq!(list.step(10), None);
        assert_eq!(list.step(-10), None);
        assert_eq!(list.step(0), None);
        assert_eq!(list.jump(0), None);
        assert_eq!(list.current_index(), None);
        assert!(list.files().is_empty());
    }
}
