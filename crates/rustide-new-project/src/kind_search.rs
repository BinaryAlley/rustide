//! The [`KindSearch`] type.

use std::ops::Range;

use regex::Regex;
use rustide_text_search::{TextPattern, TextQuery};

/// How many words of a search count. Whoever pastes a whole page does not look for a kind of project, and each word costs time with every key.
const MAXIMUM_WORD_COUNT: usize = 20;

/// The words that are looked for in the kinds of projects: all of them, at any place and in any letter case (NEWPROJ-014).
#[derive(Debug, Clone, Default)]
pub(crate) struct KindSearch {
    /// The text as it was typed.
    text: String,
    /// What finds each word.
    words: Vec<Regex>,
}

impl KindSearch {
    /// Returns the search for the words of `text`.
    pub(crate) fn new(text: &str) -> Self {
        let words = text.split_whitespace().take(MAXIMUM_WORD_COUNT).filter_map(finder_of).collect();
        Self { text: text.to_owned(), words }
    }

    /// Returns the text as it was typed.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns whether each word is in one of `texts`.
    pub(crate) fn is_found_in(&self, texts: &[&str]) -> bool {
        self.words.iter().all(|word| texts.iter().any(|text| word.is_match(text)))
    }

    /// Returns the parts of `text` that are one of the words, from its start to its end. Those that touch are one.
    pub(crate) fn parts_of(&self, text: &str) -> Vec<Range<usize>> {
        let mut found: Vec<Range<usize>> = self.words.iter().flat_map(|word| word.find_iter(text).map(|part| part.range())).collect();
        found.sort_by_key(|part| (part.start, part.end));
        let mut parts: Vec<Range<usize>> = Vec::new();
        for part in found {
            match parts.last_mut() {
                Some(last) if part.start <= last.end => last.end = last.end.max(part.end),
                Some(_) | None => parts.push(part),
            }
        }
        parts
    }
}

/// Returns what finds `word`, or `None` for one that is too long to be looked for.
fn finder_of(word: &str) -> Option<Regex> {
    let query = TextQuery { text: word.to_owned(), should_match_case: false, should_match_whole_word: false, should_use_expressions: false };
    TextPattern::new(&query).and_then(|pattern| pattern.compile()).ok()
}

#[cfg(test)]
#[path = "../tests/unit/kind_search.rs"]
mod tests;
