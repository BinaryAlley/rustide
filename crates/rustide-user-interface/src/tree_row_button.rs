//! The [`TreeRowButton`] type.

use gpui::SharedString;
use rustide_commands::CommandId;

/// A button at the right end of a tree row that stands for a command (GITCHANGES-052).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRowButton {
    /// The command the button stands for.
    command: CommandId,
    /// The icon's name.
    icon: &'static str,
    /// The text of the button's tooltip.
    tooltip: SharedString,
}

impl TreeRowButton {
    /// Creates a button that stands for `command`, shows the icon called `icon`, and has the tooltip `tooltip`.
    pub fn new(command: CommandId, icon: &'static str, tooltip: impl Into<SharedString>) -> Self {
        Self { command, icon, tooltip: tooltip.into() }
    }

    /// Returns the command the button stands for.
    pub(crate) const fn command(&self) -> CommandId {
        self.command
    }

    /// Returns the name of the button's icon.
    pub(crate) const fn icon(&self) -> &'static str {
        self.icon
    }

    /// Returns the text of the button's tooltip.
    pub(crate) const fn tooltip(&self) -> &SharedString {
        &self.tooltip
    }
}
