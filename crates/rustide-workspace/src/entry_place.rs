//! The [`EntryPlace`] type.

use std::path::PathBuf;

use crate::SourcePosition;

/// The place in a file that an entry of the Error List points to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntryPlace {
    /// The file.
    pub path: PathBuf,
    /// Where the code starts, if more than the file is known.
    pub start: Option<SourcePosition>,
    /// Where it ends, if that is known.
    pub end: Option<SourcePosition>,
}
