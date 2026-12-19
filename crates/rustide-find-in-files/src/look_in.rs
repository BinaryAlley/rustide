//! The [`LookIn`] type.

use crate::chosen_folders::ChosenFolders;

/// The places to look in that a search can be given (FINDFILES-010). As a text, such as in the settings file, it is the name of a place, or the paths of
/// folders.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) enum LookIn {
    /// The files of every project and solution folder.
    #[default]
    EntireSolution,
    /// The files of the project that the active document belongs to.
    CurrentProject,
    /// The folder of the active document and those below it.
    CurrentDirectory,
    /// Every open document.
    AllOpenDocuments,
    /// The active document.
    CurrentDocument,
    /// The folders that somebody named, and those below them (FINDFILES-076).
    Folders(ChosenFolders),
}

impl LookIn {
    /// Every place that is always in the list, in its order. The folders that were searched last stand behind them.
    pub(crate) const PLACES: [Self; 5] = [Self::EntireSolution, Self::CurrentProject, Self::CurrentDirectory, Self::AllOpenDocuments, Self::CurrentDocument];

    /// Returns the place that the argument `text` of a command names, or the folders whose paths it has.
    ///
    /// # Errors
    ///
    /// Returns why it is neither.
    pub(crate) fn from_argument(text: &str) -> Result<Self, String> {
        Self::PLACES.into_iter().find(|place| place.name() == text).map_or_else(|| ChosenFolders::new(text).map(Self::Folders), Ok)
    }

    /// Returns what commands, states and the settings file call the place. Folders are called as they were written.
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::EntireSolution => "entire-solution",
            Self::CurrentProject => "current-project",
            Self::CurrentDirectory => "current-directory",
            Self::AllOpenDocuments => "all-open-documents",
            Self::CurrentDocument => "current-document",
            Self::Folders(folders) => folders.text(),
        }
    }

    /// Returns whether files can be among those of the place that are not open (FINDFILES-059).
    pub(crate) const fn has_closed_files(&self) -> bool {
        match self {
            Self::EntireSolution | Self::CurrentProject | Self::CurrentDirectory | Self::Folders(_) => true,
            Self::AllOpenDocuments | Self::CurrentDocument => false,
        }
    }

    /// Returns what the list calls the place.
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::EntireSolution => "Entire solution",
            Self::CurrentProject => "Current project",
            Self::CurrentDirectory => "Current directory",
            Self::AllOpenDocuments => "All open documents",
            Self::CurrentDocument => "Current document",
            Self::Folders(folders) => folders.text(),
        }
    }
}

impl TryFrom<String> for LookIn {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::from_argument(&text)
    }
}

impl From<LookIn> for String {
    fn from(look_in: LookIn) -> Self {
        look_in.name().to_owned()
    }
}

#[cfg(test)]
#[path = "../tests/unit/look_in.rs"]
mod tests;
