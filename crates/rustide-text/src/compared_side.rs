//! The [`ComparedSide`] type.

/// One of the two texts of a [`crate::TextComparison`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComparedSide {
    /// The older text, whose lines are removed.
    Left,
    /// The newer text, whose lines are added.
    Right,
}
