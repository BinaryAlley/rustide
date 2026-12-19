//! The [`EditTarget`] type.

use std::ops::Range;

use gpui::{App, Entity, SharedString};
use serde_json::{Value, json};

use crate::{
    DocumentEntry, TextField, ToolWindowEditCommands, UndoDirection, active_document, text_field_in_use::TextFieldInUse, tool_window_in_use::ToolWindowInUse,
};

/// What an editing command acts on when it is not told which document: the text field, the document or the tool window the user works in.
///
/// Opening a menu or a list does not change it, and while the focus is nowhere, as when Rustide runs without a window, it is the active document.
#[derive(Debug, Clone)]
pub enum EditTarget {
    /// The text field that has the keyboard focus.
    TextField(Entity<TextField>),
    /// The active document.
    Document(Box<DocumentEntry>),
    /// The tool window the user works in, outside its text fields: what is selected there, which only its own commands know.
    ToolWindow(ToolWindowEditCommands),
}

impl EditTarget {
    /// Returns what Cut, Copy, Paste, Delete, Select All and commands like them act on (MENUBAR-030): the text field in use, else the tool window
    /// in use, where such a command means the items selected there, else the active document; `None` with nothing open.
    pub fn current(app: &App) -> Option<Self> {
        match TextFieldInUse::current(app) {
            Some(field) => Some(Self::TextField(field)),
            None => match ToolWindowInUse::current(app) {
                Some(tool_window) => Some(Self::ToolWindow(ToolWindowEditCommands::of_tool_window(app, tool_window))),
                None => active_document(app).map(Box::new).map(Self::Document),
            },
        }
    }

    /// Returns what Undo and Redo act on (UNDOREDO-010): the text field in use, or the active document, also while the user works elsewhere in a tool window;
    /// `None` with nothing open. It is never a tool window, which has no steps.
    pub(crate) fn with_history(app: &App) -> Option<Self> {
        TextFieldInUse::current(app).map(Self::TextField).or_else(|| active_document(app).map(Box::new).map(Self::Document))
    }

    /// Returns how many steps can be undone, or redone.
    pub(crate) fn step_count(&self, direction: UndoDirection, app: &App) -> usize {
        match self {
            Self::TextField(field) => field.read(app).step_count(direction),
            Self::Document(entry) => entry.step_count(direction, app),
            Self::ToolWindow(_) => 0,
        }
    }

    /// Returns what the steps at the positions `range` are called, the step undone or redone next at 0.
    pub(crate) fn step_names(&self, direction: UndoDirection, range: Range<usize>, app: &App) -> Vec<SharedString> {
        match self {
            Self::TextField(field) => field.read(app).step_names(direction, range),
            Self::Document(entry) => entry.step_names(direction, range, app),
            Self::ToolWindow(_) => Vec::new(),
        }
    }

    /// Returns a number that differs when the steps do while there are as many as before. The others' steps never change that way.
    pub(crate) fn step_version(&self, app: &App) -> u64 {
        match self {
            Self::TextField(_) | Self::ToolWindow(_) => 0,
            Self::Document(entry) => entry.step_version(app),
        }
    }

    /// Undoes, or redoes, `count` steps at once.
    ///
    /// # Errors
    ///
    /// Returns why the steps could not be taken.
    pub(crate) fn take_steps(&self, direction: UndoDirection, count: usize, app: &mut App) -> Result<(), String> {
        match self {
            Self::TextField(field) => {
                field.update(app, |taken, context| taken.take_steps(direction, count, context));
                Ok(())
            }
            Self::Document(entry) => entry.take_steps(direction, count, app),
            Self::ToolWindow(_) => Err("A tool window has no steps to undo or redo.".to_owned()),
        }
    }

    /// Returns whether `other` is the same text field or the same open document.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::TextField(field), Self::TextField(other_field)) => field == other_field,
            (Self::Document(entry), Self::Document(other_entry)) => entry.view() == other_entry.view(),
            (Self::TextField(_) | Self::Document(_) | Self::ToolWindow(_), _) => false,
        }
    }

    /// Returns what automation shows of it (UNDOREDO-063).
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::TextField(_) => json!({ "kind": "textField" }),
            Self::Document(entry) => json!({ "kind": "document", "path": entry.path().to_string_lossy() }),
            Self::ToolWindow(_) => json!({ "kind": "toolWindow" }),
        }
    }
}
