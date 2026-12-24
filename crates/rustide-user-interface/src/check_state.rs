//! The [`CheckState`] type.

/// What a check box says of the things that it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckState {
    /// All of them are chosen.
    Checked,
    /// None of them is.
    Unchecked,
    /// Some are and others are not.
    Mixed,
}

impl CheckState {
    /// Returns the state of the box for `total` things of which `chosen` are chosen. With nothing to choose it is unchecked.
    pub const fn of(chosen: usize, total: usize) -> Self {
        if chosen == 0 {
            Self::Unchecked
        } else if chosen < total {
            Self::Mixed
        } else {
            Self::Checked
        }
    }
}
