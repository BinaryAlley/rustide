//! The [`TextTidying`] type.

use crate::{ByteOffset, LineEnding, TextEdit, TextSnapshot};

/// What saving a document does to its text, because the conventions of its project ask for it (CONVENTION-040 to CONVENTION-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextTidying {
    /// Whether the spaces and tabs at the ends of lines go.
    pub trims_trailing_white_space: bool,
    /// Whether the text ends with a line break; `None` leaves it as it is.
    pub final_line_break: Option<FinalLineBreak>,
}

/// How a text ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalLineBreak {
    /// With a line break, of this kind when there is none yet.
    Present(LineEnding),
    /// Without line breaks.
    Absent,
}

impl TextTidying {
    /// Returns the edits that do this to `snapshot`, in order, while the ends of the selections stand at `carets`. Nothing goes that stands before one of them
    /// in its line, nor a line in which one stands. This takes time in proportion to the length of the text.
    pub fn edits(self, snapshot: &TextSnapshot, carets: &[ByteOffset]) -> Vec<TextEdit> {
        let text = snapshot.to_text();
        let mut ends: Vec<usize> = carets.iter().map(|caret| caret.get()).collect();
        ends.sort_unstable();
        let mut edits = Vec::new();
        let mut start = 0_usize;
        for line in text.split_inclusive(['\n', '\r']) {
            let end = start.saturating_add(line.trim_end_matches(['\n', '\r']).len());
            if self.trims_trailing_white_space {
                let kept = after_carets(start.saturating_add(line.trim_end_matches([' ', '\t', '\n', '\r']).len()), end, &ends);
                if kept < end {
                    edits.push(deletion(kept, end));
                }
            }
            start = start.saturating_add(line.len());
        }
        match self.final_line_break {
            Some(FinalLineBreak::Present(line_ending)) => add_final_break(&text, line_ending, &mut edits),
            Some(FinalLineBreak::Absent) => self.remove_final_breaks(&text, &ends, &mut edits),
            None => {}
        }
        edits
    }

    /// Lets `edits` of `text` take the line breaks at its end away, but none before the last of `ends`.
    fn remove_final_breaks(self, text: &str, ends: &[usize], edits: &mut Vec<TextEdit>) {
        let is_removed = |character: char| matches!(character, '\n' | '\r') || (self.trims_trailing_white_space && matches!(character, ' ' | '\t'));
        let kept = after_carets(text.trim_end_matches(is_removed).len(), text.len(), ends);
        if kept < text.len() {
            edits.retain(|edit| edit.range.start.get() < kept);
            edits.push(deletion(kept, text.len()));
        }
    }
}

/// Lets `edits` of `text`, which take white space away, end it with `line_ending`, unless its last line is empty then.
fn add_final_break(text: &str, line_ending: LineEnding, edits: &mut Vec<TextEdit>) {
    let last_line = text.rfind(['\n', '\r']).map_or(0, |position| position.saturating_add(1));
    let trimmed = edits.pop_if(|edit| edit.range.end.get() == text.len());
    let end = trimmed.as_ref().map_or(text.len(), |edit| edit.range.start.get());
    if end > last_line {
        edits.push(TextEdit::new(ByteOffset::new(end)..ByteOffset::new(text.len()), line_ending.as_str()));
    } else {
        edits.extend(trimmed);
    }
}

/// Returns `kept`, or the last of the sorted `ends` when that is behind it and not behind `end`.
fn after_carets(kept: usize, end: usize, ends: &[usize]) -> usize {
    let count = ends.partition_point(|caret| *caret <= end);
    let last = count.checked_sub(1).and_then(|index| ends.get(index)).copied();
    last.map_or(kept, |caret| caret.max(kept))
}

/// Returns the edit that deletes from `start` to `end`.
fn deletion(start: usize, end: usize) -> TextEdit {
    TextEdit::delete(ByteOffset::new(start)..ByteOffset::new(end))
}

#[cfg(test)]
#[path = "../tests/unit/text_tidying.rs"]
mod tests;
