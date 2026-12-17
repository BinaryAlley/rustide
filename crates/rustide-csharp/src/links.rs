//! Web addresses inside comments and strings (SYNTAX-069).

use std::ops::Range;

/// The characters a web address does not end with, though it may contain them.
const TRAILING_PUNCTUATION: [char; 7] = ['.', ',', ';', ':', '!', '?', ')'];

/// Returns the byte ranges of the `http` and `https` addresses in `text`, in order. An address runs to the next
/// whitespace, quote or angle bracket, without trailing punctuation.
pub(crate) fn link_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut search_from = 0_usize;
    while let Some(found) = text.get(search_from..).and_then(|rest| rest.find("http")) {
        let start = search_from.saturating_add(found);
        let rest = text.get(start..).unwrap_or_default();
        let scheme_length = ["https://", "http://"].iter().find(|scheme| rest.starts_with(**scheme)).map_or(0, |scheme| scheme.len());
        let is_word_start = text.get(..start).and_then(|before| before.chars().next_back()).is_none_or(|before| !before.is_alphanumeric());
        if scheme_length == 0 || !is_word_start {
            search_from = start.saturating_add(4);
            continue;
        }
        let length = rest.find(|character: char| character.is_whitespace() || matches!(character, '"' | '\'' | '<' | '>')).unwrap_or(rest.len());
        let address = rest.get(..length).unwrap_or_default().trim_end_matches(TRAILING_PUNCTUATION);
        let end = start.saturating_add(address.len());
        if address.len() > scheme_length {
            ranges.push(start..end);
        }
        search_from = end.max(start.saturating_add(scheme_length));
    }
    ranges
}

#[cfg(test)]
#[path = "../tests/unit/links.rs"]
mod tests;
