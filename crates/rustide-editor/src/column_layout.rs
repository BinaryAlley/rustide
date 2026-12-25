//! The [`ColumnLayout`] type.

use crate::{InvisibleCharacters, Placeholder};

/// How many columns each character of a line takes: how far a tab reaches, and which characters have a placeholder in their place. Everything that is drawn or
/// found by columns goes by the layout of its editor, [`crate::EditorSettings::column_layout`] (INVISCHAR-031). A tab size alone is a layout without
/// placeholders, for texts outside an editor and for what is written into a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColumnLayout {
    /// How many columns a tab goes to the next multiple of.
    tab_size: usize,
    /// Whether the characters that turn the direction of text have placeholders (INVISCHAR-010).
    marks_bidirectional_controls: bool,
    /// Whether the characters without a width have placeholders (INVISCHAR-020).
    marks_zero_width: bool,
}

impl ColumnLayout {
    /// The first character that can have a placeholder.
    const FIRST_WITH_PLACEHOLDER: char = '\u{34f}';

    /// Creates the layout of a text with tabs of `tab_size` columns, which shows the characters that `shown` says.
    pub const fn new(tab_size: usize, shown: InvisibleCharacters) -> Self {
        Self { tab_size, marks_bidirectional_controls: shown.should_show_bidirectional_controls, marks_zero_width: shown.should_show_zero_width }
    }

    /// Returns how many columns a tab goes to the next multiple of, at least one.
    pub(crate) const fn tab_size(self) -> usize {
        if self.tab_size == 0 { 1 } else { self.tab_size }
    }

    /// Returns what is drawn in place of `character`, or `None` when it is drawn itself.
    pub const fn placeholder_of(self, character: char) -> Option<Placeholder> {
        // Nearly every character of a source file ends here.
        if (character as u32) < (Self::FIRST_WITH_PLACEHOLDER as u32) {
            return None;
        }
        if (self.marks_bidirectional_controls && turns_direction(character)) || (self.marks_zero_width && has_no_width(character)) {
            Some(Placeholder::new(character))
        } else {
            None
        }
    }
}

impl From<usize> for ColumnLayout {
    fn from(tab_size: usize) -> Self {
        Self::new(tab_size, InvisibleCharacters::default())
    }
}

/// Returns whether `character` turns the direction of the text around it (INVISCHAR-010).
const fn turns_direction(character: char) -> bool {
    matches!(character, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Returns whether `character` takes no room of its own and does not turn the direction of text (INVISCHAR-020).
const fn has_no_width(character: char) -> bool {
    matches!(
        character,
        '\u{34f}' | '\u{180e}' | '\u{200b}'..='\u{200d}' | '\u{2060}'..='\u{2064}' | '\u{206a}'..='\u{206f}' | '\u{feff}' | '\u{e0001}' | '\u{e0020}'..='\u{e007f}'
    )
}

#[cfg(test)]
#[path = "../tests/unit/column_layout.rs"]
mod tests;
