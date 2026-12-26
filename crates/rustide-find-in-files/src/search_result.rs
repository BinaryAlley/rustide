//! The [`SearchResult`] type.

use std::{ops::Range, path::PathBuf};

use rustide_user_interface::LineFiles;
use rustide_workspace::SourcePosition;

use crate::line_cursor::LineCursor;

/// The most characters of a line that a result shows (FINDFILES-041).
const MAXIMUM_SHOWN_LENGTH: usize = 10_000;

/// How many characters of a line that is cut are shown before its first match.
const SHOWN_BEFORE_MATCH: usize = 2_500;

/// The bytes of memory that a result takes beside its text and its highlights, about.
const SIZE_OF_A_RESULT: usize = 100;

/// The bytes of memory that a highlight takes.
const SIZE_OF_A_HIGHLIGHT: usize = 16;

/// The first of the characters that are about twice as wide as others in a font for source code: Hangul, and behind it those of the other East Asian scripts.
const FIRST_WIDE: char = '\u{1100}';

/// A line in which at least one match begins, as the list shows it (FINDFILES-033, FINDFILES-041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchResult {
    /// Where the first match begins.
    pub(crate) position: SourcePosition,
    /// The line without the white space at its beginning, or the part of it around the first match when it is long.
    pub(crate) text: Box<str>,
    /// Whether `text` is only a part of the line.
    pub(crate) is_cut: bool,
    /// The parts of `text` that match, in bytes.
    pub(crate) highlights: Vec<Range<usize>>,
    /// About how wide `text` is, in letters of a font whose letters are all as wide.
    pub(crate) width: usize,
    /// The offset at which `text` begins in the text of the file.
    start: usize,
    /// The file that the line is about, when it is one of a tool window that says so (OUTPUT-063).
    pub(crate) file: Option<PathBuf>,
}

impl SearchResult {
    /// Creates the result for the line at which `line` stands, whose first match is `found`.
    pub(crate) fn new(line: &LineCursor<'_>, found: &Range<usize>) -> Self {
        let whole = line.line();
        let first = found.start.saturating_sub(line.start()).min(whole.len());
        let indentation = whole.len().saturating_sub(whole.trim_start().len());
        // The white space at the beginning is shown when it was searched for.
        let trimmed_start = if first < indentation { 0 } else { indentation };
        let trimmed = whole.get(trimmed_start..).unwrap_or_default();
        let cut = cut_around(trimmed, first.saturating_sub(trimmed_start));
        let part = cut.clone().unwrap_or(0..trimmed.len());
        let text = trimmed.get(part.clone()).unwrap_or_default();
        let mut result = Self {
            position: line.position_of(found.start),
            width: width_of(text),
            text: text.into(),
            is_cut: cut.is_some(),
            highlights: Vec::new(),
            start: line.start().saturating_add(trimmed_start).saturating_add(part.start),
            file: None,
        };
        // A match that begins in the line break is shown too, as an empty one at the end of the line.
        result.highlights.push(result.highlight_of(found));
        result
    }

    /// Adds the highlight of another match that begins in the line, unless it lies outside the part that is shown.
    pub(crate) fn add_match(&mut self, found: &Range<usize>) {
        let highlight = self.highlight_of(found);
        let is_empty_inside = found.is_empty() && (self.start..=self.start.saturating_add(self.text.len())).contains(&found.start);
        if !highlight.is_empty() || is_empty_inside {
            self.highlights.push(highlight);
        }
    }

    /// Takes from `files` the file that the line is about.
    pub(crate) fn take_file(&mut self, files: &LineFiles) {
        self.file = usize::try_from(self.position.line).ok().and_then(|number| files.file_of(number.checked_sub(1)?));
    }

    /// Returns the offset of the first match in the text of the file, as far as it is in the part that is shown.
    pub(crate) fn first_match(&self) -> usize {
        self.start.saturating_add(self.highlights.first().map_or(0, |highlight| highlight.start))
    }

    /// Returns about how many bytes of memory the result takes.
    pub(crate) fn size(&self) -> usize {
        self.text.len().saturating_add(self.highlights.len().saturating_mul(SIZE_OF_A_HIGHLIGHT)).saturating_add(SIZE_OF_A_RESULT)
    }

    /// Returns the part of the shown text that the match `found` covers, which is empty when it covers none.
    fn highlight_of(&self, found: &Range<usize>) -> Range<usize> {
        let in_text = |offset: usize| offset.saturating_sub(self.start).min(self.text.len());
        in_text(found.start)..in_text(found.end)
    }
}

/// Returns about how wide `text` is, in letters of a font whose letters are all as wide. Those of East Asian scripts take the room of two.
pub(crate) fn width_of(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.chars().map(|character| if character < FIRST_WIDE { 1 } else { 2 }).sum() }
}

/// Returns the range of `line` that is shown for a first match at `first`, or `None` when it is short enough to be shown whole.
fn cut_around(line: &str, first: usize) -> Option<Range<usize>> {
    let end_after = |start: usize| line.get(start..)?.char_indices().nth(MAXIMUM_SHOWN_LENGTH).map(|(length, _)| start.saturating_add(length));
    let start_before =
        |end: usize, count: usize| line.get(..end).and_then(|before| before.char_indices().rev().take(count).last()).map_or(end, |(start, _)| start);
    end_after(0)?;
    let start = start_before(first, SHOWN_BEFORE_MATCH);
    Some(end_after(start).map_or_else(|| start_before(line.len(), MAXIMUM_SHOWN_LENGTH)..line.len(), |end| start..end))
}

#[cfg(test)]
#[path = "../tests/unit/search_result.rs"]
mod tests;
