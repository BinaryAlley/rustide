//! The [`WatchNumber`] and [`PerWatch`] types.

use rustide_commands::{Command, CommandId};
use rustide_user_interface::ToolWindowId;

use crate::watch_holder::WatchHolder;

/// One of the windows Watch 1 to Watch 4 (VARIABLES-110).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum WatchNumber {
    /// Watch 1.
    #[default]
    One,
    /// Watch 2.
    Two,
    /// Watch 3.
    Three,
    /// Watch 4.
    Four,
}

/// What each of the windows Watch 1 to Watch 4 and the dialog Quick Watch have of their own.
#[derive(Debug, Default)]
pub(crate) struct PerWatch<T> {
    /// What the windows have, in their order.
    windows: [T; 4],
    /// What the dialog has.
    quick_watch: T,
}

impl WatchNumber {
    /// Every window, in their order.
    pub(crate) const ALL: [Self; 4] = [Self::One, Self::Two, Self::Three, Self::Four];

    /// Returns what the commands call the window.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::One => "watch-1",
            Self::Two => "watch-2",
            Self::Three => "watch-3",
            Self::Four => "watch-4",
        }
    }

    /// Returns the window that the commands call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|number| number.name() == name)
    }

    /// Returns what the tab and the title bar say.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::One => "Watch 1",
            Self::Two => "Watch 2",
            Self::Three => "Watch 3",
            Self::Four => "Watch 4",
        }
    }

    /// Returns the tool window's identifier.
    pub(crate) const fn tool_window(self) -> ToolWindowId {
        ToolWindowId::new(self.name())
    }

    /// Returns where the tab stands among those below the documents: behind Locals.
    pub(crate) const fn place(self) -> u32 {
        match self {
            Self::One => 150,
            Self::Two => 151,
            Self::Three => 152,
            Self::Four => 153,
        }
    }

    /// Returns the window's state, with what it holds in a sentence.
    pub(crate) const fn state(self) -> (&'static str, &'static str) {
        match self {
            Self::One => (
                "debug.watch-1",
                "The window Watch 1: the expressions that the user watches, with the same fields as debug.locals. The row of an expression, whose name it is, also says whether its value is an error, whether it is of an earlier moment, and whether evaluating it can change the program; such a one is evaluated again only by watch.evaluate. The user also reads completionList, the list of names that is open at the text box of an expression, or null; AI agents have no part in that.",
            ),
            Self::Two => ("debug.watch-2", "The window Watch 2, with expressions of its own and the same fields as debug.watch-1."),
            Self::Three => ("debug.watch-3", "The window Watch 3, with expressions of its own and the same fields as debug.watch-1."),
            Self::Four => ("debug.watch-4", "The window Watch 4, with expressions of its own and the same fields as debug.watch-1."),
        }
    }

    /// Returns the command that shows the window.
    pub(crate) const fn show_command(self) -> Command {
        match self {
            Self::One => Command::new(CommandId::new("view.watch-1"), "Watch 1").with_icon("quick-watch").with_shortcut("Ctrl+D, W"),
            Self::Two => Command::new(CommandId::new("view.watch-2"), "Watch 2").with_icon("quick-watch").with_shortcut("Ctrl+Alt+W, 2"),
            Self::Three => Command::new(CommandId::new("view.watch-3"), "Watch 3").with_icon("quick-watch").with_shortcut("Ctrl+Alt+W, 3"),
            Self::Four => Command::new(CommandId::new("view.watch-4"), "Watch 4").with_icon("quick-watch").with_shortcut("Ctrl+Alt+W, 4"),
        }
    }
}

impl<T> PerWatch<T> {
    /// Returns what `holder` has.
    pub(crate) fn of(&self, holder: impl Into<WatchHolder>) -> &T {
        let [one, two, three, four] = &self.windows;
        match holder.into() {
            WatchHolder::Window(WatchNumber::One) => one,
            WatchHolder::Window(WatchNumber::Two) => two,
            WatchHolder::Window(WatchNumber::Three) => three,
            WatchHolder::Window(WatchNumber::Four) => four,
            WatchHolder::QuickWatch => &self.quick_watch,
        }
    }

    /// Returns what `holder` has, to change it.
    pub(crate) fn of_mut(&mut self, holder: impl Into<WatchHolder>) -> &mut T {
        let [one, two, three, four] = &mut self.windows;
        match holder.into() {
            WatchHolder::Window(WatchNumber::One) => one,
            WatchHolder::Window(WatchNumber::Two) => two,
            WatchHolder::Window(WatchNumber::Three) => three,
            WatchHolder::Window(WatchNumber::Four) => four,
            WatchHolder::QuickWatch => &mut self.quick_watch,
        }
    }

    /// Returns what the windows have, in their order.
    pub(crate) fn of_windows(&self) -> impl Iterator<Item = &T> {
        self.windows.iter()
    }

    /// Returns what all of them have, to change it.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.windows.iter_mut().chain([&mut self.quick_watch])
    }
}
