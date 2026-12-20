//! The [`BoxPlace`] type.

use std::path::Path;

use gpui::App;
use rustide_commands::CommandId;
use rustide_user_interface::{CommandDispatcher, SolutionService};
use serde_json::{Value, json};

/// The command of Find in Files that searches many files, without which only the document can be searched (QUICKFIND-030).
pub(crate) const FIND_ALL_IN_FILES: CommandId = CommandId::new("find-in-files.find-all");

/// Where Quick Find searches (QUICKFIND-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxPlace {
    /// What is selected, while that goes on over several lines.
    Selection,
    /// The document.
    CurrentDocument,
    /// Every open document.
    AllOpenDocuments,
    /// The project of the document.
    CurrentProject,
    /// Every project.
    EntireSolution,
}

impl BoxPlace {
    /// Every place, in the order of the list.
    const ALL: [Self; 5] = [Self::Selection, Self::CurrentDocument, Self::AllOpenDocuments, Self::CurrentProject, Self::EntireSolution];

    /// Returns the places that are offered now for the document at `path`. `has_selection` says whether something is selected in it.
    pub(crate) fn offered(path: &Path, has_selection: bool, app: &App) -> Vec<Self> {
        Self::ALL.into_iter().filter(|place| place.is_offered(path, has_selection, app)).collect()
    }

    /// Returns whether the place is offered now for the document at `path`: the project and the solution only while there is one (QUICKFIND-035).
    pub(crate) fn is_offered(self, path: &Path, has_selection: bool, app: &App) -> bool {
        let has_files = || CommandDispatcher::is_implemented(app, FIND_ALL_IN_FILES);
        let tree = || SolutionService::main(app)?.read(app).tree();
        match self {
            Self::Selection => has_selection,
            Self::CurrentDocument => true,
            Self::AllOpenDocuments => has_files(),
            Self::CurrentProject => has_files() && tree().is_some_and(|known| known.project_of(path).is_some()),
            Self::EntireSolution => has_files() && tree().is_some(),
        }
    }

    /// Returns whether the place has other files than the document, so that Find in Files searches it.
    pub(crate) const fn is_wider(self) -> bool {
        match self {
            Self::Selection | Self::CurrentDocument => false,
            Self::AllOpenDocuments | Self::CurrentProject | Self::EntireSolution => true,
        }
    }

    /// Returns the place that commands call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.name() == name)
    }

    /// Returns what commands and states call the place.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Selection => "selection",
            Self::CurrentDocument => "current-document",
            Self::AllOpenDocuments => "all-open-documents",
            Self::CurrentProject => "current-project",
            Self::EntireSolution => "entire-solution",
        }
    }

    /// Returns what the box calls the place.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Selection => "Selection",
            Self::CurrentDocument => "Current document",
            Self::AllOpenDocuments => "All open documents",
            Self::CurrentProject => "Current project",
            Self::EntireSolution => "Entire solution",
        }
    }

    /// Returns whether the place can be searched yet (AGENTS.md rule 30).
    pub(crate) const fn is_implemented(self) -> bool {
        match self {
            Self::CurrentDocument | Self::AllOpenDocuments | Self::CurrentProject | Self::EntireSolution => true,
            Self::Selection => false,
        }
    }

    /// Returns the place as state (QUICKFIND-043).
    pub(crate) fn to_json(self) -> Value {
        json!({ "name": self.name(), "isImplemented": self.is_implemented() })
    }
}
