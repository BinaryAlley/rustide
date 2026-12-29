//! What the user chose to see of the Error List: the scope, the search and the severities (ERRORLIST-010, ERRORLIST-019,
//! ERRORLIST-022).

use std::{
    collections::HashSet,
    fmt::{self, Debug, Formatter},
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_workspace::{ErrorListEntryId, Severity, SolutionTree};

use crate::{ErrorColumn, ErrorGrouping, FileKey, ListScope, ScopeDocument, ScopeFiles, SortDirection, error_filters::ErrorFilters};

/// What the window and its tab are called. The title goes on with the scope unless that is the entire solution (ERRORLIST-019).
pub(crate) const WINDOW_TITLE: &str = "Error List";

/// Returns whether whoever searched is told the description of an entry about the file at a path (MCPOPTIONS-054).
pub(crate) type IsTold = Box<dyn Fn(&Path) -> bool + Send>;

/// What the user chose to see, as it is taken on the user interface thread. Which files the scope means is worked out from it in the background.
#[derive(Debug)]
pub(crate) struct ChosenErrorView {
    /// The scope.
    pub(crate) scope: ListScope,
    /// The open documents.
    pub(crate) documents: Vec<ScopeDocument>,
    /// The tree of the open solution, if one is open.
    pub(crate) tree: Option<Arc<SolutionTree>>,
    /// The project file of the item selected in Solution Explorer, if that was used later than the active document.
    pub(crate) selected_project: Option<PathBuf>,
    /// What decides which entries of the scope are shown, and how.
    pub(crate) showing: ErrorListShowing,
}

/// What decides which entries of the scope are shown, and how.
pub(crate) struct ErrorListShowing {
    /// The severities shown, in the order of their entries.
    pub(crate) shown: [Option<Severity>; 3],
    /// The text of the search box in small letters.
    pub(crate) search: String,
    /// Whether whoever searched is told the description of an entry.
    pub(crate) is_told: IsTold,
    /// The columns shown, left to right.
    pub(crate) columns: Vec<ErrorColumn>,
    /// The values of the columns that are hidden.
    pub(crate) filters: ErrorFilters,
    /// The column that they are grouped by, if any.
    pub(crate) grouping: ErrorGrouping,
    /// The keys of the groups that are collapsed.
    pub(crate) collapsed: HashSet<u64>,
    /// The entries whose details are shown.
    pub(crate) detailed: HashSet<ErrorListEntryId>,
    /// The columns that they are sorted by, the one that decides first at the front.
    pub(crate) sortings: Vec<(ErrorColumn, SortDirection)>,
}

/// What decides which entries are shown, at one moment.
#[derive(Debug)]
pub(crate) struct ErrorListView {
    /// The files whose entries are shown.
    pub(crate) scope: ScopeFiles,
    /// The tree of the open solution, if one is open.
    pub(crate) tree: Option<Arc<SolutionTree>>,
    /// What decides which entries of the scope are shown, and how.
    pub(crate) showing: ErrorListShowing,
}

impl Debug for ErrorListShowing {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let Self { shown, search, columns, filters, grouping, collapsed, detailed, sortings, .. } = self;
        formatter
            .debug_struct("ErrorListShowing")
            .field("shown", shown)
            .field("search", search)
            .field("columns", columns)
            .field("filters", filters)
            .field("grouping", grouping)
            .field("collapsed", collapsed)
            .field("detailed", detailed)
            .field("sortings", sortings)
            .finish_non_exhaustive()
    }
}

impl ChosenErrorView {
    /// Returns the title of the window with this scope. For the current project this looks at every project at most, so it is work for the background.
    pub(crate) fn title(&self) -> String {
        match self.used_project() {
            Some(project) => {
                let name = project.file_stem().map(|stem| stem.to_string_lossy().into_owned());
                self.scope.title_with(WINDOW_TITLE, name.as_deref())
            }
            None => self.scope.title(WINDOW_TITLE, &self.documents, self.tree.as_deref()),
        }
    }

    /// Returns what decides the entries shown. For the current project this looks at every project at most, so it is work for the background.
    pub(crate) fn resolve(self) -> ErrorListView {
        let scope = match self.used_project() {
            Some(project) => ScopeFiles::Project(Some(FileKey::of(project))),
            None => self.scope.files(&self.documents, self.tree.as_deref()),
        };
        ErrorListView { scope, tree: self.tree, showing: self.showing }
    }

    /// Returns the project that the scope means because an item of it was selected, or `None` when the scope goes by the documents.
    fn used_project(&self) -> Option<&PathBuf> {
        self.selected_project.as_ref().filter(|_| self.scope == ListScope::CurrentProject)
    }
}
