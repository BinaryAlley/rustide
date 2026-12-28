//! Finding the text of a search box in the cells of a list, whatever the capitals (TASKLIST-036, ERRORLIST-022).

use std::ops::Range;

/// Returns whether `text` has `needle` in it, whatever the capitals of `text`. `needle` is in small letters. Every text has an empty one.
pub fn contains_ignoring_capitals(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if text.is_ascii() {
        // Most texts are, and for them nothing is copied.
        return needle.is_ascii() && text.as_bytes().windows(needle.len()).any(|part| part.eq_ignore_ascii_case(needle.as_bytes()));
    }
    text.to_lowercase().contains(needle)
}

/// Returns where `needle` stands in `text`, whatever the capitals of `text`, from left to right and without overlaps, as bytes of `text`. `needle` is in small
/// letters. An empty one stands nowhere. It is for the few texts that are on the screen.
pub fn matches_ignoring_capitals(text: &str, needle: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    if needle.is_empty() {
        return found;
    }
    for (start, _) in text.char_indices() {
        if found.last().is_some_and(|last| start < last.end) {
            continue;
        }
        if let Some(length) = text.get(start..).and_then(|rest| length_of_beginning(rest, needle)) {
            found.push(start..start.saturating_add(length));
        }
    }
    found
}

/// Returns how many bytes at the beginning of `text` are `needle`, whatever their capitals, or `None` when it begins otherwise.
fn length_of_beginning(text: &str, needle: &str) -> Option<usize> {
    let mut wanted = needle.chars();
    for (offset, letter) in text.char_indices() {
        for small in letter.to_lowercase() {
            match wanted.next() {
                Some(next) if next == small => {}
                Some(_) => return None,
                // The needle ends inside a letter that is written as several small ones.
                None => return Some(offset.saturating_add(letter.len_utf8())),
            }
        }
        if wanted.as_str().is_empty() {
            return Some(offset.saturating_add(letter.len_utf8()));
        }
    }
    None
}

#[cfg(test)]
#[path = "../tests/unit/text_search.rs"]
mod tests;
