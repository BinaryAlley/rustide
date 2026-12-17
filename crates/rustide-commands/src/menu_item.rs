//! The [`MenuItem`] type.

use crate::CommandId;

/// One row of a menu: a command, a submenu, or a separator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// A row that runs a command; its label, shortcut and icon come from the command.
    Command(CommandId),
    /// A row that shows a command dimmed, because it cannot run in the current state, such as Paste with nothing
    /// copied.
    DisabledCommand(CommandId),
    /// A row that opens a submenu.
    Submenu {
        /// The row's label.
        label: &'static str,
        /// The submenu's rows.
        items: Vec<Self>,
    },
    /// A separator line between groups of rows.
    Separator,
}

impl MenuItem {
    /// Returns the identifiers of every command in `items`, at any depth, in order.
    pub fn command_ids(items: &[Self]) -> Vec<CommandId> {
        let mut ids = Vec::new();
        for item in items {
            match item {
                Self::Command(id) | Self::DisabledCommand(id) => ids.push(*id),
                Self::Submenu { items: submenu_items, .. } => ids.extend(Self::command_ids(submenu_items)),
                Self::Separator => {}
            }
        }
        ids
    }
}

#[cfg(test)]
#[path = "../tests/unit/menu_item.rs"]
mod tests;
