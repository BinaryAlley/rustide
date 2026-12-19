//! The [`MenuCommandRow`] type.

use crate::{CommandArguments, CommandId};

/// A row of a menu that runs a command with arguments, such as one of several groupings, or that has a check mark.
///
/// Its shortcut, its icon and whether it is implemented and enabled come from the command, as for [`crate::MenuItem::Command`]. The check mark stands in the
/// place of the icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuCommandRow {
    /// The command.
    pub command: CommandId,
    /// What it is run with.
    pub arguments: CommandArguments,
    /// The row's label, or `None` for that of the command.
    pub label: Option<&'static str>,
    /// Whether it has its check mark, or `None` when it never has one.
    pub is_checked: Option<bool>,
    /// Whether it can be chosen while its command is enabled.
    pub is_available: bool,
}

impl MenuCommandRow {
    /// Creates a row that runs `command`, with its label and without a check mark.
    pub fn new(command: CommandId) -> Self {
        Self { command, arguments: CommandArguments::default(), label: None, is_checked: None, is_available: true }
    }

    /// Returns the row with `value` for the parameter `name` of its command.
    #[must_use]
    pub fn with_argument(mut self, name: &str, value: &str) -> Self {
        self.arguments = self.arguments.with(name, value);
        self
    }

    /// Returns the row with `label` instead of that of its command.
    #[must_use]
    pub const fn with_label(mut self, label: &'static str) -> Self {
        self.label = Some(label);
        self
    }

    /// Returns the row as one with a check mark, which it has now when it `is_checked`.
    #[must_use]
    pub const fn with_check_mark(mut self, is_checked: bool) -> Self {
        self.is_checked = Some(is_checked);
        self
    }

    /// Returns the row as one that can be chosen only when it `is_available`, whatever its command says.
    #[must_use]
    pub const fn available_when(mut self, is_available: bool) -> Self {
        self.is_available = is_available;
        self
    }
}

#[cfg(test)]
#[path = "../tests/unit/menu_command_row.rs"]
mod tests;
