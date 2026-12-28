//! The [`UndoDirection`] type.

/// Which way to go through the steps of a history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UndoDirection {
    /// Taking steps back, the most recent one first.
    Undo,
    /// Making steps that were taken back again, the one taken back last first.
    Redo,
}

impl UndoDirection {
    /// Returns what a user calls going this way: "Undo" or "Redo".
    pub const fn word(self) -> &'static str {
        match self {
            Self::Undo => "Undo",
            Self::Redo => "Redo",
        }
    }

    /// Returns the other way to go.
    pub(crate) const fn opposite(self) -> Self {
        match self {
            Self::Undo => Self::Redo,
            Self::Redo => Self::Undo,
        }
    }
}
