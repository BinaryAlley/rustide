//! The [`EntryProject`] type.

use std::path::PathBuf;

/// The project that an entry of the Error List belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntryProject {
    /// The project's file, which identifies it.
    pub path: PathBuf,
    /// Its name, as the list shows it.
    pub name: String,
}
