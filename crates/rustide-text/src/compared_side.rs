//! The [`ComparedSide`] type.

/// One of the two texts of a [`crate::TextComparison`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComparedSide {
    /// The older text, whose lines are removed.
    Left,
    /// The newer text, whose lines are added.
    Right,
}

impl ComparedSide {
    /// Returns the side of the other text.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/compared_side.rs"]
mod tests;
