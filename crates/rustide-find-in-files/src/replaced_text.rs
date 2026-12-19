//! The [`ReplacedText`] type.

use std::{
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

use regex::Regex;
use rustide_text::{ByteOffset, LineEnding, ReversibleEdits, TextEdit, apply_edits};
use rustide_text_search::PatternReplacement;

use crate::{matching_lines::MatchingLines, result_list::to_number};

/// The most bytes that a text has after a replacement: 64 MB (FINDFILES-057).
const MAXIMUM_LENGTH: usize = 64_000_000;

/// Why a file is left as it is that would be larger than that.
const TOO_LARGE: &str = "It would be larger than 64 MB afterwards.";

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
        let line_break = LineEnding::detect(text).unwrap_or_else(LineEnding::of_system).as_str();
        let mut edits: Vec<TextEdit> = Vec::new();
        let mut inserted_length = 0_usize;
        let mut removed_length = 0_usize;
        for found in pattern.captures_iter(text) {
            if is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            let Range { start, end } = found.get_match().range();
            let new_text = replacement.for_match(&found, line_break);
            inserted_length = inserted_length.saturating_add(new_text.len());
            removed_length = removed_length.saturating_add(end.saturating_sub(start));
            if inserted_length > MAXIMUM_LENGTH {
                return Some(Err(TOO_LARGE.to_owned()));
            }
            edits.push(TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), new_text));
        }
        if !edits.is_empty() && text.len().saturating_sub(removed_length).saturating_add(inserted_length) > MAXIMUM_LENGTH {
            return Some(Err(TOO_LARGE.to_owned()));
        }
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
