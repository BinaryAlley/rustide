//! The [`Bookmark`] type, its folder, and what names both.

use std::{path::Path, sync::Arc};

use rustide_workspace::SourcePosition;

/// Names a bookmark for as long as Rustide runs, also when its text moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BookmarkId(u64);

/// Names a folder for as long as Rustide runs, also when it is called something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FolderId(u64);

/// A line that the user wants to come back to. Clones share the texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bookmark {
    /// The path of the file, written plainly.
    pub(crate) path: Arc<Path>,
    /// The first character of the line that is not white space, with which the bookmark stays. There is no column where that is not known, and for an empty
    /// line, whose start it is then.
    pub(crate) place: SourcePosition,
    /// The name.
    pub(crate) name: Arc<str>,
    /// Whether the commands go to it.
    pub(crate) is_enabled: bool,
    /// The folder that it is in.
    pub(crate) folder: Option<FolderId>,
}

/// A folder for bookmarks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BookmarkFolder {
    /// What names it.
    pub(crate) id: FolderId,
    /// What it is called. No other one is called the same, whatever its capitals.
    pub(crate) name: Arc<str>,
}

impl BookmarkId {
    /// Creates the identifier with `number`.
    pub(crate) const fn new(number: u64) -> Self {
        Self(number)
    }
}

impl FolderId {
    /// Creates the identifier with `number`.
    pub(crate) const fn new(number: u64) -> Self {
        Self(number)
    }
}
