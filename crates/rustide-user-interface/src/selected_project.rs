//! The [`SelectedProject`] type.

use std::path::{Path, PathBuf};

use gpui::{App, Global};

/// The project whose own row is selected in Solution Explorer, for features that act on the selected project, such as the page with its properties
/// (PROJPROP-001).
///
/// Its contract: the window with the tree of the solution says whenever a row is selected in it ([`Self::select`]). Unlike [`crate::ProjectUsedLast`] this
/// is about the row alone: an item inside a project does not count, and a document that is used later changes nothing.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SelectedProject {
    /// The project file, or `None` while something else is selected.
    project: Option<PathBuf>,
}

impl Global for SelectedProject {}

impl SelectedProject {
    /// Says that the row of the project with the project file `project` was selected, or a row that is no project.
    pub fn select(app: &mut App, project: Option<PathBuf>) {
        if Self::now(app) != project.as_deref() {
            app.set_global(Self { project });
        }
    }

    /// Returns the project file of the selected project.
    pub fn now(app: &App) -> Option<&Path> {
        app.try_global::<Self>()?.project.as_deref()
    }
}

#[cfg(test)]
#[path = "../tests/unit/selected_project.rs"]
mod tests;
