//! The [`DeclaredName`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// A type or a member that a text declares, above which the editor says how often it is used (REFHINT-001).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredName {
    /// Where the declaration begins, behind its attributes and its documentation.
    pub start: ByteOffset,
    /// Its name.
    pub name: Range<ByteOffset>,
}
