//! The [`MergeSide`] type.

/// One of the two versions that a [`crate::LineMerge`] brings together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeSide {
    /// The version that comes in from elsewhere.
    Incoming,
    /// The version that the user works on.
    Current,
}

impl MergeSide {
    /// Returns the side of the other version.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Incoming => Self::Current,
            Self::Current => Self::Incoming,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/merge_side.rs"]
mod tests;
