//! The [`SelectedKind`] type.

use std::{collections::BTreeMap, fmt, rc::Rc};

use gpui::{App, Global};

use crate::{EditTarget, ToolWindowId, active_document, tool_window_in_use::ToolWindowInUse};

/// What kind of item is selected in a tool window. The rows of the menus that are about a file or a project go by it (MENUBAR-052).
///
/// This is an extension point of tool windows. Its contract:
///
/// - A tool window whose items are files and projects is registered with a reader that says which kind is selected
///   ([`crate::RegisteredToolWindow::with_selected_kind`]).
/// - While the user works in the tool window, also while a menu is open, the rows go by that, whatever document is active behind it: Open and Open With of the
///   View menu are there for a file, Property Pages is enabled for a project, and the Edit menu has no Copy for a project or a reference to one and calls
///   Delete Remove. Those rows run the tool window's commands for projects ([`crate::RegisteredToolWindow::with_project_edit_commands`]).
/// - The reader is asked each time a menu opens or automation reads the menus. It answers from memory only.
/// - While the user works in a tool window without a reader, the rows go by the active document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedKind {
    /// Files only.
    File,
    /// Projects only.
    Project,
    /// References of a project to others only, which are taken out like a project, but have no properties of one (REFS-020).
    Reference,
    /// Something else, items of several kinds, or nothing.
    Other,
}

/// Says which kind of item is selected in a tool window.
pub type SelectedKindReader = Rc<dyn Fn(&App) -> SelectedKind>;

/// The reader of each tool window that registered one.
#[derive(Default)]
struct SelectedKindReaders(BTreeMap<ToolWindowId, SelectedKindReader>);

impl Global for SelectedKindReaders {}

impl fmt::Debug for SelectedKindReaders {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.0.keys()).finish()
    }
}

impl SelectedKind {
    /// Makes the tool window `id` answer with `reader`.
    pub(crate) fn add_tool_window(app: &mut App, id: ToolWindowId, reader: SelectedKindReader) {
        app.default_global::<SelectedKindReaders>().0.insert(id, reader);
    }

    /// Returns the kind that is selected in the tool window `id`, or `None` when that says nothing about it.
    pub(crate) fn in_tool_window(app: &App, id: ToolWindowId) -> Option<Self> {
        app.try_global::<SelectedKindReaders>()?.0.get(&id).map(|reader| reader(app))
    }

    /// Returns the kind that is selected in the tool window the user works in, or `None` while they work in no tool window, or in one that says nothing about
    /// it.
    pub(crate) fn current(app: &App) -> Option<Self> {
        Self::in_tool_window(app, ToolWindowInUse::current(app)?)
    }

    /// Returns whether the rows about a file are in the menus (MENUBAR-024): a file is selected where the user works, or a document is active when nothing is
    /// said about a selection there.
    pub(crate) fn is_about_file(app: &App) -> bool {
        Self::current(app).map_or_else(|| active_document(app).is_some(), |kind| kind == Self::File)
    }

    /// Returns whether what is selected is taken out like a project: a project or a reference to one (MENUBAR-030, REFS-020).
    pub(crate) const fn is_like_a_project(self) -> bool {
        match self {
            Self::Project | Self::Reference => true,
            Self::File | Self::Other => false,
        }
    }

    /// Returns whether the clipboard rows of the Edit menu act on selected projects or references to them (MENUBAR-030). They do not while the user works in a
    /// text field.
    pub(crate) fn is_project_edited(app: &App) -> bool {
        Self::current(app).is_some_and(Self::is_like_a_project) && matches!(EditTarget::current(app), Some(EditTarget::ToolWindow(_)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/selected_kind.rs"]
mod tests;
