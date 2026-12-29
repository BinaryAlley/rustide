//! Comparing texts letter by letter without a difference between upper and lower case, and between the two separators of paths.

use std::ops::Range;

/// Returns `letter` as it is compared.
fn small_letter(letter: char) -> char {
    match letter {
        '/' => '\\',
        _ if letter.is_ascii() => letter.to_ascii_lowercase(),
        _ => letter.to_lowercase().next().unwrap_or(letter),
    }
}

/// Returns the letters of `text` as they are compared.
pub(crate) fn small_letters(text: &str) -> Vec<char> {
    text.chars().map(small_letter).collect()
}

/// Returns whether `letter` is `wanted`, which is a small letter.
pub(crate) fn same_letter(letter: char, wanted: char) -> bool {
    small_letter(letter) == wanted
}

/// Returns how many bytes of `text` the letters `wanted` take when it begins with them.
pub(crate) fn begins_with(text: &str, wanted: &[char]) -> Option<usize> {
    let mut letters = text.char_indices();
    for expected in wanted {
        let (_, letter) = letters.next()?;
        if !same_letter(letter, *expected) {
            return None;
        }
    }
    Some(letters.next().map_or(text.len(), |(end, _)| end))
}

/// Returns where the letters `wanted` are in `text` first. No letters are nowhere.
pub(crate) fn find(text: &str, wanted: &[char]) -> Option<Range<usize>> {
    let first = *wanted.first()?;
    text.char_indices()
        .filter(|(_, letter)| same_letter(*letter, first))
        .find_map(|(start, _)| begins_with(text.get(start..)?, wanted).map(|length| start..start.saturating_add(length)))
}
