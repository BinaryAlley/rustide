//! The [`QuestionItem`] type.

use std::path::PathBuf;

use gpui::SharedString;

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
