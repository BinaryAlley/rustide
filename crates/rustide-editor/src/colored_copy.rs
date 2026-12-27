//! The [`ColoredCopy`] type.

use std::{borrow::Cow, ops::Range};

use rustide_syntax::Classification;
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::ClassificationMap;

/// What the editor copies, with what its text is colored by (EDITOR-145). It holds the text and the classifications as they were, which costs next to nothing,
/// so that going through them can be left to a background thread.
#[derive(Debug, Clone)]
pub struct ColoredCopy {
    /// The text that it is copied from.
    pub(crate) snapshot: TextSnapshot,
    /// The spans of the syntax pass.
    pub(crate) syntax: ClassificationMap,
    /// The spans of the semantic pass.
    pub(crate) semantic: ClassificationMap,
    /// The places that are copied, in the order of the text.
    pub(crate) ranges: Vec<Range<ByteOffset>>,
    /// Whether they are whole lines, after the last of which a line break is copied too.
    pub(crate) are_whole_lines: bool,
}

impl ColoredCopy {
    /// Returns the lines that are copied, each in pieces with what they are classified as, without their line breaks. The lines of one place follow those of
    /// the one before, as they do in the plain text.
    pub fn lines(&self) -> Vec<Vec<(Cow<'_, str>, Option<Classification>)>> {
        let after_last = self.are_whole_lines.then(Vec::new);
        self.ranges
            .iter()
            .flat_map(|range| {
                let (first, last) = (self.snapshot.line_of(range.start).get(), self.snapshot.line_of(range.end).get());
                (first..=last).map(LineIndex::new).map(|line| self.pieces(line, range))
            })
            .chain(after_last)
            .collect()
    }

    /// Returns the pieces of `line` that are in `copied`.
    fn pieces(&self, line: LineIndex, copied: &Range<ByteOffset>) -> Vec<(Cow<'_, str>, Option<Classification>)> {
        let line_start = self.snapshot.line_start(line).unwrap_or_default();
        let end = self.snapshot.line_end(line).unwrap_or_default().min(copied.end);
        let mut place = line_start.max(copied.start);
        let mut pieces = Vec::new();
        let mut push = |range: Range<ByteOffset>, classification: Option<Classification>| {
            if range.start < range.end
                && let Ok(text) = self.snapshot.text_in(range)
            {
                pieces.push((text, classification));
            }
        };
        for span in self.syntax.colored_with(&self.semantic, line) {
            let in_text = |offset: ByteOffset| ByteOffset::new(line_start.get().saturating_add(offset.get())).min(end);
            let start = in_text(span.range.start).max(place);
            let stop = in_text(span.range.end).max(start);
            push(place..start, None);
            push(start..stop, Some(span.classification));
            place = stop;
        }
        push(place..end, None);
        pieces
    }
}
