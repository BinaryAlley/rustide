//! How the user arranges the columns in the list of the dialog that offers unsaved work: the setting that keeps it, and the commands (RECOVER-048).

use gpui::App;
use rustide_commands::{CommandError, CommandId};

use crate::{ArrangedColumns, ColumnArrangement, Setting, SettingsRegistry, register_column_commands};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "recovery.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns in the list of unsaved work after a crash: their order and the widths of those that were dragged.",
};

/// The columns with the commands that arrange them as the mouse does (LISTCOL-011).
const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("recovery.move-column"), "Move Column of Unsaved Work"),
    width_command: (CommandId::new("recovery.set-column-width"), "Set Width of Column of Unsaved Work"),
    setting: COLUMNS_SETTING,
    tables: &[&["name", "folder", "time", "remark"]],
    is_first_fixed: false,
};

/// Registers the setting and the commands. They work without the dialog and tell nothing of the copies, so an agent may use them (RECOVER-062).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_recovery_columns(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    register_column_commands(app, ARRANGED_COLUMNS, |_| {})
}
