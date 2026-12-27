// SPDX-License-Identifier: GPL-3.0-only
//! v0.4.0 slideshow options: transition effects and deterministic repeat/shuffle advance.

use crate::snapshot::SlideshowState;

/// Visual transition applied when a slideshow advances from one slide to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SlideshowTransition {
    /// Cut immediately to the next slide (no animation).
    #[default]
    None,
    /// Cross-fade the outgoing slide into the incoming slide.
    Fade,
    /// Translate the outgoing slide out while the incoming slide moves in horizontally.
    Slide,
    /// Flip the outgoing card out and the incoming card in around the vertical axis.
    Flip,
}

/// Outcome of advancing a SlideshowState by one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideshowAdvance {
    /// Move to the given zero-based slide (or spread group) position.
    MoveTo(usize),
    /// Only one position exists and repeat is enabled; keep the timer without reloading.
    Stay,
    /// The end was reached with repeat disabled and the slideshow should stop.
    Stop,
    /// Nothing to advance: inactive slideshow or empty document.
    Empty,
}

const GOLDEN_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GOLDEN_GAMMA);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn next_seed(seed: u64) -> u64 {
    let mut state = seed;
    splitmix64(&mut state)
}

/// Deterministic Fisher-Yates permutation of 0..len driven by the injected SplitMix64 seed.
fn fisher_yates_permutation(len: usize, seed: u64) -> Vec<usize> {
    let mut deck: Vec<usize> = (0..len).collect();
    let mut state = seed;
    for index in (1..len).rev() {
        let upper = index as u64 + 1;
        let pick = (splitmix64(&mut state) % upper) as usize;
        deck.swap(index, pick);
    }
    deck
}

impl SlideshowState {
    /// Construct a freshly started slideshow state with the supplied options and shuffle seed.
    pub fn start(
        interval_secs: u8,
        repeat: bool,
        shuffle: bool,
        transition: SlideshowTransition,
        shuffle_seed: u64,
        generation: u64,
    ) -> Self {
        Self {
            active: true,
            interval_secs: interval_secs.clamp(1, 9),
            generation,
            repeat,
            shuffle,
            transition,
            shuffle_deck: Vec::new(),
            shuffle_cursor: 0,
            shuffle_seed,
        }
    }

    /// Build a deterministic Fisher-Yates deck of 0..len with first placed at index 0.
    ///
    /// Equal (len, first, seed) triples always produce the same permutation; an empty
    /// document yields an empty deck and first is clamped into range.
    pub fn shuffled_deck(len: usize, first: usize, seed: u64) -> Vec<usize> {
        if len == 0 {
            return Vec::new();
        }
        let mut deck = fisher_yates_permutation(len, seed);
        let first = first.min(len - 1);
        if let Some(position) = deck.iter().position(|&slot| slot == first) {
            deck.swap(0, position);
        }
        deck
    }

    /// Rebuild the shuffle deck for the current slide so it is visited first in the new cycle.
    ///
    /// Clears the deck when shuffle is disabled or the document is empty.
    pub fn prepare_shuffle_deck(&mut self, len: usize, current: usize) {
        if self.shuffle && len > 0 {
            self.shuffle_deck = Self::shuffled_deck(len, current, self.shuffle_seed);
            self.shuffle_cursor = 0;
        } else {
            self.clear_shuffle_deck();
        }
    }

    /// Drop any shuffle deck (used when shuffle is turned off or the document disappears).
    pub fn clear_shuffle_deck(&mut self) {
        self.shuffle_deck.clear();
        self.shuffle_cursor = 0;
    }

    /// Advance one slide position among len total positions from current.
    ///
    /// Sequential order moves to current + 1; shuffle consumes a deterministic deck built
    /// from shuffle_seed without touching the document's sort order. With repeat enabled,
    /// wrapping to a new cycle never lands on the slide that was just shown (for len > 1).
    /// A single-slide deck with repeat enabled returns SlideshowAdvance::Stay so the timer
    /// keeps running without re-decoding the same image.
    pub fn advance(&mut self, len: usize, current: usize) -> SlideshowAdvance {
        if !self.active {
            return SlideshowAdvance::Empty;
        }
        if len == 0 {
            return SlideshowAdvance::Empty;
        }
        if len == 1 {
            return if self.repeat {
                SlideshowAdvance::Stay
            } else {
                SlideshowAdvance::Stop
            };
        }
        let current = current.min(len - 1);
        if self.shuffle {
            return self.advance_shuffled(len, current);
        }
        self.clear_shuffle_deck();
        if current + 1 < len {
            SlideshowAdvance::MoveTo(current + 1)
        } else if self.repeat {
            SlideshowAdvance::MoveTo(0)
        } else {
            SlideshowAdvance::Stop
        }
    }

    fn advance_shuffled(&mut self, len: usize, current: usize) -> SlideshowAdvance {
        let deck_matches_current = self.shuffle_deck.len() == len
            && self.shuffle_cursor < len
            && self.shuffle_deck.get(self.shuffle_cursor) == Some(&current);
        if !deck_matches_current {
            self.shuffle_deck = Self::shuffled_deck(len, current, self.shuffle_seed);
            self.shuffle_cursor = 0;
        }
        let next_cursor = self.shuffle_cursor + 1;
        if let Some(&target) = self.shuffle_deck.get(next_cursor) {
            self.shuffle_cursor = next_cursor;
            return SlideshowAdvance::MoveTo(target);
        }
        if !self.repeat {
            return SlideshowAdvance::Stop;
        }
        // Start a fresh shuffled cycle; swap the first two slots when the new draw would
        // otherwise repeat the slide that was just displayed.
        self.shuffle_seed = next_seed(self.shuffle_seed);
        let mut deck = fisher_yates_permutation(len, self.shuffle_seed);
        if deck.first() == Some(&current) {
            deck.swap(0, 1);
        }
        let target = match deck.first() {
            Some(&target) => target,
            None => return SlideshowAdvance::Stop,
        };
        self.shuffle_deck = deck;
        self.shuffle_cursor = 0;
        SlideshowAdvance::MoveTo(target)
    }
}
