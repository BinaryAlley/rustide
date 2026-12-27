//! How a rectangle that was copied as one box is pasted (EDITOR-144).

use rustide_text::{ByteOffset, LineIndex, TextEdit};

use crate::{
    CopiedText, EditorError, EditorModel, Selection, Selections,
    caret_navigation::{offset_at_visual_column, visual_column},
    undo_history::EditRecord,
};

impl EditorModel {
    /// Pastes `copied`, the lines of a box, as a box: each on a line of its own, from the caret down, in the caret's column. Lines that end before that column
    /// are filled up with spaces, and lines that the text does not have are added. A box that is selected goes away for it. Several carets that are no box get
    /// what [`Self::paste`] gives them (EDITOR-101).
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::EditRejected`] when the buffer rejects the edit.
    pub fn paste_box(&mut self, copied: &CopiedText) -> Result<(), EditorError> {
        if !self.selections().is_single() && !self.has_box() {
            return self.paste(copied);
        }
        let edits = self.box_edits(&copied.text);
        let Some(last) = edits.last() else { return Ok(()) };
        let (last_start, last_length) = (last.range.start.get(), last.text.len());
        let before = edits.iter().rev().skip(1);
        let (removed, inserted) = before.fold((0_usize, 0_usize), |(removed, inserted), edit| {
            let length = edit.range.end.get().saturating_sub(edit.range.start.get());
            (removed.saturating_add(length), inserted.saturating_add(edit.text.len()))
        });
        let caret = ByteOffset::new(last_start.saturating_add(inserted).saturating_sub(removed).saturating_add(last_length));
        let changing = edits.into_iter().filter(|edit| !edit.range.is_empty() || !edit.text.is_empty()).collect();
        self.apply_edits(changing, EditRecord::step("Paste"), |_| Selections::new(Selection::caret(caret)))
    }

    /// Returns the edits that put each line of `text` in its place, in the order of the text.
    fn box_edits(&self, text: &str) -> Vec<TextEdit> {
        let (snapshot, layout) = (self.snapshot(), self.settings().column_layout());
        let text = self.line_ending().apply_to(text);
        let rows: Vec<&str> = text.split(self.line_ending().as_str()).collect();
        let width = rows.iter().map(|row| row.chars().count()).max().unwrap_or_default();
        // A row that is shorter than the others is filled up where text follows it, so that this stays in one column.
        let filled = |row: &str, end: ByteOffset| {
            let has_text_behind = snapshot.line_end(snapshot.line_of(end)).is_some_and(|line_end| line_end > end);
            let missing = if has_text_behind { width.saturating_sub(row.chars().count()) } else { 0 };
            format!("{row}{}", " ".repeat(missing))
        };
        let carets = self.selections().carets();
        let column = carets.first().map_or(0, |caret| visual_column(&snapshot, caret.selection.start(), layout).saturating_add(caret.start_virtual_columns()));
        let mut edits: Vec<TextEdit> = Vec::with_capacity(rows.len().max(carets.len()));
        for (index, caret) in carets.iter().enumerate() {
            edits.push(match rows.get(index) {
                Some(row) => {
                    let (range, fill) = self.place_to_type(&snapshot, caret);
                    let row = filled(row, range.end);
                    TextEdit::new(range, format!("{fill}{row}"))
                }
                None => TextEdit::new(caret.selection.range(), String::new()),
            });
        }
        let below = carets.last().map_or(0, |caret| snapshot.line_of(caret.selection.end()).get().saturating_add(1));
        let mut added = String::new();
        for (index, row) in rows.iter().skip(carets.len()).enumerate() {
            let line = LineIndex::new(below.saturating_add(index));
            if let Some(line_end) = snapshot.line_end(line).filter(|_| line.get() < snapshot.line_count()) {
                let place = offset_at_visual_column(&snapshot, line, column, layout);
                let missing = column.saturating_sub(visual_column(&snapshot, line_end, layout));
                edits.push(TextEdit::insert(place, format!("{}{}", " ".repeat(missing), filled(row, place))));
            } else {
                added.push_str(self.line_ending().as_str());
                added.push_str(&" ".repeat(column));
                added.push_str(row);
            }
        }
        if !added.is_empty() {
            match edits.last_mut().filter(|edit| edit.range.end == snapshot.length()) {
                Some(last) => last.text.push_str(&added),
                None => edits.push(TextEdit::insert(snapshot.length(), added)),
            }
        }
        edits
    }
}
