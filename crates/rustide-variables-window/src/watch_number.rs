//! The [`WatchNumber`] and [`PerWatch`] types.

use rustide_commands::{Command, CommandId};
use rustide_user_interface::ToolWindowId;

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

/// What each of the windows Watch 1 to Watch 4 has of its own.
#[derive(Debug, Default)]
pub(crate) struct PerWatch<T>([T; 4]);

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
                "The window Watch 1: the expressions that the user watches, with the same fields as debug.locals. The row of an expression, whose name it is, also says whether its value is an error, whether it is of an earlier moment, and whether evaluating it can change the program; such a one is evaluated again only by watch.evaluate.",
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
    /// Returns what the window `number` has.
    pub(crate) const fn of(&self, number: WatchNumber) -> &T {
        let [one, two, three, four] = &self.0;
        match number {
            WatchNumber::One => one,
            WatchNumber::Two => two,
            WatchNumber::Three => three,
            WatchNumber::Four => four,
        }
    }

    /// Returns what the window `number` has, to change it.
    pub(crate) const fn of_mut(&mut self, number: WatchNumber) -> &mut T {
        let [one, two, three, four] = &mut self.0;
        match number {
            WatchNumber::One => one,
            WatchNumber::Two => two,
            WatchNumber::Three => three,
            WatchNumber::Four => four,
        }
    }

    /// Returns what the windows have, in their order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.iter()
    }

    /// Returns what the windows have, in their order, to change it.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut()
    }
}
