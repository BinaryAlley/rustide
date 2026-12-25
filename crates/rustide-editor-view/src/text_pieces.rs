//! Cutting the text of a row into pieces that are drawn one after the other, so that no text of a file is drawn in another order than it has (INVISCHAR-012 in
//! specs/editor/invisible-characters.md).

use std::{iter, ops::Range};

use gpui::TextRun;
use rustide_editor::InvisibleCharacters;

/// The order in which the text of a row is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextOrder {
    /// The order that it has in the file (INVISCHAR-012).
    OfFile,
    /// The order that its letters, and the characters that turn its direction, ask for (INVISCHAR-013).
    OfLanguage,
}

impl TextOrder {
    /// Returns the order in which an editor draws that shows the characters that `shown` says.
    pub(crate) const fn of(shown: InvisibleCharacters) -> Self {
        if shown.should_show_bidirectional_controls { Self::OfFile } else { Self::OfLanguage }
    }

    /// Returns the pieces in which `text`, a row as it is drawn, is drawn one after the other.
    pub(crate) fn pieces(self, text: &str) -> Vec<Range<usize>> {
        match self {
            Self::OfFile => pieces_in_order(text),
            Self::OfLanguage => iter::once(0..text.len()).filter(|piece| !piece.is_empty()).collect(),
        }
    }
}

/// Returns the parts of `runs`, which together color a text, that color its bytes `piece`.
pub(crate) fn runs_within(runs: &[TextRun], piece: &Range<usize>) -> Vec<TextRun> {
    let mut end = 0_usize;
    let parts = runs.iter().map(|run| {
        let start = end;
        end = end.saturating_add(run.len);
        TextRun { len: end.min(piece.end).saturating_sub(start.max(piece.start)), ..run.clone() }
    });
    parts.filter(|run| run.len > 0).collect()
}

/// Returns the pieces of `text`, a row as it is drawn, by their bytes, in order and together all of it: every unbroken run of letters that are written from
/// right to left, and what is between these. A text without such letters is one piece, an empty one has none.
///
/// What draws text puts words of such letters, and all that stands between two of them, in the order of the language, which moves operators and names of code.
/// Within one piece there is nothing to move, since all of it goes the same way.
pub(crate) fn pieces_in_order(text: &str) -> Vec<Range<usize>> {
    if text.is_ascii() {
        return iter::once(0..text.len()).filter(|piece| !piece.is_empty()).collect();
    }
    let mut pieces: Vec<Range<usize>> = Vec::new();
    let mut is_last_leftward = None;
    for (start, character) in text.char_indices() {
        let end = start.saturating_add(character.len_utf8());
        let is_leftward = is_written_leftward(character);
        match pieces.last_mut().filter(|_| is_last_leftward == Some(is_leftward)) {
            Some(piece) => piece.end = end,
            None => pieces.push(start..end),
        }
        is_last_leftward = Some(is_leftward);
    }
    pieces
}

/// Returns whether `character` belongs to a script that is written from right to left: the blocks that the Unicode standard sets aside for these.
const fn is_written_leftward(character: char) -> bool {
    matches!(
        character,
        '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}'
    )
}

#[cfg(test)]
#[path = "../tests/unit/text_pieces.rs"]
mod tests;
