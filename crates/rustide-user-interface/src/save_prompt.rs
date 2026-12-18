//! The [`SavePrompt`] type: the question whether to save documents with unsaved changes before they close or Rustide
//! quits (EDITOR-121).

use std::path::PathBuf;

use gpui::{App, SharedString};
use serde_json::{Value, json};

use crate::{DocumentError, DocumentWell};

/// What follows when the save prompt is answered with Save or Don't Save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SavePromptPurpose {
    /// The listed documents close.
    CloseDocuments,
    /// Rustide quits.
    Exit,
}

/// An answer to the save prompt: one of its three buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SavePromptAnswer {
    /// Saves the listed documents, then goes on.
    Save,
    /// Goes on without saving.
    DontSave,
    /// Closes the prompt and leaves every listed document open and changed.
    Cancel,
}

impl SavePromptAnswer {
    /// The answer of the default button, which Enter presses.
    pub(crate) const DEFAULT: Self = Self::Save;

    /// Returns the answer named `name`, as the command `window.answer-save-prompt` takes it.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::UnknownSaveAnswer`] when `name` is not `save`, `dont-save` or `cancel`.
    pub(crate) fn from_name(name: &str) -> Result<Self, DocumentError> {
        [Self::Save, Self::DontSave, Self::Cancel]
            .into_iter()
            .find(|answer| answer.name() == name)
            .ok_or_else(|| DocumentError::UnknownSaveAnswer { answer: name.to_owned() })
    }

    /// Returns the answer's name, as the command `window.answer-save-prompt` takes it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::DontSave => "dont-save",
            Self::Cancel => "cancel",
        }
    }
}

/// One row of the save prompt's list: a document and the name the list shows for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SavePromptItem {
    /// The document's path.
    pub(crate) path: PathBuf,
    /// Its name followed by "*".
    pub(crate) label: SharedString,
}

/// The open save prompt: the documents it lists, in tab order, and what follows its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SavePrompt {
    /// The paths of the listed documents, in tab order.
    paths: Vec<PathBuf>,
    /// What follows Save or Don't Save.
    purpose: SavePromptPurpose,
}

impl SavePrompt {
    /// Creates the prompt listing the documents at `paths`, followed by `purpose` once answered.
    pub(crate) const fn new(paths: Vec<PathBuf>, purpose: SavePromptPurpose) -> Self {
        Self { paths, purpose }
    }

    /// Returns the paths of the listed documents, in tab order.
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Returns what follows Save or Don't Save.
    pub(crate) const fn purpose(&self) -> SavePromptPurpose {
        self.purpose
    }

    /// Returns the rows of the list, reading each document's name from `documents`. A document that is no longer
    /// open is listed by its file name.
    pub(crate) fn items(&self, documents: &DocumentWell, app: &App) -> Vec<SavePromptItem> {
        self.paths
            .iter()
            .map(|path| {
                let label = documents.find(path).map_or_else(
                    || path.file_name().map_or_else(SharedString::default, |name| format!("{}*", name.to_string_lossy()).into()),
                    |entry| entry.label(app),
                );
                SavePromptItem { path: path.clone(), label }
            })
            .collect()
    }

    /// Returns the prompt as automation shows it: its rows, each with its path and label, and the default answer.
    pub(crate) fn to_json(&self, documents: &DocumentWell, app: &App) -> Value {
        json!({
            "items": self.items(documents, app).iter().map(|item| json!({ "path": item.path.to_string_lossy(), "label": item.label.as_ref() })).collect::<Vec<_>>(),
            "defaultAnswer": SavePromptAnswer::DEFAULT.name(),
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/save_prompt.rs"]
mod tests;
