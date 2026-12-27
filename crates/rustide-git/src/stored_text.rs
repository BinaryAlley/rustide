//! The [`StoredText`] type.

use crate::RepositoryPath;

/// The text of a file as Git has stored it for a commit, whose lines are those that Git counts (GITLINK-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredText {
    /// The path of the file, spelled as the commit has it.
    pub path: RepositoryPath,
    /// The text, without a byte order mark.
    pub text: String,
}

impl StoredText {
    /// Returns how many lines Git counts in it: a line ends with a line feed, and what follows the last one is a line too unless it is empty.
    pub fn line_count(&self) -> usize {
        let has_open_end = !self.text.is_empty() && !self.text.ends_with('\n');
        self.text.bytes().filter(|byte| *byte == b'\n').count().saturating_add(usize::from(has_open_end))
    }
}

#[cfg(test)]
#[path = "../tests/unit/stored_text.rs"]
mod tests;
