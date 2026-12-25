//! How a typed word matches a completion item's name (COMPLETION-031, COMPLETION-040, COMPLETION-041).

use std::{cmp::Ordering, ops::Range};

/// How well a name matches the typed word, best first (COMPLETION-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MatchQuality {
    /// The name is the word, in the same case.
    Exact,
    /// The name is the word in another case.
    ExactIgnoringCase,
    /// The name starts with the word, in the same case.
    Prefix,
    /// The name starts with the word in another case.
    PrefixIgnoringCase,
    /// The word's letters start the name's words, in order.
    WordStarts,
    /// The word is inside the name.
    Inside,
}

/// The fewest typed characters for a match inside a word (COMPLETION-040).
const INSIDE_MATCH_LENGTH: usize = 3;

/// Returns how `name` matches `word` and the byte ranges of `name` that matched, in order, or `None` when it does not
/// match. An empty word matches nothing.
pub(crate) fn match_name(word: &str, name: &str) -> Option<(MatchQuality, Vec<Range<usize>>)> {
    let word: Vec<char> = word.chars().collect();
    if word.is_empty() {
        return None;
    }
    let name_characters: Vec<(usize, char)> = name.char_indices().collect();
    let end_of = |count: usize| name_characters.get(count).map_or(name.len(), |(offset, _)| *offset);
    let characters: Vec<char> = name_characters.iter().map(|(_, character)| *character).collect();
    if let Some(head) = characters.get(..word.len()) {
        let is_same_case = head == word.as_slice();
        let is_any_case = head.iter().zip(&word).all(|(name_character, word_character)| same_ignoring_case(*name_character, *word_character));
        let is_whole = characters.len() == word.len();
        let range = 0..end_of(word.len());
        let quality = match (is_same_case, is_any_case, is_whole) {
            (true, _, true) => Some(MatchQuality::Exact),
            (false, true, true) => Some(MatchQuality::ExactIgnoringCase),
            (true, _, false) => Some(MatchQuality::Prefix),
            (false, true, false) => Some(MatchQuality::PrefixIgnoringCase),
            (false, false, _) => None,
        };
        if let Some(quality) = quality {
            return Some((quality, vec![range]));
        }
    }
    let starts = word_starts(&characters);
    if let Some(ranges) = match_word_starts(&word, &characters, &starts, (0, 0), &mut vec![starts.len(); word.len()]) {
        let byte_ranges = ranges.into_iter().map(|range| end_of(range.start)..end_of(range.end)).collect();
        return Some((MatchQuality::WordStarts, byte_ranges));
    }
    if word.len() < INSIDE_MATCH_LENGTH {
        return None;
    }
    characters
        .windows(word.len())
        .enumerate()
        .skip(1)
        .find(|(_, window)| window.iter().zip(&word).all(|(name_character, word_character)| same_ignoring_case(*name_character, *word_character)))
        .map(|(start, _)| {
            let range = end_of(start)..end_of(start + word.len());
            (MatchQuality::Inside, vec![range])
        })
}

/// Returns the byte ranges of `name` that match `word` as in the completion list, in order: its beginning, the beginnings of its words as `SB` in
/// `StringBuilder`, or three or more letters inside of it. Returns `None` when it does not match. An empty word matches nothing. For other lists of names
/// with a filter, which keep their own order.
pub fn matched_parts(word: &str, name: &str) -> Option<Vec<Range<usize>>> {
    match_name(word, name).map(|(_, parts)| parts)
}

/// Returns whether two characters are the same ignoring case.
fn same_ignoring_case(first: char, second: char) -> bool {
    first == second || first.to_lowercase().eq(second.to_lowercase())
}

/// Returns the indexes of the characters of `name` that start its words: the first letter or digit, an uppercase letter
/// after a lowercase letter or a digit, an uppercase letter that starts a lowercase run after other uppercase letters
/// (`R` in `IReadOnly`), and a letter or digit after any other character such as `_`.
pub(crate) fn word_starts(name: &[char]) -> Vec<usize> {
    name.iter()
        .enumerate()
        .filter(|(index, current)| {
            if !current.is_alphanumeric() {
                return false;
            }
            let Some(previous) = index.checked_sub(1).and_then(|before| name.get(before)) else {
                return true;
            };
            let is_before_lowercase = name.get(index + 1).is_some_and(|next| next.is_lowercase());
            !previous.is_alphanumeric()
                || (current.is_uppercase() && (previous.is_lowercase() || previous.is_numeric()))
                || (current.is_uppercase() && previous.is_uppercase() && is_before_lowercase)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Matches `word[from_word..]` against the words of `name` from the word start `starts[from_start]` on, each matched
/// word taking one or more of its leading characters, in order; words may be skipped. Returns the matched character
/// ranges. `failing` has for each place in `word` the first of `starts` from which on its rest is known not to match, so
/// that no place is tried at a start twice, however many equal parts the name has.
fn match_word_starts(
    word: &[char],
    name: &[char],
    starts: &[usize],
    (from_word, from_start): (usize, usize),
    failing: &mut [usize],
) -> Option<Vec<Range<usize>>> {
    if from_word >= word.len() {
        return Some(Vec::new());
    }
    let untried = failing.get(from_word).copied().unwrap_or(starts.len());
    for (start_index, start) in starts.iter().copied().enumerate().take(untried).skip(from_start) {
        let word_end = starts.get(start_index + 1).copied().unwrap_or(name.len());
        let available = word.get(from_word..).unwrap_or_default();
        let taken = name
            .get(start..word_end)
            .unwrap_or_default()
            .iter()
            .zip(available)
            .take_while(|(name_character, word_character)| same_ignoring_case(**name_character, **word_character))
            .count();
        for length in (1..=taken).rev() {
            if let Some(mut rest) = match_word_starts(word, name, starts, (from_word + length, start_index + 1), failing) {
                rest.insert(0, start..start + length);
                return Some(rest);
            }
        }
    }
    if let Some(first) = failing.get_mut(from_word) {
        *first = from_start.min(*first);
    }
    None
}

/// Orders two names alphabetically ignoring case, a lowercase name before the same name with capitals (COMPLETION-030).
pub(crate) fn compare_names(first: &str, second: &str) -> Ordering {
    let lowered = |name: &str| name.chars().flat_map(char::to_lowercase).collect::<String>();
    lowered(first).cmp(&lowered(second)).then_with(|| {
        let capitals = |name: &str| name.chars().map(char::is_uppercase).collect::<Vec<bool>>();
        capitals(first).cmp(&capitals(second))
    })
}

#[cfg(test)]
#[path = "../tests/unit/completion_matching.rs"]
mod tests;
