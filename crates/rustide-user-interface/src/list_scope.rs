//! The [`ListScope`] type: the choices of the scope box of a list, such as the Error List and the Task List, and the files that each of them means.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use gpui::{App, Entity};
use rustide_workspace::SolutionTree;

use crate::{DocumentEntry, DocumentWell, FileKey};

/// Which items a list shows by the files that they are in (ERRORLIST-019, TASKLIST-035).
///
/// The list keeps the scope. Whenever the scope or the open documents change, it takes the documents on the user interface thread
/// ([`ScopeDocument::open_in`]) and works out in the background which files are meant ([`Self::files`]) and what the title of its window says
/// ([`Self::title`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListScope {
    /// Every item.
    #[default]
    EntireSolution,
    /// Those of the project of the active document.
    CurrentProject,
    /// Those of the active document.
    CurrentDocument,
    /// Those of the open documents with unsaved changes.
    ChangedDocuments,
    /// Those of all open documents.
    OpenDocuments,
}

/// A document that is open, as far as a scope asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDocument {
    /// Its file.
    pub path: PathBuf,
    /// Whether it is the active one.
    pub is_active: bool,
    /// Whether it has unsaved changes.
    pub is_dirty: bool,
}

/// The files whose items a scope shows at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeFiles {
    /// Every file.
    All,
    /// The files of the project with this project file, or none when the active document belongs to no project.
    Project(Option<FileKey>),
    /// These files.
    Files(HashSet<FileKey>),
}

impl ListScope {
    /// Every scope, in the order of the list of the box (ERRORLIST-019, TASKLIST-035).
    pub const ALL: [Self; 5] = [Self::EntireSolution, Self::CurrentProject, Self::CurrentDocument, Self::ChangedDocuments, Self::OpenDocuments];

    /// Returns the scope that a command calls `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such scope, with the names of those that there are.
    pub fn from_argument(name: &str) -> Result<Self, String> {
        let names = || Self::ALL.map(Self::name).join(", ");
        Self::ALL.into_iter().find(|scope| scope.name() == name).ok_or_else(|| format!("There is no scope called \"{name}\". There are: {}.", names()))
    }

    /// Returns what commands and states call the scope.
    pub const fn name(self) -> &'static str {
        match self {
            Self::EntireSolution => "entire-solution",
            Self::CurrentProject => "current-project",
            Self::CurrentDocument => "current-document",
            Self::ChangedDocuments => "changed-documents",
            Self::OpenDocuments => "open-documents",
        }
    }

    /// Returns what the box and its list call the scope.
    pub const fn label(self) -> &'static str {
        match self {
            Self::EntireSolution => "Entire Solution",
            Self::CurrentProject => "Current Project",
            Self::CurrentDocument => "Current Document",
            Self::ChangedDocuments => "Changed Documents",
            Self::OpenDocuments => "Open Documents",
        }
    }

    /// Returns the files whose items the scope shows while `documents` are open and the solution has `tree`. For the current project this looks at every
    /// project at most, so it is work for the background.
    pub fn files(self, documents: &[ScopeDocument], tree: Option<&SolutionTree>) -> ScopeFiles {
        let keys = |is_meant: fn(&ScopeDocument) -> bool| {
            ScopeFiles::Files(documents.iter().filter(|document| is_meant(document)).map(|document| FileKey::of(&document.path)).collect())
        };
        match self {
            Self::EntireSolution => ScopeFiles::All,
            Self::CurrentProject => ScopeFiles::Project(active_project(documents, tree).map(|(_, file)| file)),
            Self::CurrentDocument => keys(|document| document.is_active),
            Self::ChangedDocuments => keys(|document| document.is_dirty),
            Self::OpenDocuments => keys(|_| true),
        }
    }

    /// Returns the title of the window called `window` with this scope, which names the scope unless that is the entire solution, and with it the current
    /// project or the current document if there is one (ERRORLIST-019, TASKLIST-006). For the current project this looks at every project at most, so it is
    /// work for the background.
    pub fn title(self, window: &str, documents: &[ScopeDocument], tree: Option<&SolutionTree>) -> String {
        let current = match self {
            Self::EntireSolution | Self::ChangedDocuments | Self::OpenDocuments => None,
            Self::CurrentProject => active_project(documents, tree).map(|(name, _)| name),
            Self::CurrentDocument => active_document(documents).and_then(|document| document.path.file_name()).map(|name| name.to_string_lossy().into_owned()),
        };
        self.title_with(window, current.as_deref())
    }

    /// Returns the title as [`Self::title`] does, where `current` is the name of the project or the document that the scope means, if there is one.
    pub fn title_with(self, window: &str, current: Option<&str>) -> String {
        match (self, current) {
            (Self::EntireSolution, _) => window.to_owned(),
            (_, Some(name)) => format!("{window} - {} ({name})", self.label()),
            (_, None) => format!("{window} - {}", self.label()),
        }
    }
}

impl ScopeDocument {
    /// Returns the document of `entry` while the one at `active` is the active one, if any is.
    pub fn new(entry: &DocumentEntry, active: Option<&Path>, app: &App) -> Self {
        Self { path: entry.path().to_path_buf(), is_active: active == Some(entry.path()), is_dirty: entry.is_dirty(app) }
    }

    /// Returns the open documents of `documents`, in the order of their tabs.
    pub fn open_in(documents: &Entity<DocumentWell>, app: &App) -> Vec<Self> {
        let well = documents.read(app);
        let active = well.active().map(DocumentEntry::path);
        well.documents().into_iter().map(|entry| Self::new(entry, active, app)).collect()
    }
}

impl ScopeFiles {
    /// Returns whether an item in the file `file`, which belongs to the project with the project file `project`, is shown. An item can have neither.
    pub fn holds(&self, file: Option<&FileKey>, project: Option<&FileKey>) -> bool {
        match self {
            Self::All => true,
            Self::Project(meant) => meant.is_some() && project == meant.as_ref(),
            Self::Files(files) => file.is_some_and(|key| files.contains(key)),
        }
    }
}

/// Returns the active one of `documents`, if one is active.
fn active_document(documents: &[ScopeDocument]) -> Option<&ScopeDocument> {
    documents.iter().find(|document| document.is_active)
}

/// Returns the project in `tree` that the active one of `documents` belongs to: its name and its project file. It is `None` when there is no such project.
fn active_project(documents: &[ScopeDocument], tree: Option<&SolutionTree>) -> Option<(String, FileKey)> {
    let (document, known) = active_document(documents).zip(tree)?;
    let project = known.node(known.project_of(&document.path)?)?;
    Some((project.text().to_owned(), FileKey::of(project.path()?)))
}

#[cfg(test)]
#[path = "../tests/unit/list_scope.rs"]
mod tests;
