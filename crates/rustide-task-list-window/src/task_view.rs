//! What the window shows of the tasks: the scope, the search, the sorting and the groups (TASKLIST-031, TASKLIST-035 to TASKLIST-038).

use std::{collections::HashSet, sync::Arc};

use rustide_user_interface::{ColumnSorting, ListScope, ScopeDocument, ScopeFiles};
use rustide_workspace::SolutionTree;

use crate::{task_column::TaskColumn, task_grouping::TaskGrouping};

/// What the window and its tab are called (TASKLIST-001). The title goes on with the scope unless that is the entire solution (TASKLIST-006).
pub(crate) const WINDOW_TITLE: &str = "Task List";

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
    pub(crate) scope: ListScope,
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
        self.scope.title(WINDOW_TITLE, &self.documents, self.tree.as_deref())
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

#[cfg(test)]
#[path = "../tests/unit/task_view.rs"]
mod tests;
