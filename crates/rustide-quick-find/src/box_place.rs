//! The [`BoxPlace`] type.

use gpui::App;
use rustide_commands::CommandId;
use rustide_user_interface::CommandDispatcher;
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

    /// Returns the places that there are now. `has_lines_selected` says whether several lines are selected.
    pub(crate) fn available(has_lines_selected: bool, app: &App) -> impl Iterator<Item = Self> + use<> {
        let has_files = CommandDispatcher::is_implemented(app, FIND_ALL_IN_FILES);
        Self::ALL.into_iter().filter(move |place| match place {
            Self::Selection => has_lines_selected,
            Self::CurrentDocument => true,
            Self::AllOpenDocuments | Self::CurrentProject | Self::EntireSolution => has_files,
        })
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
            Self::CurrentDocument => true,
            Self::Selection | Self::AllOpenDocuments | Self::CurrentProject | Self::EntireSolution => false,
        }
    }

    /// Returns the place as state (QUICKFIND-043).
    pub(crate) fn to_json(self) -> Value {
        json!({ "name": self.name(), "isImplemented": self.is_implemented() })
    }
}
