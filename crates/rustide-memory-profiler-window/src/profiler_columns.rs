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

/// Those of the comparison object by object.
const COMPARED_OBJECT_COLUMNS: &[&str] = &[
    TableColumn::Name.id(),
    TableColumn::SurvivingObjects.id(),
    TableColumn::NewObjects.id(),
    TableColumn::DeadObjects.id(),
    TableColumn::ObjectsDifference.id(),
    TableColumn::SurvivingBytes.id(),
    TableColumn::NewBytes.id(),
    TableColumn::DeadBytes.id(),
    TableColumn::BytesDifference.id(),
];

/// Those of the parts of the heap.
const GENERATION_COLUMNS: &[&str] = &[
    TableColumn::Name.id(),
    TableColumn::TotalBytes.id(),
    TableColumn::ShareUsed.id(),
    TableColumn::Objects.id(),
    TableColumn::UsedBytes.id(),
    TableColumn::FreePieces.id(),
    TableColumn::LargestFreePiece.id(),
];

/// Those of what an object refers to.
const REFERENCE_COLUMNS: &[&str] = &[
    TableColumn::Name.id(),
    TableColumn::Field.id(),
    TableColumn::Address.id(),
    TableColumn::References.id(),
    TableColumn::Bytes.id(),
    TableColumn::RetainedBytes.id(),
];

/// Those of what refers to an object.
const HOLDER_COLUMNS: &[&str] = &[
    TableColumn::Name.id(),
    TableColumn::Field.id(),
    TableColumn::Address.id(),
    TableColumn::References.id(),
    TableColumn::Bytes.id(),
    TableColumn::RetainedBytes.id(),
];

/// Those of a path to a root.
const PATH_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::Field.id(), TableColumn::Address.id(), TableColumn::Bytes.id()];

/// Those of the merged paths to the roots.
const MERGED_PATH_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::Roots.id(), TableColumn::Bytes.id()];

/// Those of the dominators.
const DOMINATOR_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::RetainedBytes.id(), TableColumn::RetainedObjects.id()];

