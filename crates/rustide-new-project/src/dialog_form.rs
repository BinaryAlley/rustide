//! The [`DialogForm`] and [`DialogPurpose`] types.

use crate::{kind_page::KindPage, kind_row::KindRow, place_page::PlacePage};

/// What the dialog for new projects is about while it is open: everything that was typed and chosen in it.
#[derive(Debug, Clone)]
pub(crate) struct DialogForm {
    /// What it was opened for.
    pub purpose: DialogPurpose,
    /// Which page is shown.
    pub page: DialogPage,
    /// The first page.
    pub kinds: KindPage,
    /// The second page.
    pub place: PlacePage,
}

impl DialogForm {
    /// Creates the form of a dialog that opens for `purpose`, with `kinds` as its first page, which is shown, and `place` as its second one.
    pub(crate) const fn new(purpose: DialogPurpose, kinds: KindPage, place: PlacePage) -> Self {
        Self { purpose, page: DialogPage::Kind, kinds, place }
    }

    /// Goes on to the second page, for the kind of `row`.
    pub(crate) fn show_place(&mut self, row: &KindRow) {
        self.place.set_kind(row);
        self.page = DialogPage::Place;
    }

    /// Returns the heading of the page that is shown.
    pub(crate) const fn heading(&self) -> &'static str {
        match (self.page, &self.purpose) {
            (DialogPage::Kind, DialogPurpose::NewSolution) => "Create a new project",
            (DialogPage::Kind, DialogPurpose::OpenSolution { .. }) => "Add a new project",
            (DialogPage::Place, _) => "Configure your new project",
        }
    }
}

/// A page of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogPage {
    /// The first one, for the kind.
    Kind,
    /// The second one, for the name and the place.
    Place,
}

impl DialogPage {
    /// Returns what the state calls it.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Kind => "kind",
            Self::Place => "place",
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
