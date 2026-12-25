//! The [`WordsForm`] type: what the dialogs New Breakpoint Group and Edit Breakpoint Labels hold (BREAKPOINT-067, BREAKPOINT-069).

use gpui::App;
use rustide_user_interface::{BreakpointId, ModalDialog};
use rustide_workspace::{breakpoint_labels, group_name, has_label};
use serde_json::{Value, json};

/// What the words in a [`WordsForm`] become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WordsPurpose {
    /// The name of a group, which the breakpoints are put into.
    NewGroup,
    /// The labels of the breakpoints.
    Labels,
}

/// What OK does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WordsOutcome {
    /// There is a group with this name then, and the breakpoints are in it.
    Group(String),
    /// The breakpoints get and lose labels.
    Labels {
        /// Those that every one of them has then.
        added: Vec<String>,
        /// Those that none of them has any more.
        removed: Vec<String>,
    },
}

/// An open dialog with one text box, with or without a window. Its window only draws it.
#[derive(Debug)]
pub(crate) struct WordsForm {
    /// What the words become.
    purpose: WordsPurpose,
    /// The breakpoints that it is about.
    ids: Vec<BreakpointId>,
    /// The labels that the box held at first.
    labels: Vec<String>,
    /// The text in the box.
    text: String,
    /// The dialog's window, if there is a main window that it can open over.
    window: Option<ModalDialog>,
}

impl WordsPurpose {
    /// Returns the title of the dialog.
    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::NewGroup => "New Breakpoint Group",
            Self::Labels => "Edit Breakpoint Labels",
        }
    }

    /// Returns what stands beside the text box.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::NewGroup => "Name:",
            Self::Labels => "Labels:",
        }
    }

    /// Returns what the state calls the dialog.
    const fn name(self) -> &'static str {
        match self {
            Self::NewGroup => "new-group",
            Self::Labels => "labels",
        }
    }
}

impl WordsForm {
    /// Creates the form for the breakpoints `ids`, with the labels `labels` in its box, which are none for a new group.
    pub(crate) fn new(purpose: WordsPurpose, ids: Vec<BreakpointId>, labels: Vec<String>) -> Self {
        Self { purpose, ids, text: labels.join(", "), labels, window: None }
    }

    /// Returns what the words become.
    pub(crate) const fn purpose(&self) -> WordsPurpose {
        self.purpose
    }

    /// Returns the breakpoints that it is about.
    pub(crate) fn ids(&self) -> &[BreakpointId] {
        &self.ids
    }

    /// Returns the text in the box.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Puts `text` into the box.
    pub(crate) fn set_text(&mut self, text: String) {
        self.text = text;
    }

    /// Keeps the dialog's window, to close it with the form.
    pub(crate) const fn set_window(&mut self, window: Option<ModalDialog>) {
        self.window = window;
    }

    /// Returns what OK does now.
    ///
    /// # Errors
    ///
    /// Returns why the text cannot be used, in a sentence.
    pub(crate) fn outcome(&self) -> Result<WordsOutcome, String> {
        match self.purpose {
            WordsPurpose::NewGroup => {
                let name = group_name(&self.text).ok_or("The name of a group has to be a single line of 1 to 100 characters.")?;
                Ok(WordsOutcome::Group(name.to_owned()))
            }
            WordsPurpose::Labels => {
                let added = breakpoint_labels(&self.text)?;
                let removed = self.labels.iter().filter(|label| !has_label(&added, label)).cloned().collect();
                Ok(WordsOutcome::Labels { added, removed })
            }
        }
    }

    /// Closes the dialog's window, if it has one.
    pub(crate) fn close(self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }

    /// Returns the dialog as state (BREAKPOINT-075).
    pub(crate) fn state(&self) -> Value {
        json!({ "kind": self.purpose.name(), "title": self.purpose.title(), "text": self.text, "canConfirm": self.outcome().is_ok() })
    }
}