/// Those of the groups of similar objects.
const SIMILAR_COLUMNS: &[&str] = &[TableColumn::Name.id(), TableColumn::Objects.id(), TableColumn::Bytes.id()];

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
            Self::ComparedObjects => (
                "memory-profiler.compared-object-columns",
                "The columns of a comparison object by object in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::Generations => (
                "memory-profiler.generation-columns",
                "The columns of the parts of the heap in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::RefersTo => (
                "memory-profiler.reference-columns",
                "The columns of what an object refers to in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::ReferredToBy => (
                "memory-profiler.holder-columns",
                "The columns of what refers to an object in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::PathSteps => (
                "memory-profiler.path-columns",
                "The columns of a path to a root in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::MergedPaths => (
                "memory-profiler.merged-path-columns",
                "The columns of the merged paths to the roots in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::Dominators => (
                "memory-profiler.dominator-columns",
                "The columns of the dominators in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
            Self::Similar => (
                "memory-profiler.similar-retention-columns",
                "The columns of the similar objects in the Memory Profiler: the shown ones, their order, and the widths of those that were dragged.",
            ),
        };
        Setting { name, default: ColumnArrangement::DEFAULT, description }
    }

    /// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
    const fn arranged_columns(self) -> ArrangedColumns {
        let (move_command, width_command) = match self {
            Self::Programs => (
                (CommandId::new("memory-profiler.move-program-column"), "Move Column of Programs"),
                (CommandId::new("memory-profiler.set-program-column-width"), "Set Width of Column of Programs"),
            ),
            Self::Types => (
                (CommandId::new("memory-profiler.move-type-column"), "Move Column of Types"),
                (CommandId::new("memory-profiler.set-type-column-width"), "Set Width of Column of Types"),
            ),
            Self::Objects => (
                (CommandId::new("memory-profiler.move-object-column"), "Move Column of Objects"),
                (CommandId::new("memory-profiler.set-object-column-width"), "Set Width of Column of Objects"),
            ),
            Self::Comparison => (
                (CommandId::new("memory-profiler.move-comparison-column"), "Move Column of Memory Comparison"),
                (CommandId::new("memory-profiler.set-comparison-column-width"), "Set Width of Column of Memory Comparison"),
            ),
            Self::ComparedObjects => (
                (CommandId::new("memory-profiler.move-compared-object-column"), "Move Column of Compared Objects"),
                (CommandId::new("memory-profiler.set-compared-object-column-width"), "Set Width of Column of Compared Objects"),
            ),
            Self::Generations => (
                (CommandId::new("memory-profiler.move-generation-column"), "Move Column of Generations"),
                (CommandId::new("memory-profiler.set-generation-column-width"), "Set Width of Column of Generations"),
            ),
            Self::RefersTo => (
                (CommandId::new("memory-profiler.move-reference-column"), "Move Column of References"),
                (CommandId::new("memory-profiler.set-reference-column-width"), "Set Width of Column of References"),
            ),
            Self::ReferredToBy => (
                (CommandId::new("memory-profiler.move-holder-column"), "Move Column of Referring Objects"),
                (CommandId::new("memory-profiler.set-holder-column-width"), "Set Width of Column of Referring Objects"),
            ),
            Self::PathSteps => (
                (CommandId::new("memory-profiler.move-path-column"), "Move Column of Path"),
                (CommandId::new("memory-profiler.set-path-column-width"), "Set Width of Column of Path"),
            ),
            Self::MergedPaths => (
                (CommandId::new("memory-profiler.move-merged-path-column"), "Move Column of Merged Paths"),
                (CommandId::new("memory-profiler.set-merged-path-column-width"), "Set Width of Column of Merged Paths"),
            ),
            Self::Dominators => (
                (CommandId::new("memory-profiler.move-dominator-column"), "Move Column of Dominators"),
                (CommandId::new("memory-profiler.set-dominator-column-width"), "Set Width of Column of Dominators"),
            ),
            Self::Similar => (
                (CommandId::new("memory-profiler.move-similar-retention-column"), "Move Column of Similar Objects"),
                (CommandId::new("memory-profiler.set-similar-retention-column-width"), "Set Width of Column of Similar Objects"),
            ),
        };
        ArrangedColumns { move_command, width_command, setting: self.columns_setting(), tables: self.tables(), is_first_fixed: false }
    }

    /// Returns the names of the columns of each table that these arrange.
    const fn tables(self) -> &'static [&'static [&'static str]] {
        match self {
            Self::Programs => &[PROGRAM_COLUMNS],
            Self::Types => &[TYPE_COLUMNS],
            Self::Objects => &[OBJECT_COLUMNS],
            Self::Comparison => &[COMPARISON_COLUMNS],
            Self::ComparedObjects => &[COMPARED_OBJECT_COLUMNS],
            Self::Generations => &[GENERATION_COLUMNS],
            Self::RefersTo => &[REFERENCE_COLUMNS],
            Self::ReferredToBy => &[HOLDER_COLUMNS],
            Self::PathSteps => &[PATH_COLUMNS],
            Self::MergedPaths => &[MERGED_PATH_COLUMNS],
            Self::Dominators => &[DOMINATOR_COLUMNS],
            Self::Similar => &[SIMILAR_COLUMNS],
        }
    }

    /// Returns the command that shows or hides a column, with its label.
    const fn toggle_command(self) -> (CommandId, &'static str) {
        match self {
            Self::Programs => (CommandId::new("memory-profiler.toggle-program-column"), "Show or Hide Column of Programs"),
            Self::Types => (CommandId::new("memory-profiler.toggle-type-column"), "Show or Hide Column of Types"),
            Self::Objects => (CommandId::new("memory-profiler.toggle-object-column"), "Show or Hide Column of Objects"),
            Self::Comparison => (CommandId::new("memory-profiler.toggle-comparison-column"), "Show or Hide Column of Memory Comparison"),
            Self::ComparedObjects => (CommandId::new("memory-profiler.toggle-compared-object-column"), "Show or Hide Column of Compared Objects"),
            Self::Generations => (CommandId::new("memory-profiler.toggle-generation-column"), "Show or Hide Column of Generations"),
            Self::RefersTo => (CommandId::new("memory-profiler.toggle-reference-column"), "Show or Hide Column of References"),
            Self::ReferredToBy => (CommandId::new("memory-profiler.toggle-holder-column"), "Show or Hide Column of Referring Objects"),
            Self::PathSteps => (CommandId::new("memory-profiler.toggle-path-column"), "Show or Hide Column of Path"),
            Self::MergedPaths => (CommandId::new("memory-profiler.toggle-merged-path-column"), "Show or Hide Column of Merged Paths"),
            Self::Dominators => (CommandId::new("memory-profiler.toggle-dominator-column"), "Show or Hide Column of Dominators"),
            Self::Similar => (CommandId::new("memory-profiler.toggle-similar-retention-column"), "Show or Hide Column of Similar Objects"),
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
