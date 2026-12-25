//! The [`InvisibleCharacters`] type.

/// Which of the characters that cannot be seen by themselves an editor shows (specs/editor/invisible-characters.md). By itself a model shows none of them; an
/// editor on screen goes by the settings of the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct InvisibleCharacters {
    /// Whether spaces and tabs have marks (INVISCHAR-001).
    pub should_show_white_space: bool,
    /// Whether the characters that turn the direction of text have placeholders, and all text is drawn in the order it has (INVISCHAR-010, INVISCHAR-012).
    pub should_show_bidirectional_controls: bool,
    /// Whether the characters without a width have placeholders (INVISCHAR-020).
    pub should_show_zero_width: bool,
}
