//! The [`VariableColumn`] type: a column of the windows, and how the user arranged them (VARIABLES-002, VARIABLES-068).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "debug.variables-columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the windows with variables, such as Locals and Autos: their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[VariableColumn::Name.id(), VariableColumn::Value.id(), VariableColumn::Type.id()];

/// A column of the windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VariableColumn {
    /// The tree with the names.
    Name,
    /// The values.
    Value,
    /// The names of the values' types.
    Type,
}

impl VariableColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 3] = [Self::Name, Self::Value, Self::Type];

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Value => "value",
            Self::Type => "type",
        }
    }

    /// Returns what stands over the column.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Value => "Value",
            Self::Type => "Type",
        }
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("variables.move-column"), "Move Variables Column"),
        width_command: (CommandId::new("variables.set-column-width"), "Set Width of Variables Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: false,
    }
}
