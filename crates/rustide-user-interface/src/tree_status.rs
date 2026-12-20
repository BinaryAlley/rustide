//! The [`TreeStatus`] type.

/// What the status glyph of a tree row says (GITLINK-020, GITLINK-023). A feature's provider gives it for a file or the node above files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TreeStatus {
    /// The file is known and unchanged: the padlock.
    Unchanged,
    /// The file is modified, including a rename: the red check mark.
    Modified,
    /// The file is new: the green plus.
    New,
    /// Git ignores the file: the red disc with a dark bar.
    Ignored,
    /// The file is in conflict: the warning triangle.
    InConflict,
}

impl TreeStatus {
    /// Returns the name of the icon that draws this status (GITLINK-020).
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Unchanged => "status-padlock",
            Self::Modified => "status-check",
            Self::New => "status-plus",
            Self::Ignored => "status-disc",
            Self::InConflict => "warning",
        }
    }

    /// Returns the words that the glyph's tooltip says (GITLINK-023).
    pub const fn tooltip(self) -> &'static str {
        match self {
            Self::Unchanged => "Unchanged",
            Self::Modified => "Modified",
            Self::New => "New",
            Self::Ignored => "Ignored",
            Self::InConflict => "In conflict",
        }
    }

    /// Returns the name that automation shows beside the row (GITLINK-023).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Modified => "modified",
            Self::New => "new",
            Self::Ignored => "ignored",
            Self::InConflict => "conflict",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/tree_status.rs"]
mod tests;
