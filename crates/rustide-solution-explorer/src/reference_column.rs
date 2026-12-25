//! The [`ReferenceColumn`] type: a column of the dialog for references, and how the user arranged them (REFS-014).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};
use serde_json::{Value, json};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "solution-explorer.reference-columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the dialog for references to projects: the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[ReferenceColumn::Name.id(), ReferenceColumn::Path.id()];

/// A column of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReferenceColumn {
    /// The check boxes and the names of the projects.
    Name,
    /// The full paths of the project files.
    Path,
}

impl ReferenceColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 2] = [Self::Name, Self::Path];

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Path => "path",
        }
    }

    /// Returns what stands over the column.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Path => "Path",
        }
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("solution-explorer.move-reference-column"), "Move Reference Column"),
        width_command: (CommandId::new("solution-explorer.set-reference-column-width"), "Set Width of Reference Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: true,
    }
}

/// Returns the columns as state, left to right as `arrangement` has them, also while there is no window that shows them.
pub(crate) fn columns_state(arrangement: &ColumnArrangement) -> Value {
    let columns = arrangement.order_of(COLUMN_IDS).into_iter().filter_map(|position| ReferenceColumn::ALL.get(position));
    columns.map(|column| json!({ "column": column.id(), "heading": column.heading() })).collect()
}
