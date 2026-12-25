//! The [`UnnecessaryCode`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// A piece of a document that does nothing, so that it is faded (SYNTAX-085).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnnecessaryCode {
    /// Where the piece is.
    pub range: Range<ByteOffset>,
    /// What it is.
    pub kind: UnnecessaryCodeKind,
}

/// What a piece of [`UnnecessaryCode`] is (SYNTAX-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnnecessaryCodeKind {
    /// A directive that brings in names which nothing in the file needs.
    UnusedUsing,
    /// A cast without which the program does the same.
    RedundantCast,
    /// A `this` without which the name behind it means the same.
    UnneededThis,
    /// A statement that can never run.
    UnreachableStatement,
}
