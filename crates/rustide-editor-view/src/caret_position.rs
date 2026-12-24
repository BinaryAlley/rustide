//! The caret position in the bottom bar (EDITOR-046): its text, and the longest one that a document can have.

use crate::text_room::all_nines;

/// Returns the longest caret position in a document of `line_count` lines whose widest line spans `widest_columns` columns (EDITOR-136).
pub(crate) fn longest_caret_position(line_count: usize, widest_columns: usize) -> String {
    caret_position_text(all_nines(line_count), all_nines(widest_columns.saturating_add(1)))
}

/// Returns the text for a caret in the line `line` before the character `character`, both counted from 1.
pub(crate) fn caret_position_text(line: usize, character: usize) -> String {
    format!("Ln: {line}   Ch: {character}")
}
