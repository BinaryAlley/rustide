//! The [`SymbolResultScope`] type: the choices of the scope box of the results window (FINDREF-017).

use std::path::{Path, PathBuf};

use gpui::App;
use rustide_user_interface::{SolutionService, main_document_well};

use crate::symbol_result_arrangement::PlacesInScope;

/// Which of the places that were found are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SymbolResultScope {
    /// All.
    #[default]
    EntireSolution,
    /// Those in the project of the active document.
    CurrentProject,
    /// Those in the active document.
    CurrentDocument,
    /// Those in open documents with changes that are not saved.
    ChangedDocuments,
    /// Those in open documents.
    OpenDocuments,
}

impl SymbolResultScope {
    /// Every scope, in the order of the box.
    pub(crate) const ALL: [Self; 5] = [Self::EntireSolution, Self::CurrentProject, Self::CurrentDocument, Self::ChangedDocuments, Self::OpenDocuments];

    /// Returns the scope that the argument of the command and the state call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scope| scope.name() == name)
    }

    /// Returns what the argument of the command and the state call the scope.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::EntireSolution => "entire-solution",
            Self::CurrentProject => "current-project",
            Self::CurrentDocument => "current-document",
            Self::ChangedDocuments => "changed-documents",
            Self::OpenDocuments => "open-documents",
        }
    }

    /// Returns what the box calls the scope.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::EntireSolution => "Entire solution",
            Self::CurrentProject => "Current Project",
            Self::CurrentDocument => "Current Document",
            Self::ChangedDocuments => "Changed Documents",
            Self::OpenDocuments => "Open Documents",
        }
    }

    /// Returns the places that are in the scope now, and what the title bar calls it: with the name of the project or the document that it means.
    pub(crate) fn now(self, app: &App) -> (PlacesInScope, String) {
        let documents = main_document_well(app);
        let well = documents.as_ref().map(|shown| shown.read(app));
        let active = well.and_then(|shown| shown.active()).map(|entry| entry.path().to_path_buf());
        let named = |name: Option<&str>| name.map_or_else(|| self.label().to_owned(), |known| format!("{} ({known})", self.label()));
        let open = |only_changed: bool| {
            let entries = well.map_or_else(Vec::new, |shown| shown.documents());
            let mut paths: Vec<PathBuf> =
                entries.into_iter().filter(|entry| !only_changed || entry.is_dirty(app)).map(|entry| entry.path().to_path_buf()).collect();
            paths.sort_unstable();
            PlacesInScope::Files(paths)
        };
        match self {
            Self::EntireSolution => (PlacesInScope::All, named(None)),
            Self::CurrentProject => {
                let project = active.and_then(|path| project_of(&path, app));
                let name = named(project.as_deref());
                (PlacesInScope::Project(project), name)
            }
            Self::CurrentDocument => {
                let file = active.as_deref().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned());
                (PlacesInScope::Files(active.into_iter().collect()), named(file.as_deref()))
            }
            Self::ChangedDocuments => (open(true), named(None)),
            Self::OpenDocuments => (open(false), named(None)),
        }
    }
}

/// Returns the name of the project of the open solution that the file at `path` belongs to.
fn project_of(path: &Path, app: &App) -> Option<String> {
    let tree = SolutionService::main(app)?.read(app).tree()?;
    tree.node(tree.project_of(path)?).map(|node| node.text().to_owned())
}

#[cfg(test)]
#[path = "../tests/unit/symbol_result_scope.rs"]
mod tests;
