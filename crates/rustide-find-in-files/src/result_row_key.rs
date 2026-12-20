//! The [`ResultRowKey`] type.

use std::fmt;

use crate::grouping::{GroupLevel, Grouping};

/// What the name of a folder's row begins with.
const FOLDER: &str = "folder";

/// What the name of a file's row begins with.
const FILE: &str = "file";

/// What the name of any other group's row begins with.
const GROUP: &str = "group";

/// What the line that repeats the search is called.
const SEARCH: &str = "search";

/// What tells a row of the results from every other, also from those of other searches. Commands and states write it as the id of a result, as `folder` or
/// `file` with two numbers, or as `group` with these and its level and grouping.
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
    /// A group that unites files or folders from everywhere (FINDFILES-088).
    Group {
        /// The id of the first result of the search.
        first_id: u64,
        /// The index of the first file in the group.
        index: usize,
        /// What the group unites.
        level: GroupLevel,
        /// The grouping that it belongs to.
        grouping: Grouping,
    },
    /// The result with this id.
    Result(u64),
    /// The line of List View that repeats the search (FINDFILES-088). Nothing can be done with it, so no text names it.
    Search,
}

impl ResultRowKey {
    /// Returns the key that is written as `text`, or `None` when it is none.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let Some((kind, numbers)) = text.split_once('-') else { return text.parse().ok().map(Self::Result) };
        let (first_text, index_text) = numbers.split_once('-')?;
        let first_id = first_text.parse().ok()?;
        if kind == GROUP {
            let mut parts = index_text.splitn(3, '-');
            let index = parts.next()?.parse().ok()?;
            let level = GroupLevel::from_name(parts.next()?).ok()?;
            let grouping = Grouping::from_name(parts.next()?).ok().filter(|known| known.has(level))?;
            return Some(Self::Group { first_id, index, level, grouping });
        }
        let index = index_text.parse().ok()?;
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
            Self::Group { first_id, index, level, grouping } => write!(formatter, "{GROUP}-{first_id}-{index}-{}-{}", level.name(), grouping.name()),
            Self::Result(id) => write!(formatter, "{id}"),
            Self::Search => formatter.write_str(SEARCH),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/result_row_key.rs"]
mod tests;
