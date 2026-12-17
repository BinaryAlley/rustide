//! The [`DeterministicRandom`] type.

use std::ops::RangeInclusive;

/// The seed every random source starts from, so that a failing test fails the same way on every run.
const SEED: u64 = 0x5275_7374_6964_6531;

/// The characters random text is made of: one-byte, two-byte, three-byte and four-byte characters, so that every text
/// test meets each width.
const TEXT_CHARACTERS: [char; 16] = ['a', 'b', 'z', 'A', 'Q', '0', '7', ' ', '-', '_', '\u{e9}', '\u{df}', '\u{3bb}', '\u{20ac}', '\u{6f22}', '\u{1f980}'];

/// A random source for fixtures that starts from a fixed seed and draws only from explicit, finite ranges.
#[derive(Debug, Clone)]
pub struct DeterministicRandom {
    /// The generator's state (`SplitMix64`).
    state: u64,
}

impl Default for DeterministicRandom {
    fn default() -> Self {
        Self { state: SEED }
    }
}

impl DeterministicRandom {
    /// Returns the next 64 random bits.
    const fn next_bits(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.state;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        bits ^ (bits >> 31)
    }

    /// Returns a random number in `range`; an empty range gives its start.
    pub const fn u64_in(&mut self, range: RangeInclusive<u64>) -> u64 {
        let (start, end) = (*range.start(), *range.end());
        if end <= start {
            return start;
        }
        let span = end - start;
        let bits = self.next_bits();
        if span == u64::MAX { bits } else { start + bits % (span + 1) }
    }

    /// Returns a random number in `range`; an empty range gives its start.
    pub fn usize_in(&mut self, range: RangeInclusive<usize>) -> usize {
        let start = u64::try_from(*range.start()).unwrap_or(u64::MAX);
        let end = u64::try_from(*range.end()).unwrap_or(u64::MAX);
        usize::try_from(self.u64_in(start..=end)).unwrap_or_else(|_| *range.start())
    }

    /// Returns random text whose length in characters is in `length`, mixing one-byte and multi-byte characters.
    pub fn text(&mut self, length: RangeInclusive<usize>) -> String {
        let count = self.usize_in(length);
        (0..count).map(|_| TEXT_CHARACTERS.get(self.usize_in(0..=TEXT_CHARACTERS.len() - 1)).copied().unwrap_or('a')).collect()
    }

    /// Returns a random identifier: an ASCII letter followed by letters and digits, `length` characters long.
    pub fn identifier(&mut self, length: RangeInclusive<usize>) -> String {
        const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
        const LETTERS_AND_DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        let count = self.usize_in(length).max(1);
        (0..count)
            .map(|index| {
                let alphabet = if index == 0 { LETTERS } else { LETTERS_AND_DIGITS };
                alphabet.get(self.usize_in(0..=alphabet.len() - 1)).copied().map_or('a', char::from)
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/deterministic_random.rs"]
mod tests;
