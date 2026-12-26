//! The [`SnapshotSearch`] type.

use std::{
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

use regex::Regex;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{FoundMatches, MAXIMUM_MATCH_COUNT, SearchedParts, TextPattern};

/// How many bytes before and after a part of the text [`SnapshotSearch::matches_near`] searches too, for matches that begin before the part or end after it.
const NEAR_MARGIN: usize = 4_096;

/// The search for a pattern in one version of an open document.
///
/// Matches do not overlap, are counted from the start of the text, and an empty one never stands right at the end of the match before it. All functions here
/// take a time that grows with the text, so they are called off the user interface thread. Finding one match takes at most a time in proportion to the text,
/// whatever the pattern is. A search that is stopped ends when it has found the next match or the end of the text.
#[derive(Debug)]
pub struct SnapshotSearch {
    /// What finds the matches.
    regex: Regex,
    /// The whole text in one piece, which the search needs.
    text: String,
    /// The parts in which matches count, or `None` for the whole text.
    parts: Option<SearchedParts>,
}

impl SnapshotSearch {
    /// Makes `pattern` ready for searching the text of `snapshot`, which is copied.
    ///
    /// # Errors
    ///
    /// Returns that the pattern is too large.
    #[expect(clippy::needless_pass_by_value, reason = "the caller is on another thread than the document and has no use for the snapshot afterwards")]
    pub fn new(pattern: &TextPattern, snapshot: TextSnapshot) -> Result<Self, String> {
        Self::of_text(pattern, snapshot.to_text())
    }

    /// Makes `pattern` ready for searching `text`, which was put together from several texts.
    ///
    /// # Errors
    ///
    /// Returns that the pattern is too large.
    pub fn of_text(pattern: &TextPattern, text: String) -> Result<Self, String> {
        Ok(Self { regex: pattern.compile()?, text, parts: None })
    }

    /// Returns the search limited to `parts` of the text, or not limited without them.
    #[must_use]
    pub fn within(self, parts: Option<SearchedParts>) -> Self {
        Self { parts, ..self }
    }

    /// Returns the matches from the start of the text, as many as are kept, or `None` when `is_stopped` was set meanwhile.
    pub fn matches(&self, is_stopped: &AtomicBool) -> Option<FoundMatches> {
        self.collect_after(None, is_stopped)
    }

    /// Returns the matches that follow `last`, which is one of this search, as many as are kept, or `None` when `is_stopped` was set meanwhile. They are the
    /// same that a list without an end would go on with.
    pub fn matches_after(&self, last: &Range<ByteOffset>, is_stopped: &AtomicBool) -> Option<FoundMatches> {
        self.collect_after(Some(last.end.get()), is_stopped)
    }

    /// Returns the matches that touch `visible`, or `None` when `is_stopped` was set meanwhile. It searches little more than that part, so that what is on the
    /// screen can be marked before the rest is searched.
    ///
    /// What it returns holds until [`Self::matches`] is there, which can differ in two ways: matches that could overlap may be counted from another place, and
    /// of one that reaches more than 4,096 bytes out of the part, only a piece is found, or others inside it, or nothing.
    pub fn matches_near(&self, visible: Range<ByteOffset>, is_stopped: &AtomicBool) -> Option<Vec<Range<ByteOffset>>> {
        let end = self.text.ceil_char_boundary(visible.end.get().saturating_add(NEAR_MARGIN));
        // What is cut off here is too far away from the part to change what a place in it looks like to the pattern. Nothing is cut off at the start.
        let text = self.text.get(..end).unwrap_or(&self.text);
        let mut found = Vec::new();
        let mut start = self.start_before(visible.start.get());
        let mut previous_end = None;
        loop {
            if is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            let Some(place) = self.next_match(text, start, previous_end).filter(|place| place.start <= visible.end.get()) else {
                return Some(found);
            };
            (start, previous_end) = (place.end, Some(place.end));
            let is_visible = place.end >= visible.start.get();
            found.extend(Some(offsets(place)).filter(|counted| is_visible && self.counts(counted)));
        }
    }

    /// Returns the matches after the one that ends at `previous_end`, or from the start of the text, as many as are kept; `None` when `is_stopped` was set.
    fn collect_after(&self, mut previous_end: Option<usize>, is_stopped: &AtomicBool) -> Option<FoundMatches> {
        let mut ranges = Vec::new();
        let last_end = self.parts.as_ref().map_or(self.text.len(), |parts| parts.extent().map_or(0, |extent| extent.end.get()));
        loop {
            if is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            let found = self.next_match(&self.text, previous_end.unwrap_or_default(), previous_end);
            let Some(place) = found.filter(|place| place.start <= last_end) else {
                return Some(FoundMatches { ranges, has_more: false });
            };
            previous_end = Some(place.end);
            let place = offsets(place);
            if !self.counts(&place) {
                continue;
            }
            if ranges.len() == MAXIMUM_MATCH_COUNT {
                return Some(FoundMatches { ranges, has_more: true });
            }
            ranges.push(place);
        }
    }

    /// Returns whether the match at `place` counts.
    fn counts(&self, place: &Range<ByteOffset>) -> bool {
        self.parts.as_ref().is_none_or(|parts| parts.contains(place))
    }

    /// Returns the first match in `text` at or after `start`, but no empty one at `previous_end`, where the match before it ends. What stands before `start`
    /// counts for words and lines.
    fn next_match(&self, text: &str, start: usize, previous_end: Option<usize>) -> Option<Range<usize>> {
        let find = |from: usize| if from <= text.len() { self.regex.find_at(text, from) } else { None };
        let found = find(start)?;
        if !found.is_empty() || Some(found.start()) != previous_end {
            return Some(found.range());
        }
        let next_character = text.get(found.end()..)?.chars().next()?;
        Some(find(found.end().saturating_add(next_character.len_utf8()))?.range())
    }

    /// Returns where to begin, so that matches which reach over `place` are found: at the start of a line if one begins shortly before it.
    fn start_before(&self, place: usize) -> usize {
        let place = self.text.floor_char_boundary(place);
        let earliest = self.text.floor_char_boundary(place.saturating_sub(NEAR_MARGIN));
        if earliest == 0 {
            return 0;
        }
        let line_start = self.text.get(earliest..place).and_then(|before| before.find('\n')).map(|index| earliest.saturating_add(index).saturating_add(1));
        line_start.unwrap_or(earliest)
    }
}

/// Returns `place` as a range of offsets.
const fn offsets(place: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(place.start)..ByteOffset::new(place.end)
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_search.rs"]
mod tests;
