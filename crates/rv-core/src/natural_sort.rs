// SPDX-License-Identifier: GPL-3.0-only
//! Natural (human-friendly) ordering for image file names.
//!
//! Consecutive ASCII digits compare by numeric value (`img2` sorts before `img10`), while other
//! characters compare case-insensitively with a deterministic tie-break. Directory collection and
//! `SortOrder::Name*` ordering share this comparator.

use std::cmp::Ordering;
use std::iter::Peekable;
use std::str::Chars;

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
