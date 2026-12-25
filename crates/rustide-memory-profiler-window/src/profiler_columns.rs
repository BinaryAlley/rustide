//! How the user arranges the columns of each kind of table: the settings that keep it, the commands and the menu (MEMPROF-007).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{
    ArrangedColumns, ColumnArrangement, CommandDispatcher, CommandHandler, RegistrationError, Setting, SettingsRegistry, register_column_commands,
};

use crate::{
    profiler_commands::argument,
    table_kind::{TableColumn, TableKind},
};

/// The input of the commands that show or hide a column.
const COLUMN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "column",
    description: "The id of the column that is shown or hidden, as the state debug.memory-profiler lists the shown ones. The column name always stays.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The ids of the columns of the programs, as [`TableKind::columns`] has them.
const PROGRAM_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::Process.id(), TableColumn::Start.id()];

/// Those of the types.
const TYPE_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::Objects.id(), TableColumn::Bytes.id(), TableColumn::RetainedBytes.id()];

/// Those of the objects.
const OBJECT_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::Address.id(), TableColumn::Bytes.id(), TableColumn::RetainedBytes.id()];

/// Those of the comparison.
const COMPARISON_COLUMNS: &[&str] = &[
    TableColumn::Name.id(),
    TableColumn::ObjectsBefore.id(),
    TableColumn::ObjectsAfter.id(),
    TableColumn::ObjectsDifference.id(),
    TableColumn::BytesBefore.id(),
    TableColumn::BytesAfter.id(),
    TableColumn::BytesDifference.id(),
];

impl TableKind {
    /// Returns the setting that keeps how the user arranged the columns.
    pub(crate) const fn columns_setting(self) -> Setting<ColumnArrangement> {
        let (name, description) = match self {
            Self::Programs => (
                "memory-profiler.program-columns",
                "The columns of the running programs in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::Types => (
                "memory-profiler.type-columns",
                "The columns of the types in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::Objects => (
                "memory-profiler.object-columns",
                "The columns of the objects in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::Comparison => (
                "memory-profiler.comparison-columns",
                "The columns of a comparison in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
        };
        Setting { name, default: ColumnArrangement::DEFAULT, description }
    }

    /// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
    const fn arranged_columns(self) -> ArrangedColumns {
        let (move_command, width_command, tables): (_, _, &'static [&'static [&'static str]]) = match self {
            Self::Programs => (
                (CommandId::new("memory-profiler.move-program-column"), "Move Column of Programs"),
                (CommandId::new("memory-profiler.set-program-column-width"), "Set Width of Column of Programs"),
                &[PROGRAM_COLUMNS],
            ),
            Self::Types => (
                (CommandId::new("memory-profiler.move-type-column"), "Move Column of Types"),
                (CommandId::new("memory-profiler.set-type-column-width"), "Set Width of Column of Types"),
                &[TYPE_COLUMNS],
            ),
            Self::Objects => (
                (CommandId::new("memory-profiler.move-object-column"), "Move Column of Objects"),
                (CommandId::new("memory-profiler.set-object-column-width"), "Set Width of Column of Objects"),
                &[OBJECT_COLUMNS],
            ),
            Self::Comparison => (
                (CommandId::new("memory-profiler.move-comparison-column"), "Move Column of Memory Comparison"),
                (CommandId::new("memory-profiler.set-comparison-column-width"), "Set Width of Column of Memory Comparison"),
                &[COMPARISON_COLUMNS],
            ),
        };
        ArrangedColumns { move_command, width_command, setting: self.columns_setting(), tables, is_first_fixed: false }
    }

    /// Returns the command that shows or hides a column, with its label.
    const fn toggle_command(self) -> (CommandId, &'static str) {
        match self {
            Self::Programs => (CommandId::new("memory-profiler.toggle-program-column"), "Show or Hide Column of Programs"),
            Self::Types => (CommandId::new("memory-profiler.toggle-type-column"), "Show or Hide Column of Types"),
            Self::Objects => (CommandId::new("memory-profiler.toggle-object-column"), "Show or Hide Column of Objects"),
            Self::Comparison => (CommandId::new("memory-profiler.toggle-comparison-column"), "Show or Hide Column of Memory Comparison"),
        }
    }

    /// Returns the columns that can be hidden: all but the one that says what a row is.
    fn hideable_columns(self) -> impl Iterator<Item = TableColumn> {
        self.columns().iter().copied().filter(|column| *column != TableColumn::Name)
    }

    /// Shows the column `id`, or hides it when it is shown.
    ///
    /// # Errors
    ///
    /// Returns that the table has no such column, or that this one always stays.
    fn toggle_column(self, id: &str, app: &mut App) -> Result<(), String> {
        if self.hideable_columns().all(|column| column.id() != id) {
            let ids: Vec<&str> = self.hideable_columns().map(TableColumn::id).collect();
            return Err(format!("No column called \"{id}\" can be shown or hidden. These can: {}.", ids.join(", ")));
        }
        let setting = self.columns_setting();
        let arrangement = SettingsRegistry::get(app, &setting).with_toggled(id);
        SettingsRegistry::set(app, &setting, arrangement);
        Ok(())
    }

    /// Returns the submenu that shows and hides the columns, with a check mark for each that is shown.
    pub(crate) fn columns_menu(self, app: &App) -> MenuItem {
        let arrangement = SettingsRegistry::get(app, &self.columns_setting());
        let row = |column: TableColumn| {
            let command_row = MenuCommandRow::new(self.toggle_command().0).with_argument("column", column.id()).with_label(column.heading());
            MenuItem::CommandRow(command_row.with_check_mark(!arrangement.is_hidden(column.id())))
        };
        MenuItem::Submenu { label: "Show Columns", items: self.hideable_columns().map(row).collect() }
    }
}

/// Registers the settings and the commands for the columns of all tables. They work without a document, and tell nothing of a program, so an agent may use
/// them.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_profiler_columns(app: &mut App) -> Result<(), RegistrationError> {
    for kind in TableKind::ALL {
        SettingsRegistry::register(app, &kind.columns_setting()).map_err(|name| RegistrationError::DuplicateSetting { name })?;
        register_column_commands(app, kind.arranged_columns(), |_| {})?;
        let toggle: CommandHandler = Rc::new(move |arguments, handler_app| kind.toggle_column(argument(arguments, "column")?, handler_app));
        let (id, label) = kind.toggle_command();
        CommandDispatcher::register(app, Command::new(id, label).with_parameters(COLUMN_PARAMETERS), Some(toggle))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/profiler_columns.rs"]
mod tests;
