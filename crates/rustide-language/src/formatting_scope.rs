//! The [`FormattingScope`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// Which code [`crate::LanguageDocument::format`] formats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormattingScope {
    /// The whole text.
    Document,
    /// The code in a range, such as what is selected.
    Range(Range<ByteOffset>),
    /// The text in a range that was pasted just now.
    Pasted(Range<ByteOffset>),
    /// What belongs to the character that was typed last, which the language decides.
    Typed {
        /// The character, which is `\n` for Enter.
        character: char,
        /// The place directly behind it; for Enter the caret's, behind the indentation of the new line.
        end: ByteOffset,
    },
}
