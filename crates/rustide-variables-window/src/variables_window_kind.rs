//! The [`VariablesWindowKind`] type.

use rustide_commands::{Command, CommandId};
use rustide_user_interface::ToolWindowId;

use crate::watch_number::WatchNumber;

/// The tool window identifier of Locals.
pub const LOCALS_WINDOW: ToolWindowId = ToolWindowId::new("locals");

/// The tool window identifier of Autos.
pub const AUTOS_WINDOW: ToolWindowId = ToolWindowId::new("autos");

/// One of the windows with variables. They are the same but for which rows they have (VARIABLES-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VariablesWindowKind {
    /// All variables of the current frame.
    Locals,
    /// The variables of the statement that the frame is at and of the one before it.
    Autos,
    /// Expressions that the user watches (VARIABLES-110).
    Watch(WatchNumber),
}

impl VariablesWindowKind {
    /// Every window.
    pub(crate) const ALL: [Self; 6] = [
        Self::Locals,
        Self::Autos,
        Self::Watch(WatchNumber::One),
        Self::Watch(WatchNumber::Two),
        Self::Watch(WatchNumber::Three),
        Self::Watch(WatchNumber::Four),
    ];

    /// Returns what the commands call the window, which its list is called too.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Locals => "locals",
            Self::Autos => "autos",
            Self::Watch(number) => number.name(),
        }
    }

    /// Returns the window that the commands call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Returns which Watch the window is, if it is one.
    pub(crate) const fn watch(self) -> Option<WatchNumber> {
        match self {
            Self::Watch(number) => Some(number),
            Self::Locals | Self::Autos => None,
        }
    }

    /// Returns what the tab and the title bar say.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Locals => "Locals",
            Self::Autos => "Autos",
            Self::Watch(number) => number.title(),
        }
    }

    /// Returns the tool window's identifier.
    pub(crate) const fn tool_window(self) -> ToolWindowId {
        match self {
            Self::Locals => LOCALS_WINDOW,
            Self::Autos => AUTOS_WINDOW,
            Self::Watch(number) => number.tool_window(),
        }
    }

    /// Returns where the tab stands among those below the documents.
    pub(crate) const fn place(self) -> u32 {
        match self {
            Self::Autos => 140,
            Self::Locals => 145,
            Self::Watch(number) => number.place(),
        }
    }

    /// Returns the window's state, with what it holds in a sentence.
    pub(crate) const fn state(self) -> (&'static str, &'static str) {
        match self {
            Self::Locals => (
                "debug.locals",
                "The window Locals: the variables of the current call of the paused program, as a tree in rows, each with its id, level, name, value and type, whether the value changed since the last pause, whether the row is dimmed because it is of an earlier moment, and whether it is open. Also the number of all rows, a message in place of rows, the context menu, the toolbar and the columns. What the program holds is kept from AI agents without a permission: withheld says so instead and names it.",
            ),
            Self::Autos => (
                "debug.autos",
                "The window Autos: those variables of Locals that stand in the statement the paused program is at or in the one before it, with the same fields as debug.locals.",
            ),
            Self::Watch(number) => number.state(),
        }
    }

    /// Returns the command that shows the window.
    pub(crate) const fn show_command(self) -> Command {
        match self {
            Self::Locals => Command::new(CommandId::new("view.locals"), "Locals").with_icon("locals").with_shortcut("Ctrl+D, L"),
            Self::Autos => Command::new(CommandId::new("view.autos"), "Autos").with_icon("autos").with_shortcut("Ctrl+D, A"),
            Self::Watch(number) => number.show_command(),
        }
    }
}
