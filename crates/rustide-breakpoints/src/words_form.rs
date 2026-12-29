//! The [`WordsForm`] type: what the dialogs New Breakpoint Group and Edit breakpoint labels hold (BREAKPOINT-067, BREAKPOINT-069).

use std::collections::HashSet;

use gpui::App;
use rustide_user_interface::{BreakpointId, ModalDialog};
use rustide_workspace::{breakpoint_labels, group_name};
use serde_json::{Value, json};

use crate::label_row::{LabelCheck, LabelRow};

/// How many labels the state of the dialog has at most (BREAKPOINT-075).
const MOST_LABELS_IN_STATE: usize = 200;

/// What a command says about a label that is not in the dialog, or that the agent who runs it is not given (BREAKPOINT-076).
const NO_SUCH_LABEL: &str = "The dialog has no such label.";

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
    /// The labels in the list below the box, which has none for a new group.
    labels: Vec<LabelRow>,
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
            Self::Labels => "Edit breakpoint labels",
        }
    }

    /// Returns what stands beside the text box, or above it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::NewGroup => "Name:",
            Self::Labels => "New label:",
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
    /// Creates the form for the breakpoints `ids`, with an empty box and `labels` in its list, which are none for a new group.
    pub(crate) const fn new(purpose: WordsPurpose, ids: Vec<BreakpointId>, labels: Vec<LabelRow>) -> Self {
        Self { purpose, ids, labels, text: String::new(), window: None }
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

    /// Returns the labels in the list.
    pub(crate) fn labels(&self) -> &[LabelRow] {
        &self.labels
    }

    /// Returns whether the text in the box can go into the list.
    pub(crate) fn can_add_label(&self) -> bool {
        self.typed_labels().is_ok()
    }

    /// Puts the labels in the box into the list, checked, and empties the box. Those that the list has already are checked there.
    ///
    /// # Errors
    ///
    /// Returns why the text in the box cannot be used. Nothing has changed then.
    pub(crate) fn add_label(&mut self) -> Result<(), String> {
        for label in self.typed_labels()? {
            match self.labels.iter_mut().find(|row| row.is_called(&label)) {
                Some(row) => row.add(),
                None => self.labels.push(LabelRow::added(label)),
            }
        }
        self.text.clear();
        Ok(())
    }

    /// Takes the label `label` away when it is checked, and checks it otherwise. An agent that is given only `given` finds no others.
    ///
    /// # Errors
    ///
    /// Returns that there is no such label.
    pub(crate) fn toggle_label(&mut self, label: &str, given: Option<&HashSet<String>>) -> Result<(), String> {
        let row = self.labels.iter_mut().find(|row| row.is_called(label) && row.is_given(given)).ok_or(NO_SUCH_LABEL)?;
        row.toggle();
        Ok(())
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
                let added = self.checked_labels_with(&self.text)?;
                // A label in the box is given, also when its check box is off.
                let typed = breakpoint_labels(&self.text)?;
                let is_typed = |row: &LabelRow| typed.iter().any(|label| row.is_called(label));
                let removed = self.labels.iter().filter(|row| row.is_taken_away() && !is_typed(row)).map(|row| row.label().to_owned()).collect();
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

    /// Returns the dialog as state (BREAKPOINT-075), for an agent that is given only `given` without the other labels.
    pub(crate) fn state(&self, given: Option<&HashSet<String>>) -> Value {
        let (kind, title, can_confirm) = (self.purpose.name(), self.purpose.title(), self.outcome().is_ok());
        match self.purpose {
            WordsPurpose::NewGroup => json!({ "kind": kind, "title": title, "text": self.text, "canConfirm": can_confirm }),
            WordsPurpose::Labels => {
                let told = || self.labels.iter().filter(|row| row.is_given(given));
                let labels: Vec<Value> = told().take(MOST_LABELS_IN_STATE).map(LabelRow::state).collect();
                json!({
                    "kind": kind,
                    "title": title,
                    "text": self.text,
                    "canConfirm": can_confirm,
                    "canAdd": self.can_add_label(),
                    "labels": labels,
                    "labelCount": told().count(),
                })
            }
        }
    }

    /// Returns the labels in the box.
    ///
    /// # Errors
    ///
    /// Returns why the text cannot be used: there is none, one of them cannot be a label, or there are too many with those that are checked.
    fn typed_labels(&self) -> Result<Vec<String>, String> {
        let typed = breakpoint_labels(&self.text)?;
        if self.purpose != WordsPurpose::Labels || typed.is_empty() {
            return Err("There is no label to add.".to_owned());
        }
        self.checked_labels_with(&self.text)?;
        Ok(typed)
    }

    /// Returns the labels that are checked and those in `text`.
    ///
    /// # Errors
    ///
    /// Returns why they cannot be the labels of a breakpoint.
    fn checked_labels_with(&self, text: &str) -> Result<Vec<String>, String> {
        let checked = self.labels.iter().filter(|row| row.check() == LabelCheck::On).map(LabelRow::label);
        breakpoint_labels(&checked.chain([text]).collect::<Vec<_>>().join(","))
    }
}
