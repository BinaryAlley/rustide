//! The [`ShownCharacter`] type.

/// A character of a line as it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownCharacter {
    /// The byte where the character starts in the line, or the name that it is a letter of when another name is drawn in the place of one.
    pub offset: usize,
    /// The first column it is shown in.
    pub column: usize,
    /// What is drawn for it.
    pub glyph: char,
    /// How often that is drawn: more than once for a tab.
    pub count: usize,
}
