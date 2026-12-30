//! The [`MenuItem`] type.

use crate::{CommandId, MenuCommandRow};

/// One row of a menu: a command, a submenu, or a separator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// A row that runs a command; its label, shortcut and icon come from the command.
    Command(CommandId),
    /// A row that shows a command dimmed, because it cannot run in the current state, such as Paste with nothing
    /// copied.
    DisabledCommand(CommandId),
    /// A row that runs a command with arguments, that has a check mark, or that only informs.
    CommandRow(MenuCommandRow),
    /// A row that opens a submenu.
    Submenu {
        /// The row's label.
        label: &'static str,
        /// The submenu's rows.
        items: Vec<Self>,
    },
    /// The dimmed row of a submenu whose rows a feature gives, which has none for the place where the menu opens (NOTDONE-007). It cannot be opened.
    /// [`Self::submenu_of_feature`] makes it.
    EmptySubmenu {
        /// The row's label.
        label: &'static str,
    },
    /// A separator line between groups of rows.
    Separator,
}

impl MenuItem {
    /// Returns the row that opens the submenu `label` with `items`, the rows that a feature gives it now. Without any the row is dimmed and not marked as not
    /// implemented, because the feature is there (NOTDONE-007).
    pub fn submenu_of_feature(label: &'static str, items: Vec<Self>) -> Self {
        if items.is_empty() { Self::EmptySubmenu { label } } else { Self::Submenu { label, items } }
    }

    /// Returns the rows of the submenu that the row opens, or `None` when it opens none.
    pub fn submenu_items(&self) -> Option<&[Self]> {
        match self {
            Self::Submenu { items, .. } => Some(items),
            Self::CommandRow(row) if !row.children.is_empty() => Some(&row.children),
            Self::Command(_) | Self::DisabledCommand(_) | Self::CommandRow(_) | Self::EmptySubmenu { .. } | Self::Separator => None,
        }
    }

    /// Returns `rows` with a separator only between two rows that are there: none at the beginning or the end, and never two next to each other (MENUBAR-052,
    /// SECTX-025). Every menu that leaves rows out in some situations ends with this. The rows inside submenus stay as they are.
    pub fn without_stray_separators(rows: Vec<Self>) -> Vec<Self> {
        let mut kept: Vec<Self> = Vec::with_capacity(rows.len());
        let mut is_separator_waiting = false;
        for row in rows {
            if row == Self::Separator {
                is_separator_waiting = !kept.is_empty();
                continue;
            }
            if is_separator_waiting {
                kept.push(Self::Separator);
                is_separator_waiting = false;
            }
            kept.push(row);
        }
        kept
    }

    /// Returns the identifiers of every command that the rows of `items` run, at any depth, in order.
    pub fn command_ids(items: &[Self]) -> Vec<CommandId> {
        let mut ids = Vec::new();
        for item in items {
            match item {
                Self::Command(id) | Self::DisabledCommand(id) => ids.push(*id),
                Self::CommandRow(row) if !row.is_information => {
                    ids.push(row.command);
                    ids.extend(Self::command_ids(&row.children));
                }
                Self::Submenu { items: submenu_items, .. } => ids.extend(Self::command_ids(submenu_items)),
                Self::CommandRow(_) | Self::EmptySubmenu { .. } | Self::Separator => {}
            }
        }
        ids
    }

    /// Returns whether the row is drawn as implemented, given `is_command_implemented`, which says whether a command
    /// is (NOTDONE-001, NOTDONE-002).
    ///
    /// A command row, enabled or dimmed, follows its command. A submenu row is implemented exactly when at least one
    /// command row inside it, at any depth, is: a submenu with none, including an empty one, offers nothing that works.
    /// One whose feature has nothing to offer now is implemented (NOTDONE-007). A separator and a row that only informs are never marked.
    pub fn is_implemented(&self, is_command_implemented: impl Fn(CommandId) -> bool) -> bool {
        match self {
            Self::Command(id) | Self::DisabledCommand(id) => is_command_implemented(*id),
            Self::CommandRow(row) => row.is_information || is_command_implemented(row.command),
            Self::Submenu { items, .. } => Self::contains_implemented_command(items, &is_command_implemented),
            Self::EmptySubmenu { .. } | Self::Separator => true,
        }
    }

    /// Returns whether at least one command row of `items`, at any depth, is implemented, given
    /// `is_command_implemented`. This is the rule for a submenu row and for a whole menu of the menu strip (NOTDONE-002). A submenu whose feature has nothing
    /// to offer now counts as one (NOTDONE-007).
    pub fn contains_implemented_command(items: &[Self], is_command_implemented: &dyn Fn(CommandId) -> bool) -> bool {
        items.iter().any(|item| match item {
            Self::Command(id) | Self::DisabledCommand(id) => is_command_implemented(*id),
            Self::CommandRow(row) => !row.is_information && is_command_implemented(row.command),
            Self::Submenu { items: submenu_items, .. } => Self::contains_implemented_command(submenu_items, is_command_implemented),
            Self::EmptySubmenu { .. } => true,
            Self::Separator => false,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/menu_item.rs"]
mod tests;
