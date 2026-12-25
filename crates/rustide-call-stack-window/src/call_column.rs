//! The [`CallColumn`] type: a column of the window, and how the user arranged them (DEBUGRUN-110).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "debug.call-stack-columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the window Call Stack: their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[CallColumn::Mark.id(), CallColumn::Name.id(), CallColumn::Language.id()];

/// A column of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CallColumn {
    /// The marks.
    Mark,
    /// The names of the frames.
    Name,
    /// The languages of their source files.
    Language,
}

impl CallColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 3] = [Self::Mark, Self::Name, Self::Language];

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Mark => "mark",
            Self::Name => "name",
            Self::Language => "language",
        }
    }

    /// Returns what stands over the column.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Mark => "",
            Self::Name => "Name",
            Self::Language => "Language",
        }
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("call-stack.move-column"), "Move Call Stack Column"),
        width_command: (CommandId::new("call-stack.set-column-width"), "Set Width of Call Stack Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: false,
    }
}
