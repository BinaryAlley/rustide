//! The [`DialogForm`] and [`DialogPurpose`] types.

use std::path::PathBuf;

use crate::{kind_page::KindPage, kind_row::KindRow, option_page::OptionPage, place_page::PlacePage, remembered_options::RememberedOptions};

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
    /// The third page.
    pub options: OptionPage,
    /// Why the last creation failed, until the user has closed the message about it.
    pub failure: Option<String>,
}

impl DialogForm {
    /// Creates the form of a dialog that opens for `purpose`, with `kinds` as its first page, which is shown, and `place` as its second one.
    pub(crate) fn new(purpose: DialogPurpose, kinds: KindPage, place: PlacePage) -> Self {
        Self { purpose, page: DialogPage::Kind, kinds, place, options: OptionPage::default(), failure: None }
    }

    /// Goes on to the second page, for the kind of `row`, whose options begin with what `remembered` has for it.
    pub(crate) fn show_place(&mut self, row: &KindRow, remembered: &RememberedOptions) {
        self.place.set_kind(row);
        self.options.set_kind(row, remembered);
        self.page = DialogPage::Place;
    }

    /// Takes over that `solution` is open now, or none. When the project was to go to another one, the second page is shown, where that has changed
    /// (NEWPROJ-111).
    pub(crate) fn set_open_solution(&mut self, solution: Option<PathBuf>) {
        let goal = self.place.goal();
        self.place.set_open_solution(solution);
        if self.page == DialogPage::Options && self.place.goal() != goal {
            self.page = DialogPage::Place;
        }
    }

    /// Goes back from the third page to the second one when that is known to be wrong, since only that one says why (NEWPROJ-111).
    pub(crate) fn show_wrong_place(&mut self) {
        if self.page == DialogPage::Options && self.place.question().is_none() && !self.place.is_right() {
            self.page = DialogPage::Place;
        }
    }

    /// Returns the heading of the page that is shown.
    pub(crate) const fn heading(&self) -> &'static str {
        match (self.page, &self.purpose) {
            (DialogPage::Kind, DialogPurpose::NewSolution) => "Create a new project",
            (DialogPage::Kind, DialogPurpose::OpenSolution { .. }) => "Add a new project",
            (DialogPage::Place, _) => "Configure your new project",
            (DialogPage::Options, _) => "Additional information",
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
    /// The third one, for the framework and the options of the kind.
    Options,
}

impl DialogPage {
    /// Returns what the state calls it.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Kind => "kind",
            Self::Place => "place",
            Self::Options => "options",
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
