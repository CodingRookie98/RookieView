// SPDX-License-Identifier: GPL-3.0-only
//! Platform natural comparator: Unicode fallback plus Windows Explorer logical collation.

use std::cmp::Ordering;

use rv_core::document_ref::{NaturalComparator, NaturalSortMode};
use rv_core::natural_cmp;

/// Platform-aware natural comparator injected into archive and directory sorting.
///
/// `NaturalSortMode::Unicode` always uses [`natural_cmp`]. `NaturalSortMode::ExplorerLogical`
/// uses Windows `shlwapi::StrCmpLogicalW` on Windows (falling back to [`natural_cmp`] when the
/// input contains an interior NUL) and [`natural_cmp`] on non-Windows platforms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlatformNaturalComparator;

impl NaturalComparator for PlatformNaturalComparator {
    fn compare(&self, left: &str, right: &str, mode: NaturalSortMode) -> Ordering {
        match mode {
            NaturalSortMode::Unicode => natural_cmp(left, right),
            NaturalSortMode::ExplorerLogical => explorer_logical_cmp(left, right),
        }
    }
}

fn explorer_logical_cmp(left: &str, right: &str) -> Ordering {
    #[cfg(windows)]
    {
        if let (Some(l), Some(r)) = (
            to_utf16_nul_terminated(left),
            to_utf16_nul_terminated(right),
        ) {
            // SAFETY: both buffers are NUL-terminated UTF-16 slices valid for the duration of
            // the call; StrCmpLogicalW only reads them.
            let result = unsafe { StrCmpLogicalW(l.as_ptr(), r.as_ptr()) };
            return result.cmp(&0);
        }
    }
    natural_cmp(left, right)
}

#[cfg(windows)]
fn to_utf16_nul_terminated(text: &str) -> Option<Vec<u16>> {
    if text.contains('\0') {
        return None;
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    Some(units)
}

#[cfg(windows)]
#[link(name = "shlwapi")]
unsafe extern "system" {
    fn StrCmpLogicalW(psz1: *const u16, psz2: *const u16) -> i32;
}
