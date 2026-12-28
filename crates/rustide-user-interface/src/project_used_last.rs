//! The [`ProjectUsedLast`] type.

use std::path::{Path, PathBuf};

use gpui::{App, Global};

/// The project of the item that the user selected in Solution Explorer, while that is more recent than the use of a document. It decides what the current
/// project is for a list with such a scope (ERRORLIST-019).
///
/// Its contract: the window with the tree of the solution says whenever an item is selected in it ([`Self::select`]). When a document becomes the active one,
/// the project of the item does not count any more.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProjectUsedLast {
    /// The project file, or `None` while the document counts.
    project: Option<PathBuf>,
}

impl Global for ProjectUsedLast {}

impl ProjectUsedLast {
    /// Says that an item of the project with the project file `project` was selected. An item of no project, such as the solution, leaves the active document
    /// as what counts.
    pub fn select(app: &mut App, project: Option<PathBuf>) {
        Self::set(app, project);
    }

    /// Says that a document was used.
    pub(crate) fn use_document(app: &mut App) {
        Self::set(app, None);
    }

    /// Returns the project file of the item selected last, unless a document was used since.
    pub(crate) fn of_selected_item(app: &App) -> Option<&Path> {
        app.try_global::<Self>()?.project.as_deref()
    }

    /// Keeps `project`, telling the observers only when it changes something.
    fn set(app: &mut App, project: Option<PathBuf>) {
        if Self::of_selected_item(app) != project.as_deref() {
            app.set_global(Self { project });
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_used_last.rs"]
mod tests;
