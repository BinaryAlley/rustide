//! The [`FormattedCode`] type.

use rustide_text::{TextEdit, TextVersion};

/// The edits that format code of a document. They change nothing but white space, except as a part of [`crate::OrganizedImports`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedCode {
    /// The version of the text that the edits are for.
    pub version: TextVersion,
    /// The edits, in order and without overlaps, in the offsets of that version. There are none when nothing has to change.
    pub edits: Vec<TextEdit>,
}
