//! The [`LookIn`] type.

/// The places to look in that a search can be given (FINDFILES-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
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
}

impl LookIn {
    /// Every place, in the order in which the list shows them.
    pub(crate) const ALL: [Self; 5] = [Self::EntireSolution, Self::CurrentProject, Self::CurrentDirectory, Self::AllOpenDocuments, Self::CurrentDocument];

    /// Returns the place that the argument `name` of a command names.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn from_argument(name: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|place| place.name() == name).ok_or_else(|| format!("There is no place to look in called \"{name}\"."))
    }

    /// Returns what commands, states and the settings file call the place.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::EntireSolution => "entire-solution",
            Self::CurrentProject => "current-project",
            Self::CurrentDirectory => "current-directory",
            Self::AllOpenDocuments => "all-open-documents",
            Self::CurrentDocument => "current-document",
        }
    }

    /// Returns whether files can be among those of the place that are not open (FINDFILES-059).
    pub(crate) const fn has_closed_files(self) -> bool {
        match self {
            Self::EntireSolution | Self::CurrentProject | Self::CurrentDirectory => true,
            Self::AllOpenDocuments | Self::CurrentDocument => false,
        }
    }

    /// Returns what the list calls the place.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::EntireSolution => "Entire solution",
            Self::CurrentProject => "Current project",
            Self::CurrentDirectory => "Current directory",
            Self::AllOpenDocuments => "All open documents",
            Self::CurrentDocument => "Current document",
        }
    }
}
