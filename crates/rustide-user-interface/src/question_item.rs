//! The [`QuestionItem`] type.

use std::{collections::HashMap, path::PathBuf};

use gpui::{App, SharedString};

use crate::DocumentEntry;

/// One of the things that a question is about, as its list shows it (QUESTION-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionItem {
    /// The text, such as a file's name.
    pub(crate) text: SharedString,
    /// The dimmer text after it.
    pub(crate) detail: Option<SharedString>,
    /// The file it stands for.
    pub(crate) path: Option<PathBuf>,
}

impl QuestionItem {
    /// Creates the item shown as `text`, such as a file's name, on one line.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), detail: None, path: None }
    }

    /// Returns the list of a question about open documents: the name of each of `entries`, marked when it has unsaved changes, with the folder of those whose
    /// name is in the list more than once (QUESTION-013).
    pub fn for_documents(entries: &[DocumentEntry], app: &App) -> Vec<Self> {
        let labels: Vec<_> = entries.iter().map(|entry| entry.label(app)).collect();
        let mut counts: HashMap<_, usize> = HashMap::new();
        for label in &labels {
            *counts.entry(label.clone()).or_default() += 1;
        }
        entries
            .iter()
            .zip(labels)
            .map(|(entry, label)| {
                let is_alone = counts.get(&label) == Some(&1);
                let item = Self::new(label).with_path(entry.path().to_path_buf());
                match entry.path().parent().filter(|_| !is_alone) {
                    Some(folder) => item.with_detail(folder.display().to_string()),
                    None => item,
                }
            })
            .collect()
    }

    /// Returns the item with `detail` as a second, dimmer text after the first, such as its folder, to tell equal names apart.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Returns the item as one that stands for the file at `path`, which agents read.
    #[must_use]
    pub fn with_path(mut self, path: PathBuf) -> Self {
        self.path = Some(path);
        self
    }
}
