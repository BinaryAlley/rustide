//! The [`Grouping`] type.

use rustide_user_interface::Setting;

/// How the user groups the results, which stays for the next search and the next run (FINDFILES-072).
pub(crate) const GROUP_BY_SETTING: Setting<Grouping> = Setting {
    name: "find-in-files.group-by",
    default: Grouping::PathThenFile,
    description: "How the results of Find in Files are grouped: path, path-then-file or none.",
};

/// Whether the results are shown as plain text, in every window with results.
pub(crate) const LIST_VIEW_SETTING: Setting<bool> = Setting {
    name: "find-in-files.list-view",
    default: false,
    description: "Whether the results of Find in Files are shown as plain text, one line for each, instead of as a list with columns and groups.",
};

/// Which groups the results stand in (FINDFILES-032).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Grouping {
    /// The folders, with the results right below them.
    Path,
    /// The folders, the files below them, and the results below these.
    #[default]
    PathThenFile,
    /// None: only the results have rows.
    None,
}

impl Grouping {
    /// Every grouping, in the order in which the list shows them.
    pub(crate) const ALL: [Self; 3] = [Self::Path, Self::PathThenFile, Self::None];

    /// Returns the grouping that the argument `name` of a command names.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn from_argument(name: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|grouping| grouping.name() == name).ok_or_else(|| format!("There is no grouping called \"{name}\"."))
    }

    /// Returns what commands, states and the settings file call the grouping.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::PathThenFile => "path-then-file",
            Self::None => "none",
        }
    }

    /// Returns what the list calls the grouping.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Path => "Path only",
            Self::PathThenFile => "Path then File",
            Self::None => "No Grouping",
        }
    }

    /// Returns whether folders have rows.
    pub(crate) const fn has_folders(self) -> bool {
        match self {
            Self::Path | Self::PathThenFile => true,
            Self::None => false,
        }
    }

    /// Returns whether files have rows.
    pub(crate) const fn has_files(self) -> bool {
        match self {
            Self::PathThenFile => true,
            Self::Path | Self::None => false,
        }
    }
}
