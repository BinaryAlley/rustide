//! The state of the branch picker: whether it is open, where it opened, its tab and its filter (GITBRANCH-001, GITBRANCH-008, GITBRANCH-071).

/// Which branches the picker lists (GITBRANCH-002, GITBRANCH-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BranchTab {
    /// The branches of this repository.
    #[default]
    Locals,
    /// The branches last seen on servers.
    Remotes,
}

impl BranchTab {
    /// Returns the name that states and commands use: `locals` or `remotes`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Locals => "locals",
            Self::Remotes => "remotes",
        }
    }

    /// Returns the tab that `name` names, or `None` when it names none.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "locals" => Some(Self::Locals),
            "remotes" => Some(Self::Remotes),
            _ => None,
        }
    }

    /// Returns the other tab.
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Locals => Self::Remotes,
            Self::Remotes => Self::Locals,
        }
    }
}

/// Where the branch picker hangs from (GITBRANCH-001, GITBAR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BranchPickerPlace {
    /// Above the status bar, at the right edge of the main window.
    #[default]
    StatusBar,
    /// Directly under the branch box of the Git Changes window.
    BranchBox,
}

impl BranchPickerPlace {
    /// Returns the name that arguments use: `branch-box` or `status-bar`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::BranchBox => "branch-box",
            Self::StatusBar => "status-bar",
        }
    }

    /// Returns the place that `name` names, or `None` when it names none.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "branch-box" => Some(Self::BranchBox),
            "status-bar" => Some(Self::StatusBar),
            _ => None,
        }
    }
}

/// The branch picker as state `git.branches` holds it (GITBRANCH-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchPickerState {
    /// Whether the picker is open.
    pub(crate) is_open: bool,
    /// Where it opened.
    pub(crate) place: BranchPickerPlace,
    /// The tab that is shown.
    pub(crate) tab: BranchTab,
    /// The text of its filter box.
    pub(crate) filter: String,
}

impl Default for BranchPickerState {
    fn default() -> Self {
        Self { is_open: false, place: BranchPickerPlace::StatusBar, tab: BranchTab::Locals, filter: String::new() }
    }
}

impl BranchPickerState {
    /// Opens the picker on `place`, on the Locals tab with an empty filter (GITBRANCH-003, GITBRANCH-008).
    pub(crate) fn open(&mut self, place: BranchPickerPlace) {
        self.is_open = true;
        self.place = place;
        self.tab = BranchTab::Locals;
        self.filter.clear();
    }

    /// Closes the picker.
    pub(crate) fn close(&mut self) {
        self.is_open = false;
    }
}

#[cfg(test)]
#[path = "../tests/unit/branch_picker_state.rs"]
mod tests;
