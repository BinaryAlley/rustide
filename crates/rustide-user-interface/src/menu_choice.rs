//! The [`MenuChoice`] type.

use gpui::SharedString;
use rustide_commands::{CommandArguments, CommandId};

/// One row of a list shown in the menu control, such as the navigation history list (NAVHIST-010): a label, checked or
/// not, that runs a command with arguments when it is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuChoice {
    /// The row's label.
    pub label: SharedString,
    /// Whether the row shows the check mark in its icon column.
    pub is_checked: bool,
    /// The command choosing the row runs.
    pub command: CommandId,
    /// The arguments it runs with.
    pub arguments: CommandArguments,
}
