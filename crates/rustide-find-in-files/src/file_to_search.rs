//! The [`FileToSearch`] type.

use std::path::{Path, PathBuf};

use rustide_platform::normalize_lexically;
use rustide_text::TextSnapshot;
use rustide_text_search::SearchedParts;
use rustide_user_interface::LineFiles;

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
    /// From a tool window whose lines are about files, as it was when the search began. With `parts` only matches in those count.
    ToolWindow {
        /// The text.
        text: TextSnapshot,
        /// The parts, if only some of it is searched.
        parts: Option<SearchedParts>,
        /// The files that its lines are about.
        files: LineFiles,
    },
    /// From the disk.
    Disk,
    /// From nowhere, for this reason: the file counts as unread.
    Closed(String),
}

impl TextSource {
    /// Returns the parts in which alone matches count, or `None` when they count everywhere.
    pub(crate) const fn parts(&self) -> Option<&SearchedParts> {
        match self {
            Self::Part(_, parts) => Some(parts),
            Self::ToolWindow { parts, .. } => parts.as_ref(),
            Self::Document(_) | Self::Disk | Self::Closed(_) => None,
        }
    }

    /// Returns the text when somebody showed it as the search began.
    pub(crate) const fn shown_text(&self) -> Option<&TextSnapshot> {
        match self {
            Self::Document(text) | Self::Part(text, _) | Self::ToolWindow { text, .. } => Some(text),
            Self::Disk | Self::Closed(_) => None,
        }
    }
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
