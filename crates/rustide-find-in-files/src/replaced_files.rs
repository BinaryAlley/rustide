//! The [`ReplacedFiles`] and [`UnwrittenFile`] types.

use std::path::PathBuf;

use serde_json::{Value, json};

/// What a replacement did beside listing the new lines (FINDFILES-055, FINDFILES-057).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ReplacedFiles {
    /// How many matches were replaced.
    pub(crate) replacement_count: u64,
    /// In how many files.
    pub(crate) file_count: u64,
    /// How many files were left as they are although they have matches.
    pub(crate) unwritten_count: u64,
    /// Those of them that are named.
    pub(crate) unwritten_files: Vec<UnwrittenFile>,
}

/// A file with matches that was left as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnwrittenFile {
    /// Its path.
    pub(crate) path: PathBuf,
    /// Why, in a sentence.
    pub(crate) reason: String,
}

impl ReplacedFiles {
    /// Adds what came after all that is here.
    pub(crate) fn add(&mut self, others: Self) {
        self.replacement_count = self.replacement_count.saturating_add(others.replacement_count);
        self.file_count = self.file_count.saturating_add(others.file_count);
        self.unwritten_count = self.unwritten_count.saturating_add(others.unwritten_count);
        self.unwritten_files.extend(others.unwritten_files);
    }

    /// Returns the files that were left as they are as automation shows them.
    pub(crate) fn unwritten_to_json(&self) -> Value {
        self.unwritten_files.iter().map(|file| json!({ "path": file.path.display().to_string(), "reason": file.reason })).collect()
    }

    /// Returns the sentences for the status bar that say what was done, after the replacement ended or `was_stopped` (FINDFILES-051).
    pub(crate) fn message(&self, was_stopped: bool) -> String {
        let counted = |count: u64, one: &str, several: &str| if count == 1 { format!("1 {one}") } else { format!("{count} {several}") };
        let mut message = match self.replacement_count {
            0 => "Nothing was replaced.".to_owned(),
            count => format!("Replaced {} in {}.", counted(count, "match", "matches"), counted(self.file_count, "file", "files")),
        };
        if self.unwritten_count > 0 {
            message = format!("{message} {} could not be changed.", counted(self.unwritten_count, "file", "files"));
        }
        if was_stopped {
            message.push_str(" The replacement was stopped.");
        }
        message
    }
}

#[cfg(test)]
#[path = "../tests/unit/replaced_files.rs"]
mod tests;
