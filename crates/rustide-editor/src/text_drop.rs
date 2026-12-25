//! Selected text that is dropped at another place, as when it is dragged there (specs/editor/text-drag.md).

use std::ops::Range;

use rustide_text::{Bias, ByteOffset, TextEdit};

use crate::{EditorError, EditorModel, Selection, Selections, caret_navigation::previous_boundary, undo_history::EditRecord};

/// What becomes of selected text that is dropped at another place (TEXTDRAG-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextTransfer {
    /// It goes there and is gone where it was.
    Move,
    /// It stays where it was, and a copy goes there.
    Copy,
}

impl TextTransfer {
    /// Returns what the step is called that this is to undo (TEXTDRAG-024).
    const fn step_name(self) -> &'static str {
        match self {
            Self::Move => "Move Selected Text",
            Self::Copy => "Copy Selected Text",
        }
    }
}

impl EditorModel {
    /// Returns where the selected text is, piece by piece in the order of the text, without the carets that select nothing.
    pub fn selected_ranges(&self) -> Vec<Range<ByteOffset>> {
        self.selections().all().filter(|selection| !selection.is_empty()).map(|selection| selection.range()).collect()
    }

    /// Returns where text goes that is dropped at `offset`: before the character that this is in, of which a CRLF line break is one (TEXTDRAG-041).
    pub fn place_to_drop_at(&self, offset: ByteOffset) -> ByteOffset {
        let snapshot = self.snapshot();
        let place = snapshot.floor_to_character(offset);
        let is_inside_line_break = snapshot.character_before(place) == Some('\r') && snapshot.character_after(place) == Some('\n');
        if is_inside_line_break { previous_boundary(&snapshot, ByteOffset::new(place.get().saturating_add(1))) } else { place }
    }

    /// Returns whether text that is dropped at `place` is dropped into the selection itself, which changes nothing (TEXTDRAG-022). The two edges of a single
    /// selection count as inside when the text is moved.
    pub fn is_in_selection(&self, place: ByteOffset, transfer: TextTransfer) -> bool {
        let selected = self.selected_ranges();
        let has_edges_inside = selected.len() == 1 && transfer == TextTransfer::Move;
        selected.iter().any(|range| (range.start < place && place < range.end) || (has_edges_inside && (place == range.start || place == range.end)))
    }

    /// Puts `text` in at `place` with the line breaks of this document and selects it, the caret at its end, and takes out `taken`, the pieces of this document
    /// that it was moved from, in the order of the text. That is one step to undo, called as `transfer` says (TEXTDRAG-020, TEXTDRAG-021, TEXTDRAG-024).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when `place` is outside the text, inside a character or inside a piece of `taken`; nothing changes then.
    pub fn drop_text(&mut self, text: &str, taken: &[Range<ByteOffset>], place: ByteOffset, transfer: TextTransfer) -> Result<(), EditorError> {
        let dropped = self.line_ending().apply_to(text);
        let length = dropped.len();
        let pieces_before = taken.partition_point(|range| range.start < place);
        let removed_before: usize = taken.iter().take(pieces_before).map(|range| range.end.get().saturating_sub(range.start.get())).sum();
        let mut edits: Vec<TextEdit> = taken.iter().cloned().map(TextEdit::delete).collect();
        edits.insert(pieces_before, TextEdit::insert(place, dropped));
        let start = place.get().saturating_sub(removed_before);
        let selection = Selection::new(ByteOffset::new(start), ByteOffset::new(start.saturating_add(length)));
        self.apply_edits(edits, EditRecord::step(transfer.step_name()), |_| Selections::new(selection))
    }

    /// Takes the selected text out after it was moved to another document, as one step to undo, and leaves a caret where each piece was (TEXTDRAG-024).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn remove_moved_text(&mut self) -> Result<(), EditorError> {
        let taken = self.selected_ranges();
        let version = self.version();
        let edits = taken.iter().cloned().map(TextEdit::delete).collect();
        self.apply_edits(edits, EditRecord::step(TextTransfer::Move.step_name()), |buffer| {
            let carets = taken.iter().map(|range| Selection::caret(buffer.map_offset(range.start, version, Bias::Left).unwrap_or(range.start)));
            Selections::from_selections(carets, 0)
        })
    }
}
