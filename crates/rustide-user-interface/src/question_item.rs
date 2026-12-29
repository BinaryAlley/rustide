//! The [`QuestionItem`] and [`ItemEmphasis`] types.

use std::{collections::HashMap, path::PathBuf};

use gpui::{App, FontWeight, SharedString};
use rustide_commands::ReadingNeeds;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{AgentPermissions, DocumentEntry, WebPages, asked_question::on_one_line};

/// One of the things that a question is about, as its list shows it (QUESTION-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionItem {
    /// The text, such as a file's name.
    pub(crate) text: SharedString,
    /// The dimmer text after it.
    pub(crate) detail: Option<SharedString>,
    /// The file it stands for.
    pub(crate) path: Option<PathBuf>,
    /// The address of the page that its detail leads to.
    pub(crate) link: Option<SharedString>,
    /// What an agent needs to read it, and the text that every other agent reads in place of all of it.
    guard: Option<(ReadingNeeds, SharedString)>,
    /// How its text stands out.
    pub(crate) emphasis: ItemEmphasis,
}

/// How the text of an item stands out among the others (QUESTION-072).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemEmphasis {
    /// It does not.
    None,
    /// It is bold, as the heading of a few items.
    Bold,
    /// It is large, as the heading of a part of the list.
    Large,
}

impl ItemEmphasis {
    /// Returns the weight of the text.
    pub(crate) const fn weight(self) -> FontWeight {
        match self {
            Self::Bold => FontWeight::BOLD,
            Self::None | Self::Large => FontWeight::NORMAL,
        }
    }

    /// Returns the size of the text in `theme`.
    pub(crate) const fn size(self, theme: &Theme) -> f32 {
        match self {
            Self::None | Self::Bold => theme.fonts.user_interface_size.get(),
            Self::Large => theme.metrics.question_heading_size.get(),
        }
    }
}

impl QuestionItem {
    /// Creates the item shown as `text`, such as a file's name, on one line.
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), detail: None, path: None, link: None, guard: None, emphasis: ItemEmphasis::None }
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

    /// Returns the item with its detail as a link to the page of the web at `address`, such as the text of a license (QUESTION-071). An item without a detail
    /// shows the address. One that is not that of a web page makes no link.
    #[must_use]
    pub fn with_link(mut self, address: impl Into<SharedString>) -> Self {
        let address = address.into();
        if WebPages::is_address(&address) {
            self.detail = self.detail.or_else(|| Some(address.clone()));
            self.link = Some(address);
        }
        self
    }

    /// Returns the item with its text in bold, as the heading of the items below it (QUESTION-072).
    #[must_use]
    pub const fn bold(mut self) -> Self {
        self.emphasis = ItemEmphasis::Bold;
        self
    }

    /// Returns the item with its text in large letters, as the heading of a part of the list (QUESTION-072).
    #[must_use]
    pub const fn large(mut self) -> Self {
        self.emphasis = ItemEmphasis::Large;
        self
    }

    /// Returns the item as one that an agent reads only with `needs`. Every other agent reads `told` in place of its text, which says what kind of thing it is
    /// and tells nothing of this one, and no detail and no path. The dialog shows the person the item as it is.
    #[must_use]
    pub fn guarded(mut self, needs: impl Into<ReadingNeeds>, told: impl Into<SharedString>) -> Self {
        self.guard = Some((needs.into(), told.into()));
        self
    }

    /// Returns the item with the replacement character for each character that disguises one of its texts (QUESTION-068).
    pub(crate) fn cleaned(self) -> Self {
        Self {
            text: on_one_line(&self.text),
            detail: self.detail.as_ref().map(on_one_line),
            path: self.path,
            link: self.link,
            guard: self.guard.map(|(needs, told)| (needs, on_one_line(&told))),
            emphasis: self.emphasis,
        }
    }

    /// Returns the item as a line of text, for whoever asks right now.
    pub(crate) fn line(&self, app: &App) -> String {
        match (self.withheld(app), &self.detail) {
            (Some(told), _) => told.to_string(),
            (None, Some(detail)) => format!("{} {detail}", self.text),
            (None, None) => self.text.to_string(),
        }
    }

    /// Returns what whoever asks right now reads in place of the item, if they may not read it.
    fn withheld(&self, app: &App) -> Option<&SharedString> {
        self.guard.as_ref().filter(|(needs, _)| AgentPermissions::check_needs(app, needs).is_err()).map(|(_, told)| told)
    }

    /// Returns the item as state, for whoever asks right now.
    pub(crate) fn state(&self, app: &App) -> Value {
        if let Some(told) = self.withheld(app) {
            return json!({ "text": told.as_ref(), "detail": null, "path": null });
        }
        let mut state = json!({
            "text": self.text.as_ref(),
            "detail": self.detail.as_ref().map(SharedString::as_ref),
            "path": self.path.as_ref().map(|path| path.to_string_lossy()),
        });
        // Hardly any question has links, so the others do not name them.
        if let (Some(link), Some(fields)) = (&self.link, state.as_object_mut()) {
            fields.insert("link".to_owned(), json!(link.as_ref()));
        }
        state
    }
}
