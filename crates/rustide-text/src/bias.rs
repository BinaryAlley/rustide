//! The [`Bias`] type.

/// Which side of an insertion a mapped position keeps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bias {
    /// The position stays before text inserted at it.
    Left,
    /// The position moves after text inserted at it.
    Right,
}
