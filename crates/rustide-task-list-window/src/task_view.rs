//! What the window shows of the tasks: the scope, the search, the sorting and the groups (TASKLIST-031, TASKLIST-035 to TASKLIST-038).

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use rustide_user_interface::ColumnSorting;
use rustide_workspace::SolutionTree;

use crate::{task_column::TaskColumn, task_file::FileKey, task_grouping::TaskGrouping};

/// What the window and its tab are called (TASKLIST-001). The title goes on with the scope unless that is the entire solution (TASKLIST-006).
pub(crate) const WINDOW_TITLE: &str = "Task List";

/// Which tasks the window shows (TASKLIST-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TaskScope {
    /// Every task.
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

/// A column that the tasks can be grouped by (TASKLIST-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GroupColumn {
    /// The priority.
    Priority,
    /// The project.
    Project,
    /// The folder of the file.
    Path,
    /// The file.
    File,
}

/// A document that is open, as far as a scope asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopeDocument {
    /// Its file.
    pub(crate) path: PathBuf,
    /// Whether it is the active one.
    pub(crate) is_active: bool,
    /// Whether it has unsaved changes.
    pub(crate) is_dirty: bool,
}

/// The files whose tasks a scope shows at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScopeFiles {
    /// Every file.
    All,
    /// The files of the project with this project file, or none when the active document belongs to no project.
    Project(Option<FileKey>),
    /// These files.
    Files(HashSet<FileKey>),
}

/// What decides which rows the window has, at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskView {
    /// The files whose tasks are shown.
    pub(crate) scope: ScopeFiles,
    /// The text that a task has to have in one of the columns shown, in small letters, or an empty one (TASKLIST-036).
    pub(crate) search: String,
    /// The columns shown, left to right.
    pub(crate) shown_columns: Vec<TaskColumn>,
    /// The column that the tasks are sorted by, or `None` for the order of the list (TASKLIST-031).
    pub(crate) sorting: Option<ColumnSorting>,
    /// The columns that the tasks are grouped by (TASKLIST-038).
    pub(crate) grouping: TaskGrouping,
    /// The groups that are collapsed, by their keys.
    pub(crate) collapsed: Arc<HashSet<u64>>,
}

/// What the user chose to see, as it is taken on the user interface thread. Which files the scope means is worked out from it in the background.
#[derive(Debug, Clone)]
pub(crate) struct ChosenView {
    /// The scope.
    pub(crate) scope: TaskScope,
    /// The open documents.
    pub(crate) documents: Vec<ScopeDocument>,
    /// The tree of the open solution, if one is open.
    pub(crate) tree: Option<Arc<SolutionTree>>,
    /// The text of the search box, as it was typed.
    pub(crate) search: String,
    /// The columns shown, left to right.
    pub(crate) shown_columns: Vec<TaskColumn>,
    /// The column that the tasks are sorted by.
    pub(crate) sorting: Option<ColumnSorting>,
    /// The columns that the tasks are grouped by.
    pub(crate) grouping: TaskGrouping,
    /// The groups that are collapsed, by their keys.
    pub(crate) collapsed: Arc<HashSet<u64>>,
}

impl ChosenView {
    /// Returns the title of the window with this scope, which names the scope unless that is the entire solution, and with it the current project or the
    /// current document if there is one (TASKLIST-006). For the scope of the current project this looks at every project at most, so it is work for the
    /// background.
    pub(crate) fn title(&self) -> String {
        let current = match self.scope {
            TaskScope::EntireSolution => return WINDOW_TITLE.to_owned(),
            TaskScope::CurrentProject => active_project(&self.documents, self.tree.as_deref()).map(|(name, _)| name),
            TaskScope::CurrentDocument => {
                active_document(&self.documents).and_then(|document| document.path.file_name()).map(|name| name.to_string_lossy().into_owned())
            }
            TaskScope::ChangedDocuments | TaskScope::OpenDocuments => None,
        };
        let title = format!("{WINDOW_TITLE} - {}", self.scope.label());
        match current {
            Some(name) => format!("{title} ({name})"),
            None => title,
        }
    }

    /// Returns what decides the rows. For the scope of the current project this looks at every project at most, so it is work for the background.
    pub(crate) fn resolve(self) -> TaskView {
        TaskView {
            scope: self.scope.files(&self.documents, self.tree.as_deref()),
            search: self.search.to_lowercase(),
            shown_columns: self.shown_columns,
            sorting: self.sorting,
            grouping: self.grouping,
            collapsed: self.collapsed,
        }
    }
}

impl TaskScope {
    /// Every scope, in the order of the list of the box (TASKLIST-035).
    pub(crate) const ALL: [Self; 5] = [Self::EntireSolution, Self::CurrentProject, Self::CurrentDocument, Self::ChangedDocuments, Self::OpenDocuments];

    /// Returns the scope that a command calls `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such scope, with the names of those that there are.
    pub(crate) fn from_argument(name: &str) -> Result<Self, String> {
        let names = || Self::ALL.map(Self::name).join(", ");
        Self::ALL.into_iter().find(|scope| scope.name() == name).ok_or_else(|| format!("There is no scope called \"{name}\". There are: {}.", names()))
    }

    /// Returns what commands and states call the scope.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::EntireSolution => "entire-solution",
            Self::CurrentProject => "current-project",
            Self::CurrentDocument => "current-document",
            Self::ChangedDocuments => "changed-documents",
            Self::OpenDocuments => "open-documents",
        }
    }

    /// Returns what the box and its list call the scope.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::EntireSolution => "Entire Solution",
            Self::CurrentProject => "Current Project",
            Self::CurrentDocument => "Current Document",
            Self::ChangedDocuments => "Changed Documents",
            Self::OpenDocuments => "Open Documents",
        }
    }

    /// Returns the files whose tasks the scope shows while `documents` are open and the solution has `tree`. For the current project this looks at every
    /// project at most, so it is work for the background.
    pub(crate) fn files(self, documents: &[ScopeDocument], tree: Option<&SolutionTree>) -> ScopeFiles {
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
}

impl GroupColumn {
    /// Every column that the tasks can be grouped by, in the order of the menu (TASKLIST-038).
    pub(crate) const ALL: [Self; 4] = [Self::Priority, Self::Project, Self::Path, Self::File];

    /// Returns the column that a command calls `name`.
    ///
    /// # Errors
    ///
    /// Returns that the tasks cannot be grouped by such a column.
    pub(crate) fn from_argument(name: &str) -> Result<Self, String> {
        let names = || Self::ALL.map(Self::name).join(", ");
        let found = Self::ALL.into_iter().find(|column| column.name() == name);
        found.ok_or_else(|| format!("The tasks cannot be grouped by a column called \"{name}\". They can by: {}.", names()))
    }

    /// Returns the id of the column, which is what commands, states and the settings call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Priority => "priority",
            Self::Project => "project",
            Self::Path => "path",
            Self::File => "file",
        }
    }

    /// Returns what the menu calls the column.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Priority => "Priority",
            Self::Project => "Project",
            Self::Path => "Path",
            Self::File => "File",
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
#[path = "../tests/unit/task_view.rs"]
mod tests;
