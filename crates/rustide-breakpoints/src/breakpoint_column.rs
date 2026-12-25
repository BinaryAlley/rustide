//! The [`BreakpointColumn`] type: a column of the Breakpoints window, and how the user arranged them (BREAKPOINT-060, BREAKPOINT-061, BREAKPOINT-079).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "breakpoints-window.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Breakpoints window: the hidden and the shown ones, their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[
    BreakpointColumn::Name.id(),
    BreakpointColumn::Labels.id(),
    BreakpointColumn::Condition.id(),
    BreakpointColumn::HitCount.id(),
    BreakpointColumn::File.id(),
];

/// The ids of the columns that are hidden until the user shows them.
pub(crate) const HIDDEN_AT_FIRST: [&str; 1] = [BreakpointColumn::File.id()];

/// A column of the window. Those that Rustide has nothing to say in yet are rows of the menu Show Columns only (BREAKPOINT-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BreakpointColumn {
    /// The tree with the check boxes: the place of a breakpoint, or the name of a group. It is always shown, and always first.
    Name,
    /// The labels.
    Labels,
    /// The condition, which no breakpoint has yet (BREAKPOINT-030).
    Condition,
    /// At which hits the program pauses, and how many there were in this session.
    HitCount,
    /// The path of the file.
    File,
}

impl BreakpointColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 5] = [Self::Name, Self::Labels, Self::Condition, Self::HitCount, Self::File];
    /// The columns that the menu Sort by lists, in its order (BREAKPOINT-063).
    pub(crate) const SORTABLE: [Self; 4] = [Self::Name, Self::Condition, Self::Labels, Self::HitCount];

    /// Returns the column that a command calls `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, with the ids of those that there are.
    pub(crate) fn from_argument(id: &str) -> Result<Self, String> {
        let ids = || Self::ALL.map(Self::id).join(", ");
        Self::ALL.into_iter().find(|column| column.id() == id).ok_or_else(|| format!("There is no column called \"{id}\". There are: {}.", ids()))
    }

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Labels => "labels",
            Self::Condition => "condition",
            Self::HitCount => "hit-count",
            Self::File => "file",
        }
    }

    /// Returns what stands over the column, and what the menu Show Columns calls it.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Labels => "Labels",
            Self::Condition => "Condition",
            Self::HitCount => "Hit Count",
            Self::File => "File",
        }
    }

    /// Returns what the menu Sort by calls the column. It says Label there, as in the operator's capture.
    pub(crate) const fn sort_label(self) -> &'static str {
        match self {
            Self::Labels => "Label",
            Self::Name | Self::Condition | Self::HitCount | Self::File => self.heading(),
        }
    }

    /// Returns whether `arrangement` hides the column.
    pub(crate) fn is_hidden(self, arrangement: &ColumnArrangement) -> bool {
        match self {
            Self::Name => false,
            Self::File => arrangement.is_still_hidden(self.id()),
            Self::Labels | Self::Condition | Self::HitCount => arrangement.is_hidden(self.id()),
        }
    }

    /// Returns `arrangement` with the column hidden if it is shown, and shown if it is hidden.
    ///
    /// # Errors
    ///
    /// Returns that the column Name is always shown.
    pub(crate) fn toggled_in(self, arrangement: ColumnArrangement) -> Result<ColumnArrangement, String> {
        match self {
            Self::Name => Err("The column name is always shown.".to_owned()),
            Self::File => Ok(arrangement.with_toggled_of_hidden(self.id())),
            Self::Labels | Self::Condition | Self::HitCount => Ok(arrangement.with_toggled(self.id())),
        }
    }

    /// Returns the columns that `arrangement` shows.
    pub(crate) fn shown(arrangement: &ColumnArrangement) -> Vec<Self> {
        Self::ALL.into_iter().filter(|column| !column.is_hidden(arrangement)).collect()
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("breakpoints.move-column"), "Move Breakpoints Column"),
        width_command: (CommandId::new("breakpoints.set-column-width"), "Set Width of Breakpoints Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: true,
    }
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_column.rs"]
mod tests;
