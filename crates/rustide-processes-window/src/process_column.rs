//! The [`ProcessColumn`] type: a column of the window, and how the user arranged them (PROCESSES-003).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "debug.processes-columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the window Processes: their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[
    ProcessColumn::Mark.id(),
    ProcessColumn::Name.id(),
    ProcessColumn::Id.id(),
    ProcessColumn::Path.id(),
    ProcessColumn::State.id(),
    ProcessColumn::Debugging.id(),
    ProcessColumn::Connection.id(),
];

/// A column of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ProcessColumn {
    /// The mark of the current program.
    Mark,
    /// The names of the processes.
    Name,
    /// Their numbers.
    Id,
    /// The files that were started.
    Path,
    /// Whether the programs run.
    State,
    /// What kind of code is debugged.
    Debugging,
    /// How the debugger reaches the programs.
    Connection,
}

impl ProcessColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 7] = [Self::Mark, Self::Name, Self::Id, Self::Path, Self::State, Self::Debugging, Self::Connection];
    /// The columns with text, in the order in which they are copied (PROCESSES-013).
    pub(crate) const WITH_TEXT: [Self; 6] = [Self::Name, Self::Id, Self::Path, Self::State, Self::Debugging, Self::Connection];

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Mark => "mark",
            Self::Name => "name",
            Self::Id => "id",
            Self::Path => "path",
            Self::State => "state",
            Self::Debugging => "debugging",
            Self::Connection => "connection",
        }
    }

    /// Returns what stands over the column.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Mark => "",
            Self::Name => "Name",
            Self::Id => "ID",
            Self::Path => "Path",
            Self::State => "State",
            Self::Debugging => "Debugging",
            Self::Connection => "Connection",
        }
    }

    /// Returns the column that commands call `id`, if there is one.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|column| column.id() == id)
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("processes.move-column"), "Move Processes Column"),
        width_command: (CommandId::new("processes.set-column-width"), "Set Width of Processes Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: false,
    }
}
