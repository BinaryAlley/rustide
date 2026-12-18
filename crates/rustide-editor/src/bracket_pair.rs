//! The [`BracketPair`] type.

use rustide_text::{ByteOffset, TextSnapshot};

use crate::{ClassificationMap, Selection};

/// The characters after which typing an opening character also inserts its closer (EDITOR-124), besides white space and
/// the end of a line.
const CLOSING_CHARACTERS: [char; 5] = [')', ']', '}', ';', ','];

/// The classifications, and the kinds of them, inside which typing pairs nothing (EDITOR-124).
const UNPAIRED_CLASSIFICATIONS: [&str; 3] = ["comment", "string", "inactive"];

/// The classifications, and the kinds of them, that reach to the end of their line, so a caret at that end is still
/// inside them (EDITOR-124).
const LINE_ENDING_CLASSIFICATIONS: [&str; 2] = ["comment", "inactive"];

/// An opening character whose closer the editor inserts with it (EDITOR-124 to EDITOR-128), such as `(` and `)`, or a
/// quote, whose closer is the same character. This is the extension point of automatic closing: a language gives the
/// editor its pairs, and the editor does the rest. A language without pairs gets no automatic closing; with a `{` `}`
/// pair, Enter between those braces also opens a block (EDITOR-127).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BracketPair {
    /// The character typed that opens the pair.
    pub open: char,
    /// The character inserted after it, which closes the pair.
    pub close: char,
}

impl BracketPair {
    /// Returns whether the pair's two characters are the same, as for quotes.
    pub(crate) const fn is_quote(self) -> bool {
        self.open == self.close
    }
}

/// A pair the editor inserted while typing, remembered while a caret stays between its characters (EDITOR-125,
/// EDITOR-126).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InsertedPair {
    /// Where the opening character is.
    pub(crate) open: ByteOffset,
    /// Where the closer is.
    pub(crate) close: ByteOffset,
    /// The pair's characters.
    pub(crate) pair: BracketPair,
}

impl InsertedPair {
    /// Returns where the text after the closer starts.
    pub(crate) const fn end(self) -> ByteOffset {
        ByteOffset::new(self.close.get().saturating_add(self.pair.close.len_utf8()))
    }

    /// Returns whether `caret` stands right between the two characters, with nothing between them.
    pub(crate) const fn is_empty_at(self, caret: ByteOffset) -> bool {
        self.close.get() == caret.get() && self.open.get().saturating_add(self.pair.open.len_utf8()) == caret.get()
    }
}

/// Returns whether typing the opening character of `pair` at `caret`, an empty selection, also inserts its closer: the
/// text after the caret allows it, a quote does not follow a letter or digit, and `classifications` do not put the
/// caret inside a comment, a string or inactive code (EDITOR-124).
pub(crate) fn inserts_closer(pair: BracketPair, snapshot: &TextSnapshot, caret: ByteOffset, classifications: &ClassificationMap) -> bool {
    let allows_closer = snapshot.character_after(caret).is_none_or(|next| next.is_whitespace() || CLOSING_CHARACTERS.contains(&next));
    let follows_word = pair.is_quote() && snapshot.character_before(caret).is_some_and(char::is_alphanumeric);
    allows_closer && !follows_word && !is_inside_unpaired_text(snapshot, caret, classifications)
}

/// Returns whether typing an opening character over `selection`, a non-empty selection, puts the pair around it rather
/// than replacing it: whatever surrounds the selection, unless `classifications` put its start inside a comment, a
/// string or inactive code (EDITOR-124).
pub(crate) fn wraps_selection(snapshot: &TextSnapshot, selection: Selection, classifications: &ClassificationMap) -> bool {
    !is_inside_unpaired_text(snapshot, selection.start(), classifications)
}

/// Returns whether `caret` is inside a comment, a string, a character literal or inactive code, as the syntax
/// classifications tell: when the characters before and after it both belong to one, or when the character before it
/// belongs to a comment or inactive code and the line ends at the caret. Without classifications it is outside.
fn is_inside_unpaired_text(snapshot: &TextSnapshot, caret: ByteOffset, classifications: &ClassificationMap) -> bool {
    let Some(before) = snapshot.character_before(caret) else { return false };
    let Some(before_kind) = unpaired_kind_at(snapshot, ByteOffset::new(caret.get().saturating_sub(before.len_utf8())), classifications) else {
        return false;
    };
    let line_ends_at_caret = snapshot.line_end(snapshot.line_of(caret)) == Some(caret);
    if line_ends_at_caret {
        return LINE_ENDING_CLASSIFICATIONS.contains(&before_kind);
    }
    unpaired_kind_at(snapshot, caret, classifications) == Some(before_kind)
}

/// Returns the kind, among [`UNPAIRED_CLASSIFICATIONS`], of the classification of the character at `offset`, if it has
/// one of those.
fn unpaired_kind_at(snapshot: &TextSnapshot, offset: ByteOffset, classifications: &ClassificationMap) -> Option<&'static str> {
    let line = snapshot.line_of(offset);
    let from_line_start = offset.get().saturating_sub(snapshot.line_start(line)?.get());
    let span = classifications.spans_on_line(line).iter().find(|span| span.range.start.get() <= from_line_start && from_line_start < span.range.end.get())?;
    let kind = span.classification.name().split('.').next()?;
    UNPAIRED_CLASSIFICATIONS.iter().copied().find(|unpaired| *unpaired == kind)
}
