//! The [`shown_text`] function.

use std::{iter, ops::Range};

use rustide_editor::{ShownCharacter, shown_characters};
use rustide_user_interface::OUTPUT_TAB_SIZE;

/// Returns what is shown of `text`, a line of an output, in the columns `columns`, as the editor shows it: a tab as the spaces up to the next multiple of four
/// columns, and any other control character as a replacement character (OUTPUT-045). What follows these columns is not looked at.
pub fn shown_text(text: &str, columns: Range<usize>) -> String {
    shown_characters(text, columns, OUTPUT_TAB_SIZE).flat_map(|ShownCharacter { glyph, count, .. }| iter::repeat_n(glyph, count)).collect()
}
