//! The [`VariablesWindowKind`] type.

use rustide_commands::{Command, CommandId};
use rustide_user_interface::ToolWindowId;

use crate::{watch_holder::WatchHolder, watch_number::WatchNumber};

/// The tool window identifier of Locals.
pub const LOCALS_WINDOW: ToolWindowId = ToolWindowId::new("locals");

/// The tool window identifier of Autos.
pub const AUTOS_WINDOW: ToolWindowId = ToolWindowId::new("autos");

/// One of the windows with variables, or the list in the dialog Quick Watch. They are the same but for which rows they have (VARIABLES-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VariablesWindowKind {
    /// All variables of the current frame.
    Locals,
    /// The variables of the statement that the frame is at and of the one before it.
    Autos,
    /// Expressions that the user watches (VARIABLES-110).
    Watch(WatchNumber),
    /// The list in the dialog Quick Watch, with one expression (VARIABLES-136).
    QuickWatch,
}

/// What a window with variables is as a tool window.
#[derive(Debug, Clone)]
pub(crate) struct DockedVariables {
    /// The tool window's identifier.
    pub(crate) id: ToolWindowId,
    /// Where the tab stands among those below the documents.
    pub(crate) place: u32,
    /// The command that shows the window.
    pub(crate) show_command: Command,
}

impl VariablesWindowKind {
    /// Every window, and the list in the dialog.
    pub(crate) const ALL: [Self; 7] = [
        Self::Locals,
        Self::Autos,
        Self::Watch(WatchNumber::One),
        Self::Watch(WatchNumber::Two),
        Self::Watch(WatchNumber::Three),
        Self::Watch(WatchNumber::Four),
        Self::QuickWatch,
    ];

    /// Returns what the commands call the window, which its list is called too.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Locals => "locals",
            Self::Autos => "autos",
            Self::Watch(number) => number.name(),
            Self::QuickWatch => "quick-watch",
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
            Self::Locals | Self::Autos | Self::QuickWatch => None,
        }
    }

    /// Returns what has the watches in its rows, if they are watches.
    pub(crate) const fn holder(self) -> Option<WatchHolder> {
        match self {
            Self::Watch(number) => Some(WatchHolder::Window(number)),
            Self::QuickWatch => Some(WatchHolder::QuickWatch),
            Self::Locals | Self::Autos => None,
        }
    }

    /// Returns what the tab and the title bar say.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Locals => "Locals",
            Self::Autos => "Autos",
            Self::Watch(number) => number.title(),
            Self::QuickWatch => "Quick Watch",
        }
    }

    /// Returns the tool window's identifier; `None` for the list in the dialog.
    pub(crate) const fn tool_window(self) -> Option<ToolWindowId> {
        match self {
            Self::Locals => Some(LOCALS_WINDOW),
            Self::Autos => Some(AUTOS_WINDOW),
            Self::Watch(number) => Some(number.tool_window()),
            Self::QuickWatch => None,
        }
    }

    /// Returns what the window is as a tool window; `None` for the list in the dialog.
    pub(crate) fn docked(self) -> Option<DockedVariables> {
        let id = self.tool_window()?;
        let (place, show_command) = match self {
            Self::Autos => (140, Command::new(CommandId::new("view.autos"), "Autos").with_icon("autos").with_shortcut("Ctrl+D, A")),
            Self::Locals => (145, Command::new(CommandId::new("view.locals"), "Locals").with_icon("locals").with_shortcut("Ctrl+D, L")),
            Self::Watch(number) => (number.place(), number.show_command()),
            Self::QuickWatch => return None,
        };
        Some(DockedVariables { id, place, show_command })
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
            Self::QuickWatch => (
                "debug.quick-watch",
                "The dialog Quick Watch: whether it is open, the expression in its box, the expressions that were evaluated there before in this session, the newest first, and the row of the watch with what is open below it, with the same fields as those of debug.watch-1. The user also reads completionList, the list of names that is open at the box, or null; AI agents have no part in that. All of it is kept from AI agents without a permission: withheld says so instead and names it.",
            ),
        }
    }
}
