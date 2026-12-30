//! The [`MenuCommandRow`] type.

use crate::{CommandArguments, CommandId, MenuItem};

/// A row of a menu that runs a command with arguments, such as one of several groupings, or that has a check mark.
///
/// Its shortcut, its icon, unless it has one of its own, and whether it is implemented and enabled come from the command, as for [`crate::MenuItem::Command`].
/// The check mark stands in the place of the icon.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own about how a row looks or acts, and menus combine them freely")]
pub struct MenuCommandRow {
    /// The command.
    pub command: CommandId,
    /// What it is run with.
    pub arguments: CommandArguments,
    /// The row's label, or `None` for that of the command.
    pub label: Option<&'static str>,
    /// A label that was only made while Rustide runs, such as one with the name of a file. It counts more than `label`.
    pub own_label: Option<String>,
    /// The name of the row's icon, or `None` for that of the command.
    pub icon: Option<&'static str>,
    /// The key that chooses the row while its menu is open.
    pub access_key: Option<char>,
    /// Whether it has its check mark, or `None` when it never has one.
    pub is_checked: Option<bool>,
    /// Whether it can be chosen while its command is enabled.
    pub is_available: bool,
    /// The tooltip, when the row has one of its own (GITCONFLICT-023).
    pub tooltip: Option<String>,
    /// Whether it shows the shortcut of its command. The keys work either way.
    pub shows_shortcut: bool,
    /// Whether it shows the icon of its command.
    pub shows_icon: bool,
    /// The rows of its submenu. A row that has some opens it instead of running its command (QUICKACT-007).
    pub children: Vec<MenuItem>,
    /// Whether the row only tells something about its command, such as what is active now, and choosing it does nothing (SENEST-006).
    pub is_information: bool,
}

impl MenuCommandRow {
    /// Creates a row that runs `command`, with its label and without a check mark.
    pub fn new(command: CommandId) -> Self {
        Self {
            command,
            arguments: CommandArguments::default(),
            label: None,
            own_label: None,
            icon: None,
            access_key: None,
            is_checked: None,
            is_available: true,
            tooltip: None,
            shows_shortcut: true,
            shows_icon: true,
            children: Vec::new(),
            is_information: false,
        }
    }

    /// Returns the row as one that opens a submenu with `children`, or runs its command when there are none.
    #[must_use]
    pub fn with_children(mut self, children: Vec<MenuItem>) -> Self {
        self.children = children;
        self
    }

    /// Returns the row with `tooltip` shown while the pointer rests on it.
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: String) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Returns the row as one that does not show the shortcut of its command, for a menu in which the keys do something else on some rows (VARIABLES-082).
    #[must_use]
    pub const fn without_shortcut(mut self) -> Self {
        self.shows_shortcut = false;
        self
    }

    /// Returns the row as one that does not show the icon of its command, for a menu whose other rows of the kind have none (DOCWELL-057).
    #[must_use]
    pub const fn without_icon(mut self) -> Self {
        self.shows_icon = false;
        self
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

    /// Returns the row with `label`, which was only made while Rustide runs, instead of that of its command.
    #[must_use]
    pub fn with_own_label(mut self, label: String) -> Self {
        self.own_label = Some(label);
        self
    }

    /// Returns the row with the icon `icon` instead of that of its command, for one whose arguments make the command do something that looks different
    /// (SPLIT-034).
    #[must_use]
    pub const fn with_icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Returns the row as one that the key `key` chooses while its menu is open.
    #[must_use]
    pub const fn with_access_key(mut self, key: char) -> Self {
        self.access_key = Some(key);
        self
    }

    /// Returns the row's label, or `None` when it has that of its command.
    pub fn shown_label(&self) -> Option<&str> {
        self.own_label.as_deref().or(self.label)
    }

    /// Returns the row as one with a check mark, which it has now when it `is_checked`.
    #[must_use]
    pub const fn with_check_mark(mut self, is_checked: bool) -> Self {
        self.is_checked = Some(is_checked);
        self
    }

    /// Returns the row as one that only tells something about its command. It has the command's icon and a label of its own, and looks like a row that can be
    /// chosen, but it runs nothing, so it is never marked as not implemented and automation is told no command.
    #[must_use]
    pub const fn informing(mut self) -> Self {
        self.is_information = true;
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
