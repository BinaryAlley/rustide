//! Matching the text of the filter box against changed files (GITCHANGES-082).

use crate::RepositoryPath;

/// The text of the filter box, lowered once for comparing it with many files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChangesFilter {
    /// The filter as it is typed, which is empty when nothing is filtered.
    text: String,
    /// The filter in lower case, for comparing without regard to case.
    lowered: String,
}

impl ChangesFilter {
    /// Creates the filter for `text`.
    pub(crate) fn new(text: &str) -> Self {
        Self { text: text.to_owned(), lowered: text.to_lowercase() }
    }

    /// Returns the filter as it is typed.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns whether nothing is filtered.
    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Returns whether the file at `path` is shown: its name or its folder contains the text, without regard to case (GITCHANGES-082).
    pub(crate) fn matches(&self, path: &RepositoryPath) -> bool {
        if self.is_empty() {
            return true;
        }
        let bytes = path.as_bytes();
        let (folder, name) = match bytes.iter().rposition(|byte| *byte == b'/') {
            Some(slash) => (bytes.get(..slash).unwrap_or_default(), bytes.get(slash.saturating_add(1)..).unwrap_or_default()),
            None => (&[][..], bytes),
        };
        if String::from_utf8_lossy(folder).to_lowercase().contains(&self.lowered) {
            return true;
        }
        String::from_utf8_lossy(name).to_lowercase().contains(&self.lowered)
    }
}

#[cfg(test)]
#[path = "../tests/unit/changes_filter.rs"]
mod tests;
