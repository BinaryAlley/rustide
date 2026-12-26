//! The [`DialogForm`] and [`DialogPurpose`] types.

use std::path::PathBuf;

use crate::kind_page::KindPage;

/// What the dialog for new projects is about while it is open: everything that was typed and chosen in it.
#[derive(Debug, Clone)]
pub(crate) struct DialogForm {
    /// What it was opened for.
    pub purpose: DialogPurpose,
    /// The file of the solution that was open then, if one was.
    pub open_solution: Option<PathBuf>,
    /// The first page.
    pub kinds: KindPage,
}

impl DialogForm {
    /// Creates the form of a dialog that opens for `purpose` over `open_solution`, with `kinds` as its first page.
    pub(crate) const fn new(purpose: DialogPurpose, open_solution: Option<PathBuf>, kinds: KindPage) -> Self {
        Self { purpose, open_solution, kinds }
    }

    /// Returns the heading of the page that is shown.
    pub(crate) const fn heading(&self) -> &'static str {
        match self.purpose {
            DialogPurpose::NewSolution => "Create a new project",
            DialogPurpose::OpenSolution { .. } => "Add a new project",
        }
    }
}

/// What the dialog was opened for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DialogPurpose {
    /// A project in a new solution (NEWPROJ-001).
    NewSolution,
    /// A project in the open solution (NEWPROJ-002).
    OpenSolution {
        /// The solution folder that it goes to, as the command names it, or `None` for the solution itself.
        solution_folder: Option<String>,
    },
}

impl DialogPurpose {
    /// Returns what the commands and states call it.
    pub(crate) const fn word(&self) -> &'static str {
        match self {
            Self::NewSolution => "new",
            Self::OpenSolution { .. } => "add",
        }
    }

    /// Returns whether it is for the open solution.
    pub(crate) const fn is_for_open_solution(&self) -> bool {
        matches!(self, Self::OpenSolution { .. })
    }

    /// Returns the solution folder that the project goes to, if one was named.
    pub(crate) fn solution_folder(&self) -> Option<&str> {
        match self {
            Self::NewSolution => None,
            Self::OpenSolution { solution_folder } => solution_folder.as_deref(),
        }
    }
}
