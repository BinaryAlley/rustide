//! The [`Grouping`] and [`GroupLevel`] types.

use rustide_user_interface::Setting;
use serde::{Deserialize, Serialize};

/// How the user groups the results, which stays for the next search and the next run (FINDFILES-072).
pub(crate) const GROUP_BY_SETTING: Setting<Grouping> = Setting {
    name: "find-in-files.group-by",
    default: Grouping::PATH_THEN_FILE,
    description: "How the results of Find in Files are grouped: none, or the levels path, file and extension from the outermost on, joined by -then-, such as path-then-file.",
};

/// Whether the results are shown as plain text, in every window with results.
pub(crate) const LIST_VIEW_SETTING: Setting<bool> = Setting {
    name: "find-in-files.list-view",
    default: false,
    description: "Whether the results of Find in Files are shown as plain text, one line for each, instead of as a list with columns and groups.",
};

/// What joins the names of the levels of a grouping.
const JOINT: &str = "-then-";

/// What a grouping without levels is called.
const NO_LEVELS: &str = "none";

/// A level of the groups in which the results stand (FINDFILES-088).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GroupLevel {
    /// The folder of the file.
    Path,
    /// The file.
    File,
    /// What its name ends in.
    Extension,
}

/// Which groups the results stand in: any of the levels, each inside of the one before it (FINDFILES-032, FINDFILES-088).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct Grouping([Option<GroupLevel>; GroupLevel::ALL.len()]);

impl GroupLevel {
    /// Every level, in the order in which the menu shows those that are off.
    pub(crate) const ALL: [Self; 3] = [Self::Path, Self::File, Self::Extension];

    /// Returns the level that commands call `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn from_name(name: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|level| level.name() == name).ok_or_else(|| format!("There is no level of groups called \"{name}\"."))
    }

    /// Returns what commands, states and the settings file call the level.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::File => "file",
            Self::Extension => "extension",
        }
    }

    /// Returns what the menu calls the level.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Path => "Path",
            Self::File => "File",
            Self::Extension => "Extension",
        }
    }
}

impl Default for Grouping {
    fn default() -> Self {
        Self::PATH_THEN_FILE
    }
}

impl Grouping {
    /// The groupings that the box in the toolbar always offers, in their order. They are those that the rows have in the order of the search.
    pub(crate) const ALWAYS_OFFERED: [Self; 3] = [Self::PATH, Self::PATH_THEN_FILE, Self::NONE];
    /// No groups: only the results have rows.
    pub(crate) const NONE: Self = Self([None; GroupLevel::ALL.len()]);
    /// The folders, with the results right below them.
    pub(crate) const PATH: Self = Self([Some(GroupLevel::Path), None, None]);
    /// The folders, the files below them, and the results below these.
    pub(crate) const PATH_THEN_FILE: Self = Self([Some(GroupLevel::Path), Some(GroupLevel::File), None]);

    /// Returns the grouping that commands and the settings file call `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn from_name(name: &str) -> Result<Self, String> {
        if name == NO_LEVELS {
            return Ok(Self::NONE);
        }
        let mut grouping = Self::NONE;
        for part in name.split(JOINT) {
            let level = GroupLevel::from_name(part).map_err(|_| format!("There is no grouping called \"{name}\"."))?;
            if grouping.has(level) {
                return Err(format!("The grouping \"{name}\" has the level {part} twice."));
            }
            grouping = grouping.with_toggled(level);
        }
        Ok(grouping)
    }

    /// Returns the levels, from the outermost to the innermost.
    pub(crate) fn levels(self) -> impl Iterator<Item = GroupLevel> {
        self.0.into_iter().flatten()
    }

    /// Returns whether `level` is one of them.
    pub(crate) fn has(self, level: GroupLevel) -> bool {
        self.0.contains(&Some(level))
    }

    /// Returns whether folders have rows.
    pub(crate) fn has_folders(self) -> bool {
        self.has(GroupLevel::Path)
    }

    /// Returns whether files have rows.
    pub(crate) fn has_files(self) -> bool {
        self.has(GroupLevel::File)
    }

    /// Returns the grouping without `level` if it has that, and otherwise with it as the innermost one.
    #[must_use]
    pub(crate) fn with_toggled(self, level: GroupLevel) -> Self {
        let added = (!self.has(level)).then_some(level);
        let mut levels = self.levels().filter(|known| *known != level).chain(added);
        Self(Self::NONE.0.map(|_| levels.next()))
    }

    /// Returns what commands, states and the settings file call the grouping.
    pub(crate) fn name(self) -> String {
        let names: Vec<&str> = self.levels().map(GroupLevel::name).collect();
        if names.is_empty() { NO_LEVELS.to_owned() } else { names.join(JOINT) }
    }

    /// Returns what the box in the toolbar calls the grouping.
    pub(crate) fn label(self) -> String {
        let labels: Vec<&str> = self.levels().map(GroupLevel::label).collect();
        match labels.split_last() {
            None => "No Grouping".to_owned(),
            Some((only, [])) => format!("{only} only"),
            Some((last, others)) => format!("{} then {last}", others.join(", ")),
        }
    }

    /// Returns whether the rows of the groups stand in the order in which a search goes through the files, so that new results always come at the end.
    pub(crate) fn is_in_search_order(self) -> bool {
        Self::ALWAYS_OFFERED.contains(&self)
    }
}

impl TryFrom<String> for Grouping {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        Self::from_name(&name)
    }
}

impl From<Grouping> for String {
    fn from(grouping: Grouping) -> Self {
        grouping.name()
    }
}

#[cfg(test)]
#[path = "../tests/unit/grouping.rs"]
mod tests;
