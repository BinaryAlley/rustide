//! The [`FileToSearch`] type.

use std::path::{Path, PathBuf};

use rustide_platform::normalize_lexically;
use rustide_text::TextSnapshot;
use rustide_text_search::SearchedParts;

use crate::path_key::PathKey;

/// The reason for a file on another computer than the solution's (FINDFILES-018).
pub(crate) const ON_ANOTHER_COMPUTER: &str = "It is on another computer.";

/// A file that a search looks at, with its place among the others.
#[derive(Debug, Clone)]
pub(crate) struct FileToSearch {
    /// Its place among the others.
    pub(crate) key: PathKey,
    /// Its path: that of the document when it is open, and otherwise the one that the project or the folder gives it. It is empty for the text of a tool
    /// window.
    pub(crate) path: PathBuf,
    /// Where its text comes from.
    pub(crate) source: TextSource,
}

/// Where the text of a file comes from.
#[derive(Debug, Clone)]
pub(crate) enum TextSource {
    /// From the document that is open, as it was when the search began (FINDFILES-011).
    Document(TextSnapshot),
    /// The same, but only matches in these parts count. They are in this text, so it is searched as it was even when it was edited since.
    Part(TextSnapshot, SearchedParts),
    /// From the disk.
    Disk,
    /// From nowhere, for this reason: the file counts as unread.
    Closed(String),
}

impl FileToSearch {
    /// Creates the file at `path`, whose text comes from `source`.
    pub(crate) fn new(path: &Path, source: TextSource) -> Self {
        let path = normalize_lexically(path);
        Self { key: PathKey::new(&path), path, source }
    }

    /// Returns whether it is the text of a tool window, which is in no file.
    pub(crate) fn is_of_tool_window(&self) -> bool {
        self.path.as_os_str().is_empty()
    }
}
