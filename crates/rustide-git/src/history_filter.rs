//! The [`HistoryFilter`] type: how the Filter History box finds commits (GITHISTORY-022).

use crate::HistoryCommit;

/// What a filter matches against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryFilterField {
    /// The message contains the text, or the id starts with it (GITHISTORY-022).
    All,
    /// The message contains the text.
    Message,
    /// The id starts with the text.
    Id,
    /// The commits touch the file or folder that the text names; Git reads only those (GITCHANGES-083).
    File,
    /// The author's name or e-mail address contains the text.
    Author,
}

impl HistoryFilterField {
    /// Returns the name that the `field` argument of `git.set-history-filter` uses.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Message => "message",
            Self::Id => "id",
            Self::File => "file",
            Self::Author => "author",
        }
    }

    /// Returns the field named `name`, or `None` when there is none.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim().to_lowercase().as_str() {
            "" | "all" => Some(Self::All),
            "message" => Some(Self::Message),
            "id" => Some(Self::Id),
            "file" => Some(Self::File),
            "author" => Some(Self::Author),
            _ => None,
        }
    }
}

/// What the Filter History box looks for (GITHISTORY-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryFilter {
    /// The text typed into the box.
    pub(crate) text: String,
    /// What it is matched against.
    pub(crate) field: HistoryFilterField,
}

impl HistoryFilter {
    /// Creates a filter for `text` that looks in `field`.
    pub(crate) fn new(text: impl Into<String>, field: HistoryFilterField) -> Self {
        Self { text: text.into(), field }
    }

    /// Returns whether it has text to look for.
    pub(crate) fn is_active(&self) -> bool {
        !self.text.trim().is_empty()
    }

    /// Returns whether the commit `commit` matches.
    pub(crate) fn matches(&self, commit: &HistoryCommit) -> bool {
        let wanted = self.text.trim().to_lowercase();
        if wanted.is_empty() {
            return true;
        }
        let message = commit.message.to_lowercase();
        let id = commit.id.to_lowercase();
        match self.field {
            HistoryFilterField::All => message.contains(&wanted) || id.starts_with(&wanted),
            HistoryFilterField::Message => message.contains(&wanted),
            HistoryFilterField::Id => id.starts_with(&wanted),
            HistoryFilterField::File => true,
            HistoryFilterField::Author => commit.author.name.to_lowercase().contains(&wanted) || commit.author.email.to_lowercase().contains(&wanted),
        }
    }
}

/// The texts that earlier searches of Filter History had, with the field each looked in, for its drop-down arrow (GITHISTORY-022).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EarlierFilters {
    /// The earlier texts, the most recent first, each once.
    entries: Vec<String>,
    /// The field each earlier text looked in, parallel to `entries`.
    fields: Vec<HistoryFilterField>,
}

impl EarlierFilters {
    /// Returns the earlier texts, the most recent first.
    pub(crate) fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Returns the field that the earlier text at `index` looked in.
    pub(crate) fn field_of(&self, index: usize) -> HistoryFilterField {
        self.fields.get(index).copied().unwrap_or(HistoryFilterField::All)
    }

    /// Notes that the text `text` was searched in the field `field`: it becomes the first earlier one, and its earlier place goes.
    pub(crate) fn remember_filter(&mut self, text: &str, field: HistoryFilterField) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(index) = self.entries.iter().position(|entry| entry == trimmed) {
            self.entries.remove(index);
            self.fields.remove(index);
        }
        self.entries.insert(0, trimmed.to_owned());
        self.fields.insert(0, field);
        self.entries.truncate(20);
        self.fields.truncate(20);
    }

    /// Notes that the text `text` was searched with no particular field: it becomes the first earlier one, and its earlier place goes.
    #[cfg(test)]
    pub(crate) fn remember(&mut self, text: &str) {
        self.remember_filter(text, HistoryFilterField::All);
    }

    /// Returns whether nothing was searched yet, as the list is empty at first (GITHISTORY-022).
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
#[path = "../tests/unit/history_filter.rs"]
mod tests;
