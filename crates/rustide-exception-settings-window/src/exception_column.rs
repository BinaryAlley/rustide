//! The [`ExceptionColumn`] type: a column of the window, and how the user arranged them (DEBUGRUN-064, DEBUGRUN-068).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "debug.exception-settings-columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the window Exception Settings: the shown ones, their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[ExceptionColumn::Break.id(), ExceptionColumn::Conditions.id(), ExceptionColumn::Actions.id()];

/// The ids of the columns that are hidden until the user shows them.
pub(crate) const HIDDEN_AT_FIRST: [&str; 1] = [ExceptionColumn::Actions.id()];

/// A column of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ExceptionColumn {
    /// The tree with the check boxes.
    Break,
    /// The conditions, which the debugger does not have (DEBUGRUN-065).
    Conditions,
    /// What else happens at the exception (DEBUGRUN-067).
    Actions,
}

impl ExceptionColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 3] = [Self::Break, Self::Conditions, Self::Actions];

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Break => "break-when-thrown",
            Self::Conditions => "conditions",
            Self::Actions => "additional-actions",
        }
    }

    /// Returns what stands over the column, and what the menu Show Columns calls it.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Break => "Break When Thrown",
            Self::Conditions => "Conditions",
            Self::Actions => "Additional Actions",
        }
    }
}

/// Returns `arrangement` with the column that a command calls `id` hidden if it is shown, and shown if it is hidden.
///
/// # Errors
///
/// Returns that the column cannot be hidden or that there is none.
pub(crate) fn with_toggled_column(arrangement: ColumnArrangement, id: &str) -> Result<ColumnArrangement, String> {
    if HIDDEN_AT_FIRST.contains(&id) {
        return Ok(arrangement.with_toggled_of_hidden(id));
    }
    let hideable = HIDDEN_AT_FIRST.join(", ");
    Err(format!("There is no column called \"{id}\" that can be shown or hidden. There are: {hideable}."))
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("exception-settings.move-column"), "Move Exception Settings Column"),
        width_command: (CommandId::new("exception-settings.set-column-width"), "Set Width of Exception Settings Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: false,
    }
}
