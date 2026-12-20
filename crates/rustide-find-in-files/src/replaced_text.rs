//! The [`ReplacedText`] type.

use std::sync::atomic::AtomicBool;

use regex::Regex;
use rustide_text::{ReversibleEdits, apply_edits};
use rustide_text_search::{PatternReplacement, SearchedParts};

use crate::{matching_lines::MatchingLines, result_list::to_number};

/// A text after its matches were replaced, before anybody has put it into the file or the document.
#[derive(Debug)]
pub(crate) struct ReplacedText {
    /// The edits that make it, with those that take them back.
    pub(crate) change: ReversibleEdits,
    /// The text.
    pub(crate) text: String,
    /// How many matches were replaced.
    pub(crate) count: u64,
    /// The lines in which new texts begin, with the new texts as matches (FINDFILES-054).
    pub(crate) lines: MatchingLines,
}

impl ReplacedText {
    /// Puts `replacement` in the place of every match of `pattern` in `text`, or returns `None` when `is_stopped` was set meanwhile. With `should_keep_results`
    /// off the lines are only counted. It reads the whole text, so it runs off the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns why the text cannot be replaced, in a sentence.
    pub(crate) fn new(
        text: &str,
        (pattern, replacement): (&Regex, &PatternReplacement),
        should_keep_results: bool,
        is_stopped: &AtomicBool,
    ) -> Option<Result<Self, String>> {
        Self::within((text, None), (pattern, replacement), should_keep_results, is_stopped)
    }

    /// Does the same, but only with the matches that are wholly inside `parts`, if these are given.
    ///
    /// # Errors
    ///
    /// Returns why the text cannot be replaced, in a sentence.
    pub(crate) fn within(
        (text, parts): (&str, Option<&SearchedParts>),
        (pattern, replacement): (&Regex, &PatternReplacement),
        should_keep_results: bool,
        is_stopped: &AtomicBool,
    ) -> Option<Result<Self, String>> {
        let edits = match replacement.edits_within(text, pattern, parts, is_stopped)? {
            Ok(edits) => edits,
            Err(reason) => return Some(Err(reason)),
        };
        let made = apply_edits(text, &edits).and_then(|changed| Ok((changed, ReversibleEdits::new(text, edits)?)));
        let (changed, change) = match made {
            Ok(made) => made,
            Err(error) => return Some(Err(format!("{error}."))),
        };
        // What takes the edits back begins and ends where the new texts do.
        let new_places = change.inverse().iter().map(|edit| edit.range.start.get()..edit.range.end.get());
        let lines = MatchingLines::at(&changed, new_places, should_keep_results, is_stopped)?;
        let count = to_number(change.edits().len());
        Some(Ok(Self { change, text: changed, count, lines }))
    }
}

#[cfg(test)]
#[path = "../tests/unit/replaced_text.rs"]
mod tests;
