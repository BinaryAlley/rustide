//! The [`NamedValue`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

/// What the first name of a [`NamedValue`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedValueRoot {
    /// A variable or a parameter of the function that the name stands in or of one around it, or the object that the code belongs to.
    Variable,
    /// No variable there has the name, so it can only be that of a member of the object that the code belongs to.
    Member,
}

/// An expression in a text that names a value of the program and calls nothing by itself, such as `basket.Label` (VARIABLES-101).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedValue {
    /// Where the expression stands.
    pub range: Range<ByteOffset>,
    /// The names in it, first the outermost: `basket` and `Label`.
    pub names: Vec<String>,
    /// What the first name stands for.
    pub root: NamedValueRoot,
}
