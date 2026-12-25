//! The [`TextError`] type.

use crate::{ByteOffset, LineIndex, TextVersion};

/// Why a text operation was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    /// The range starts after it ends.
    #[error("range start {start} is after its end {end}")]
    InvertedRange {
        /// The start of the rejected range.
        start: ByteOffset,
        /// The end of the rejected range.
        end: ByteOffset,
    },
    /// The range reaches past the end of the text.
    #[error("range end {end} is past the end of the text at {length}")]
    OutOfBounds {
        /// The end of the rejected range.
        end: ByteOffset,
        /// The length of the text.
        length: ByteOffset,
    },
    /// The offset falls inside a multi-byte character.
    #[error("offset {offset} is not on a character boundary")]
    NotCharacterBoundary {
        /// The rejected offset.
        offset: ByteOffset,
    },
    /// Two edits of one change overlap or are out of order.
    #[error("edits overlap or are out of order at {offset}")]
    OverlappingEdits {
        /// Where the later edit starts before the earlier one ends.
        offset: ByteOffset,
    },
    /// The version is not one this buffer has had.
    #[error("version {version} is not known to this buffer, which is at {current}")]
    UnknownVersion {
        /// The rejected version.
        version: TextVersion,
        /// The buffer's current version.
        current: TextVersion,
    },
    /// The change was worked out for another version of the text than the current one.
    #[error("the change is one of version {version}, but the text is at {current}")]
    OtherVersion {
        /// The version that the change belongs to.
        version: TextVersion,
        /// The buffer's current version.
        current: TextVersion,
    },
    /// The bytes are not valid UTF-8 text.
    #[error("the file is not UTF-8 text: invalid bytes at {offset}")]
    InvalidUtf8 {
        /// The first byte that is not valid UTF-8.
        offset: ByteOffset,
    },
    /// The bytes are not valid UTF-16 text.
    #[error("the file is not valid UTF-16 text")]
    InvalidUtf16,
    /// The bytes are not text in the encoding of the system, or not text that would be written as the same bytes.
    #[error("the file is neither UTF-8 nor {encoding} text that can be read without loss")]
    NotInCodePage {
        /// The name of the encoding.
        encoding: &'static str,
    },
    /// The encoding does not have a character of the text.
    #[error("{encoding} has no character {character:?}, which is in line {}", .line.get().saturating_add(1))]
    MissingCharacter {
        /// The character.
        character: char,
        /// The first line that has it.
        line: LineIndex,
        /// The name of the encoding.
        encoding: &'static str,
    },
}
