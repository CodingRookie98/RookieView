// SPDX-License-Identifier: GPL-3.0-only
//! Dual-page spread grouping and reading-order projection for [`DocumentList`].
//!
//! Spread grouping maps a flat document index onto `(group_index, total_groups, first, second)`
//! for single-page and dual-page (LTR/RTL, with or without a separate cover) reading modes.

use std::borrow::Cow;
use std::path::Path;

use crate::document_ref::DocumentRef;
use crate::navigation::{DocumentList, NavOutcome};
use crate::reading::ReadingMode;
use crate::settings::NavBoundaryPolicy;

impl DocumentList {
    /// Return the primary page index for `mode` (matching [`Self::spread_reading_indices`]).
    pub fn primary_index(&self, mode: ReadingMode) -> Option<usize> {
        self.spread_reading_indices(mode).map(|(first, _)| first)
    }

    /// Return the primary page path for `mode` (matching [`Self::spread_reading_indices`]).
    pub fn primary_path(&self, mode: ReadingMode) -> Option<&Path> {
        self.primary_disk_path(mode)
    }

    /// Return the primary page path only when it is a disk document.
    pub fn primary_disk_path(&self, mode: ReadingMode) -> Option<&Path> {
        let idx = self.primary_index(mode)?;
        self.doc_at(idx).and_then(DocumentRef::as_disk_path)
    }

    /// Return the primary typed document for `mode`.
    pub fn primary_doc(&self, mode: ReadingMode) -> Option<&DocumentRef> {
        let idx = self.primary_index(mode)?;
        self.doc_at(idx)
    }

    /// Return the primary page file name for `mode`.
    pub fn primary_file_name(&self, mode: ReadingMode) -> Option<Cow<'_, str>> {
        let doc = self.primary_doc(mode)?;
        Some(Cow::Owned(doc.display_name().to_owned()))
    }

    /// Return the secondary spread page file name for `mode`, if a second page is active.
    pub fn secondary_file_name(&self, mode: ReadingMode) -> Option<Cow<'_, str>> {
        let cur = self.current?;
        let (_, _, _, second_idx) = spread_group_info(self.docs.len(), cur, mode);
        let doc = self.docs.get(second_idx?)?;
        Some(Cow::Owned(doc.display_name().to_owned()))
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
        let len = self.docs.len();
        if len == 0 || cur >= len {
            return None;
        }
        let (_, _, first, second) = spread_group_info(len, cur, mode);
        Some((first, second))
    }

    /// Return the zero-based spread group index for `mode`, or `None` if empty.
    pub fn spread_group_index(&self, mode: ReadingMode) -> Option<usize> {
        let cur = self.current?;
        let len = self.docs.len();
        if len == 0 || cur >= len {
            return None;
        }
        let (group_idx, _, _, _) = spread_group_info(len, cur, mode);
        Some(group_idx)
    }

    /// Return the total number of spread groups for `mode` (`0` if empty).
    pub fn spread_group_count(&self, mode: ReadingMode) -> usize {
        let len = self.docs.len();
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
        let len = self.docs.len();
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
        NavOutcome::MovedDocument(self.docs[target_idx].clone())
    }

    /// Jump to the first spread group under `mode`, returning the moved typed document.
    pub fn first_in_mode(&mut self, mode: ReadingMode) -> NavOutcome {
        if self.docs.is_empty() {
            return NavOutcome::Empty;
        }
        self.jump_to_spread_index(0, mode)
    }

    /// Jump to the last spread group under `mode`, returning the moved typed document.
    pub fn last_in_mode(&mut self, mode: ReadingMode) -> NavOutcome {
        let len = self.docs.len();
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
        let (_, total_groups, _, _) = spread_group_info(len, len - 1, mode);
        let target_idx = match mode {
            ReadingMode::Single => len - 1,
            ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. } => {
                spread_group_start(total_groups - 1, cover_separate)
            }
        };
        self.jump_to_spread_index(target_idx, mode)
    }

    fn jump_to_spread_index(&mut self, index: usize, mode: ReadingMode) -> NavOutcome {
        if index >= self.docs.len() {
            return NavOutcome::Empty;
        }
        self.current = Some(index);
        let doc = self.docs[index].clone();
        if matches!(mode, ReadingMode::Single) {
            match &doc {
                DocumentRef::Disk(path) if !self.is_archive_session() => {
                    NavOutcome::Moved(path.clone())
                }
                _ => NavOutcome::MovedDocument(doc),
            }
        } else {
            NavOutcome::MovedDocument(doc)
        }
    }

    /// Jump to the canonical first page of spread group `group_idx` under `mode`.
    ///
    /// Returns the selected path on success, or `None` when the list is empty or the group
    /// index is out of range (leaving the current selection unchanged).
    pub fn jump_spread_group(&mut self, group_idx: usize, mode: ReadingMode) -> Option<&Path> {
        let len = self.docs.len();
        if len == 0 || group_idx >= self.spread_group_count(mode) {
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
        let target_idx = match mode {
            ReadingMode::Single => group_idx,
            ReadingMode::DualLtr { .. } | ReadingMode::DualRtl { .. } => {
                spread_group_start(group_idx, cover_separate)
            }
        };
        self.jump(target_idx)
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
