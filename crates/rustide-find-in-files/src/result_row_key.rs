//! The [`ResultRowKey`] type.

use std::fmt;

/// What the name of a folder's row begins with.
const FOLDER: &str = "folder";

/// What the name of a file's row begins with.
const FILE: &str = "file";

/// What tells a row of the results from every other, also from those of other searches. Commands and states write it as the id of a result, or as `folder` or
/// `file` with two numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResultRowKey {
    /// A folder.
    Folder {
        /// The id of the first result of the search.
        first_id: u64,
        /// The folder's index.
        index: usize,
    },
    /// A file.
    File {
        /// The id of the first result of the search.
        first_id: u64,
        /// The file's index.
        index: usize,
    },
    /// The result with this id.
    Result(u64),
}

impl ResultRowKey {
    /// Returns the key that is written as `text`, or `None` when it is none.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let Some((kind, numbers)) = text.split_once('-') else { return text.parse().ok().map(Self::Result) };
        let (first_text, index_text) = numbers.split_once('-')?;
        let (first_id, index) = (first_text.parse().ok()?, index_text.parse().ok()?);
        match kind {
            FOLDER => Some(Self::Folder { first_id, index }),
            FILE => Some(Self::File { first_id, index }),
            _ => None,
        }
    }
}

impl fmt::Display for ResultRowKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder { first_id, index } => write!(formatter, "{FOLDER}-{first_id}-{index}"),
            Self::File { first_id, index } => write!(formatter, "{FILE}-{first_id}-{index}"),
            Self::Result(id) => write!(formatter, "{id}"),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_row_key.rs"]
mod tests;
