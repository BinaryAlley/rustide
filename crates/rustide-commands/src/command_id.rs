//! The [`CommandId`] type.

use std::fmt;

/// The stable identifier of a command, such as `file.open-project-solution`. Menus, toolbars, keybindings and
/// automation refer to commands by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandId(&'static str);

impl CommandId {
    /// Creates the identifier `id`.
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// Returns the identifier's text.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}
