//! The [`ToolbarOverflow`] type.

use gpui::{App, AppContext as _, Context, Entity, Window};
use rustide_commands::{CommandArguments, CommandId};
use serde_json::{Value, json};

use crate::{CommandDispatcher, PopupFocus};

/// What did not fit into a toolbar when it was drawn last, and whether the bar that shows it is open (SETOOL-022).
///
/// The owner of the toolbar keeps one, registers the two commands with [`Self::open`] and [`Self::close`] as their handlers, draws the toolbar with
/// [`overflowing_toolbar`](crate::overflowing_toolbar), and adds [`Self::state`] to its own state. The rest is done here: the toolbar is drawn again when this
/// notifies.
#[derive(Debug)]
pub struct ToolbarOverflow {
    /// The command that opens the bar.
    pub(crate) open_command: CommandId,
    /// The command that closes it.
    close_command: CommandId,
    /// Whether the bar is open.
    pub(crate) is_open: bool,
    /// The commands of what was left out, left to right.
    left_out: Vec<CommandId>,
    /// The focus of the bar, while it is drawn.
    pub(crate) focus: Option<PopupFocus>,
    /// The control in the bar that the mouse is held down on.
    pressed: Option<CommandId>,
    /// How far the use of a control in the bar is.
    pub(crate) bar_use: BarUse,
}

/// How far the user is with the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarUse {
    /// Nothing in it was used.
    Unused,
    /// The list of a control in it is open.
    ListOpen,
    /// A control in it was used.
    Used,
}

impl ToolbarOverflow {
    /// Creates what a toolbar keeps whose bar `open_command` opens and `close_command` closes.
    pub fn create(open_command: CommandId, close_command: CommandId, app: &mut App) -> Entity<Self> {
        app.new(|_| Self { open_command, close_command, is_open: false, left_out: Vec::new(), focus: None, pressed: None, bar_use: BarUse::Unused })
    }

    /// Opens the bar.
    ///
    /// # Errors
    ///
    /// Returns why there is no bar when the toolbar shows everything.
    pub fn open(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.left_out.is_empty() {
            return Err("the toolbar shows all its buttons".to_owned());
        }
        self.is_open = true;
        self.bar_use = BarUse::Unused;
        context.notify();
        Ok(())
    }

    /// Closes the bar.
    pub fn close(&mut self, context: &mut Context<'_, Self>) {
        self.is_open = false;
        context.notify();
    }

    /// Returns the state: the commands of what was left out when the toolbar was drawn last, left to right, and whether the bar with it is open.
    pub fn state(&self) -> Value {
        let left_out: Vec<&str> = self.left_out.iter().map(|command| command.as_str()).collect();
        json!({ "leftOut": left_out, "isOpen": self.is_open })
    }

    /// Takes over what is left out in the frame that is being drawn. When that is nothing, the bar is closed.
    pub(crate) fn set_left_out(&mut self, left_out: Vec<CommandId>) {
        self.is_open &= !left_out.is_empty();
        self.left_out = left_out;
    }

    /// Gives the bar the focus when it has been opened, and gives the focus back when it has been closed.
    pub(crate) fn follow_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.is_open {
            if self.focus.is_none() {
                self.focus = Some(PopupFocus::take(window, context));
            }
        } else if let Some(focus) = self.focus.take()
            && focus.handle().is_focused(window)
        {
            focus.give_back(window, context);
        }
    }

    /// Takes note that the mouse went down on the control of `command` in the bar.
    pub(crate) const fn press(&mut self, command: CommandId) {
        self.pressed = Some(command);
    }

    /// Takes note that the mouse went up on the control of `command` in the bar, which uses it when it went down there too.
    pub(crate) fn release(&mut self, command: CommandId, context: &mut Context<'_, Self>) {
        if self.pressed.take() == Some(command) {
            self.bar_use = BarUse::Used;
            context.notify();
        }
    }

    /// Returns whether the bar has done its work: a control in it was used, and the list that this opened, if any, is closed again. `has_open_list` says
    /// whether the list of a control in it is open now.
    pub(crate) const fn follow_use(&mut self, has_open_list: bool) -> bool {
        if has_open_list {
            self.bar_use = BarUse::ListOpen;
            return false;
        }
        !matches!(self.bar_use, BarUse::Unused)
    }

    /// Runs the command that closes the bar.
    pub(crate) fn run_close(overflow: &Entity<Self>, app: &mut App) {
        let command = overflow.read(app).close_command;
        let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
        tracing::debug!(%command, ?outcome, "the bar of a toolbar left");
    }
}

#[cfg(test)]
#[path = "../tests/unit/toolbar_overflow.rs"]
mod tests;
