//! The [`FormattingTrigger`] type.

/// What the user did to the text, after which a language may format some of it without being asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormattingTrigger {
    /// Typed a character.
    Typed(char),
    /// Pressed Enter between a `{` and its `}`, with at most spaces and tabs beside the caret.
    NewLineBetweenBraces,
    /// Pasted text.
    Pasted,
}
