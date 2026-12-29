//! The [`EditTarget`] type.

use std::ops::Range;

use gpui::{App, Entity, SharedString};
use rustide_commands::CommandOrigin;
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, DocumentEntry, TextField, ToolWindowEditCommands, ToolWindowHistory, UndoDirection, active_document, text_field_in_use::TextFieldInUse,
    tool_window_in_use::ToolWindowInUse,
};

/// What an editing command acts on when it is not told which document: the text field, the document or the tool window the user works in.
///
/// Opening a menu or a list does not change it, and while the focus is nowhere, as when Rustide runs without a window, it is the active document.
#[derive(Debug, Clone)]
pub enum EditTarget {
    /// The text field that has the keyboard focus. Its text can be kept from agents: whoever takes it out goes by [`TextField::check_reading`].
    TextField(Entity<TextField>),
    /// The active document.
    Document(Box<DocumentEntry>),
    /// The tool window the user works in, outside its text fields: what is selected there, which only its own commands know.
    ToolWindow(ToolWindowEditCommands),
    /// The text that is typed in the tool window the user works in, outside its text fields, for Undo and Redo. [`Self::current`] never returns it.
    ToolWindowHistory(ToolWindowHistory),
}

impl EditTarget {
    /// Returns what Cut, Copy, Paste, Delete, Select All and commands like them act on (MENUBAR-030): the text field in use, else the tool window
    /// in use, where such a command means the items selected there, else the active document; `None` with nothing open.
    ///
    /// For a command that an agent runs, a text field that is for the user only ([`TextField::for_user_only`]) is not in use: the command acts on what it
    /// would act on if the user did not work in that field (OPTIONS-082).
    pub fn current(app: &App) -> Option<Self> {
        match Self::text_field(app) {
            Some(field) => Some(Self::TextField(field)),
            None => match ToolWindowInUse::current(app) {
                Some(tool_window) => Some(Self::ToolWindow(ToolWindowEditCommands::of_tool_window(app, tool_window))),
                None => active_document(app).map(Box::new).map(Self::Document),
            },
        }
    }

    /// Returns what Undo and Redo act on (UNDOREDO-010): the text field in use, else the history of the tool window in use, if it has one, or else the active
    /// document, also while the user works in another tool window; `None` with nothing open. An agent's command never gets a text field that is for the user
    /// only, as [`Self::current`] says.
    pub(crate) fn with_history(app: &App) -> Option<Self> {
        Self::text_field(app)
            .map(Self::TextField)
            .or_else(|| ToolWindowHistory::in_use(app).map(Self::ToolWindowHistory))
            .or_else(|| active_document(app).map(|entry| Self::Document(Box::new(entry.changed_by_commands(app)))))
    }

    /// Returns the text field in use, as the command that runs now may know it: none for an agent's command while the field is for the user only.
    fn text_field(app: &App) -> Option<Entity<TextField>> {
        let is_for_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
        TextFieldInUse::current(app).filter(|field| !(is_for_agent && field.read(app).is_for_user_only()))
    }

    /// Returns how many steps can be undone, or redone.
    pub(crate) fn step_count(&self, direction: UndoDirection, app: &App) -> usize {
        match self {
            Self::TextField(field) => field.read(app).step_count(direction),
            Self::Document(entry) => entry.step_count(direction, app),
            Self::ToolWindowHistory(history) => history.read(app).steps(direction).len(),
            Self::ToolWindow(_) => 0,
        }
    }

    /// Returns what the steps at the positions `range` are called, the step undone or redone next at 0.
    pub(crate) fn step_names(&self, direction: UndoDirection, range: Range<usize>, app: &App) -> Vec<SharedString> {
        match self {
            Self::TextField(field) => field.read(app).step_names(direction, range),
            Self::Document(entry) => entry.step_names(direction, range, app),
            Self::ToolWindowHistory(history) => history.read(app).names(direction, range),
            Self::ToolWindow(_) => Vec::new(),
        }
    }

    /// Returns a number that differs when the steps do while there are as many as before, as when typing goes on.
    pub(crate) fn step_version(&self, app: &App) -> u64 {
        match self {
            Self::TextField(field) => field.read(app).step_version(),
            Self::Document(entry) => entry.step_version(app),
            Self::ToolWindowHistory(history) => history.read(app).version(),
            Self::ToolWindow(_) => 0,
        }
    }

    /// Checks whether whoever asks right now may take the steps and learn how many there are. In a text field they can bring back what is kept from an agent
    /// (DEBUGRUN-082), and what is typed in a tool window is the user's alone.
    ///
    /// # Errors
    ///
    /// Returns what the agent is told. It names a permission that is off.
    pub(crate) fn check_steps(&self, app: &App) -> Result<(), String> {
        match self {
            Self::TextField(field) => field.read(app).check_steps(app),
            Self::ToolWindowHistory(_) => ToolWindowHistory::check_steps(app),
            Self::Document(_) | Self::ToolWindow(_) => Ok(()),
        }
    }

    /// Checks whether a state may tell whoever reads it of the steps: what [`Self::check_steps`] says, and for a document whether it may tell of its text
    /// (MCPOPTIONS-054).
    ///
    /// # Errors
    ///
    /// Returns what stands in the place of the steps.
    pub(crate) fn check_told_steps(&self, app: &App) -> Result<(), String> {
        match self {
            Self::Document(entry) => entry.check_text(app),
            Self::TextField(_) | Self::ToolWindow(_) | Self::ToolWindowHistory(_) => self.check_steps(app),
        }
    }

    /// Undoes, or redoes, `count` steps at once.
    ///
    /// # Errors
    ///
    /// Returns why the steps could not be taken. An agent gets none in a text field that could bring back what is kept from it (DEBUGRUN-082), nor
    /// in one whose text only the user changes ([`TextField::changed_by_user_only`]).
    pub(crate) fn take_steps(&self, direction: UndoDirection, count: usize, app: &mut App) -> Result<(), String> {
        self.check_steps(app)?;
        match self {
            Self::TextField(field) => {
                field.read(app).check_changing(app)?;
                field.update(app, |taken, context| taken.take_steps(direction, count, context));
                Ok(())
            }
            Self::Document(entry) => entry.take_steps(direction, count, app),
            Self::ToolWindowHistory(history) => {
                history.take_steps(direction, count, app);
                Ok(())
            }
            Self::ToolWindow(_) => Err("A tool window has no steps to undo or redo.".to_owned()),
        }
    }

    /// Returns whether `other` is the same text field, the same open document or the same history of a tool window.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::TextField(field), Self::TextField(other_field)) => field == other_field,
            (Self::Document(entry), Self::Document(other_entry)) => entry.view() == other_entry.view(),
            (Self::ToolWindowHistory(history), Self::ToolWindowHistory(other_history)) => history.is_same(other_history),
            (Self::TextField(_) | Self::Document(_) | Self::ToolWindow(_) | Self::ToolWindowHistory(_), _) => false,
        }
    }

    /// Returns what automation shows of it (UNDOREDO-063).
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::TextField(_) => json!({ "kind": "textField" }),
            Self::Document(entry) => json!({ "kind": "document", "path": entry.path().to_string_lossy() }),
            Self::ToolWindow(_) | Self::ToolWindowHistory(_) => json!({ "kind": "toolWindow" }),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/edit_target.rs"]
mod tests;
