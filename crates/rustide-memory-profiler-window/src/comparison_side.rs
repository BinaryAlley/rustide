//! The [`ComparisonSide`] type.

/// One of the two snapshots of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComparisonSide {
    /// The older one.
    Before,
    /// The newer one.
    After,
}

impl ComparisonSide {
    /// Returns what commands call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }

    /// Returns the side that commands call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [Self::Before, Self::After].into_iter().find(|side| side.name() == name)
    }
}
