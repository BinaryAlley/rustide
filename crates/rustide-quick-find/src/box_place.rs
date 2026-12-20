//! The [`BoxPlace`] type.

use std::path::Path;

use gpui::App;
use rustide_commands::CommandId;
use rustide_user_interface::{CommandDispatcher, SolutionService};
use serde_json::{Value, json};

use crate::searched_text::SearchedText;

/// The command of Find in Files that searches many files, without which only the document can be searched (QUICKFIND-030).
pub(crate) const FIND_ALL_IN_FILES: CommandId = CommandId::new("find-in-files.find-all");

/// Where Quick Find searches (QUICKFIND-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxPlace {
    /// The declaration or the paragraph around the caret (QUICKFIND-038).
    CurrentBlock,
    /// What is selected (QUICKFIND-034).
    Selection,
    /// The document.
    CurrentDocument,
    /// The whole text that a tool window shows, such as the chosen output (QUICKFIND-036).
    CurrentWindow,
    /// Every open document.
    AllOpenDocuments,
    /// The project of the document.
    CurrentProject,
    /// Every project.
    EntireSolution,
}

impl BoxPlace {
    /// Every place, in the order of the list.
    const ALL: [Self; 7] =
        [Self::CurrentBlock, Self::Selection, Self::CurrentDocument, Self::CurrentWindow, Self::AllOpenDocuments, Self::CurrentProject, Self::EntireSolution];

    /// Returns the places that are offered now for `text`: the project and the solution only while there is one (QUICKFIND-035), and a selection and a block
    /// when the text has one to search in. What is wider goes by the document at `path`: the text itself, or for a tool window the active one, if there is one.
    pub(crate) fn offered(text: &SearchedText, path: Option<&Path>, (has_selection, has_block): (bool, bool), app: &App) -> Vec<Self> {
        let has_files = || CommandDispatcher::is_implemented(app, FIND_ALL_IN_FILES);
        let tree = || SolutionService::main(app)?.read(app).tree();
        let is_offered = |place: &Self| match place {
            Self::CurrentBlock => has_block,
            Self::Selection => has_selection,
            Self::CurrentDocument | Self::CurrentWindow => *place == text.whole(),
            Self::AllOpenDocuments => path.is_some() && has_files(),
            Self::CurrentProject => has_files() && path.is_some_and(|document| tree().is_some_and(|known| known.project_of(document).is_some())),
            Self::EntireSolution => has_files() && tree().is_some(),
        };
        Self::ALL.into_iter().filter(is_offered).collect()
    }

    /// Returns whether the place has other files than the document, so that Find in Files searches it.
    pub(crate) const fn is_wider(self) -> bool {
        match self {
            Self::CurrentBlock | Self::Selection | Self::CurrentDocument | Self::CurrentWindow => false,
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
            Self::CurrentBlock => "current-block",
            Self::Selection => "selection",
            Self::CurrentDocument => "current-document",
            Self::CurrentWindow => "current-window",
            Self::AllOpenDocuments => "all-open-documents",
            Self::CurrentProject => "current-project",
            Self::EntireSolution => "entire-solution",
        }
    }

    /// Returns what the box calls the place. A block has its declaration behind that.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::CurrentBlock => "Current block",
            Self::Selection => "Selection",
            Self::CurrentDocument => "Current document",
            Self::CurrentWindow => "Current window",
            Self::AllOpenDocuments => "All open documents",
            Self::CurrentProject => "Current project",
            Self::EntireSolution => "Entire solution",
        }
    }

    /// Returns the place as state (QUICKFIND-043), which the box calls `label`. Every place can be searched.
    pub(crate) fn to_json(self, label: &str) -> Value {
        json!({ "name": self.name(), "label": label, "isImplemented": true })
    }
}
