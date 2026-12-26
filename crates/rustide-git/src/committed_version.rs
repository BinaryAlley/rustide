//! The [`CommittedVersion`] type.

use std::time::SystemTime;

use rustide_text::TextError;
use rustide_workspace::TextFile;

use crate::GitMessage;

/// What Git tells of the version of a file in a commit (GITLINK-027).
///
/// The version is what a checkout would write, so that it can be compared with the file on the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommittedVersion {
    /// It is a text.
    Text {
        /// The text with its line breaks as they are, its encoding, which says whether it has a byte order mark, and its line ending.
        file: TextFile,
        /// Its size in bytes.
        size: u64,
        /// When the commit was made, unless that is not known.
        date: Option<SystemTime>,
    },
    /// It is no text, as opening a file decides it.
    NotText {
        /// Why not.
        reason: TextError,
        /// Its size in bytes.
        size: u64,
        /// When the commit was made, unless that is not known.
        date: Option<SystemTime>,
    },
    /// It is larger than what is read.
    TooLarge {
        /// The size in bytes that Git stores, or `None` when only a filter makes the version too large.
        size: Option<u64>,
        /// When the commit was made, unless that is not known.
        date: Option<SystemTime>,
    },
    /// The commit has no file of that path.
    NotThere,
    /// It cannot be read.
    Unreadable {
        /// What Git said.
        message: GitMessage,
    },
}
