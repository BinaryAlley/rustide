//! The [`TaskColumn`] type: a column of the Task List (TASKLIST-003), and how the user arranged them (TASKLIST-032 to TASKLIST-034).

use rustide_user_interface::{ColumnArrangement, Setting};

/// How the user arranged the columns (TASKLIST-070).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "task-list.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Task List: the hidden ones, the widths of those that were dragged, and whether the widths are locked.",
};

/// The ids of the columns that are hidden until the user shows them (TASKLIST-003).
pub(crate) const HIDDEN_AT_FIRST: [&str; 2] = [TaskColumn::Path.id(), TaskColumn::Column.id()];

/// A column of the Task List (TASKLIST-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TaskColumn {
    /// The glyph of the priority.
    Priority,
    /// The text of the comment from the token on.
    Description,
    /// The name of the file's project.
    Project,
    /// The folder of the file, in full.
    Path,
    /// The file's name without its folder.
    File,
    /// The line of the token.
    Line,
    /// The place of the token in its line.
    Column,
}

impl TaskColumn {
    /// Every column, left to right.
    pub(crate) const ALL: [Self; 7] = [Self::Priority, Self::Description, Self::Project, Self::Path, Self::File, Self::Line, Self::Column];

    /// Returns the column that commands, states and the settings call `id`, if there is one.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|column| column.id() == id)
    }

    /// Returns the column that a command calls `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, with the ids of those that there are.
    pub(crate) fn from_argument(id: &str) -> Result<Self, String> {
        let ids = || Self::ALL.map(Self::id).join(", ");
        Self::from_id(id).ok_or_else(|| format!("There is no column called \"{id}\". There are: {}.", ids()))
    }

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Priority => "priority",
            Self::Description => "description",
            Self::Project => "project",
            Self::Path => "path",
            Self::File => "file",
            Self::Line => "line",
            Self::Column => "column",
        }
    }

    /// Returns what stands over the column. The priority has a glyph in each row and nothing over them.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Priority => "",
            Self::Description | Self::Project | Self::Path | Self::File | Self::Line | Self::Column => self.label(),
        }
    }

    /// Returns what the menu Show Columns calls the column (TASKLIST-033).
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Priority => "Priority",
            Self::Description => "Description",
            Self::Project => "Project",
            Self::Path => "Path",
            Self::File => "File",
            Self::Line => "Line",
            Self::Column => "Column",
        }
    }

    /// Returns whether `arrangement` hides the column.
    pub(crate) fn is_hidden(self, arrangement: &ColumnArrangement) -> bool {
        if HIDDEN_AT_FIRST.contains(&self.id()) { arrangement.is_still_hidden(self.id()) } else { arrangement.is_hidden(self.id()) }
    }

    /// Returns `arrangement` with the column hidden if it is shown, and shown if it is hidden.
    pub(crate) fn toggled_in(self, arrangement: ColumnArrangement) -> ColumnArrangement {
        if HIDDEN_AT_FIRST.contains(&self.id()) { arrangement.with_toggled_of_hidden(self.id()) } else { arrangement.with_toggled(self.id()) }
    }

    /// Returns the columns that `arrangement` shows, left to right.
    pub(crate) fn shown(arrangement: &ColumnArrangement) -> Vec<Self> {
        Self::ALL.into_iter().filter(|column| !column.is_hidden(arrangement)).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_column.rs"]
mod tests;
