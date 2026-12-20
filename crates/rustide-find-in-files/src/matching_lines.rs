//! The [`MatchingLines`] type.

use std::{
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

use regex::Regex;
use rustide_text::ByteOffset;
use rustide_text_search::SearchedParts;

use crate::{line_cursor::LineCursor, search_result::SearchResult};

/// The most results that are kept (FINDFILES-041).
pub(crate) const MAXIMUM_RESULT_COUNT: usize = 100_000;

/// The most memory that kept results take, about: 100 MB. Long lines full of matches reach it before [`MAXIMUM_RESULT_COUNT`].
pub(crate) const MAXIMUM_RESULT_SIZE: usize = 100_000_000;

/// The lines of a text in which matches begin.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct MatchingLines {
    /// The first of them, as many as are kept.
    pub(crate) results: Vec<SearchResult>,
    /// The memory that they take, as [`SearchResult::size`] counts it.
    pub(crate) size: usize,
    /// How many lines there are.
    pub(crate) count: u64,
}

impl MatchingLines {
    /// Returns the lines of `text` in which matches of `pattern` begin, or `None` when `is_stopped` was set meanwhile. With `should_keep_results` off they are
    /// only counted.
    ///
    /// Finding all matches of a text can take time that grows with the square of its length, so whether to go on is asked for each match.
    pub(crate) fn find(text: &str, pattern: &Regex, should_keep_results: bool, is_stopped: &AtomicBool) -> Option<Self> {
        Self::at(text, pattern.find_iter(text).map(|found| found.range()), should_keep_results, is_stopped)
    }

    /// Returns those lines in which matches begin that are wholly inside `parts` of the text, as [`Self::find`] does. The pattern still sees the whole text.
    pub(crate) fn find_within(text: &str, (pattern, parts): (&Regex, &SearchedParts), should_keep_results: bool, is_stopped: &AtomicBool) -> Option<Self> {
        let last_end = parts.extent().map_or(0, |extent| extent.end.get());
        let places = pattern.find_iter(text).map(|found| found.range()).take_while(|place| place.start <= last_end);
        // One that counts only because the search was stopped is not looked at any more.
        let is_searched =
            |place: &Range<usize>| parts.contains(&(ByteOffset::new(place.start)..ByteOffset::new(place.end))) || is_stopped.load(Ordering::Relaxed);
        Self::at(text, places.filter(is_searched), should_keep_results, is_stopped)
    }

    /// Returns the lines of `text` in which the parts `matches` begin, which are in order, as [`Self::find`] does.
    pub(crate) fn at(text: &str, matches: impl Iterator<Item = Range<usize>>, should_keep_results: bool, is_stopped: &AtomicBool) -> Option<Self> {
        let mut found_lines = Self::default();
        let mut line = LineCursor::new(text);
        // The number of the line of the last match, and its result while it is kept.
        let mut last: Option<(u32, Option<SearchResult>)> = None;
        for found in matches {
            if is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            line.advance_to(found.start);
            match &mut last {
                Some((number, result)) if *number == line.number() => {
                    if let Some(result) = result {
                        result.add_match(&found);
                    }
                }
                _ => {
                    found_lines.count = found_lines.count.saturating_add(1);
                    found_lines.keep(last.take().and_then(|(_, result)| result));
                    let can_keep = should_keep_results && found_lines.can_keep_more();
                    last = Some((line.number(), can_keep.then(|| SearchResult::new(&line, &found))));
                }
            }
        }
        found_lines.keep(last.and_then(|(_, result)| result));
        Some(found_lines)
    }

    /// Returns whether another result can be kept.
    const fn can_keep_more(&self) -> bool {
        self.results.len() < MAXIMUM_RESULT_COUNT && self.size < MAXIMUM_RESULT_SIZE
    }

    /// Adds `result`, if there is one.
    fn keep(&mut self, result: Option<SearchResult>) {
        if let Some(result) = result {
            self.size = self.size.saturating_add(result.size());
            self.results.push(result);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/matching_lines.rs"]
mod tests;
