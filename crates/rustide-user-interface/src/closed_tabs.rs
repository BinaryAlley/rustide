//! The [`ClosedTabs`] type: the files whose tabs were closed, for Restore Closed Tab (DOCWELL-060).

use std::path::PathBuf;

use rustide_workspace::DocumentPlace;

/// How many closed tabs are remembered.
const MOST_REMEMBERED: usize = 100;

/// A file whose tab was closed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClosedTab {
    /// The path of the file.
    pub(crate) path: PathBuf,
    /// Where the user was in it, if its view knew.
    pub(crate) place: Option<DocumentPlace>,
}

/// The files whose tabs were closed, each once, the one closed last at the end.
#[derive(Debug, Default)]
pub(crate) struct ClosedTabs {
    /// The files.
    tabs: Vec<ClosedTab>,
    /// How often opening one again went on after its command had returned.
    restorings: u64,
}

impl ClosedTabs {
    /// Remembers `closed` as the tab closed last, and forgets the oldest one when there are too many.
    pub(crate) fn remember(&mut self, closed: ClosedTab) {
        self.tabs.retain(|tab| tab.path != closed.path);
        self.tabs.push(closed);
        if self.tabs.len() > MOST_REMEMBERED {
            self.tabs.remove(0);
        }
    }

    /// Returns the number of a restoring that goes on after its command has returned.
    pub(crate) const fn next_restoring(&mut self) -> u64 {
        self.restorings = self.restorings.saturating_add(1);
        self.restorings
    }

    /// Returns the tab closed last of those that are not open again, as `is_open` says.
    pub(crate) fn last(&self, is_open: impl Fn(&ClosedTab) -> bool) -> Option<&ClosedTab> {
        self.tabs.iter().rev().find(|tab| !is_open(tab))
    }

    /// Takes out the tab that [`Self::last`] returns, and forgets those that were closed after it, which are open again.
    pub(crate) fn take_last(&mut self, is_open: impl Fn(&ClosedTab) -> bool) -> Option<ClosedTab> {
        let index = self.tabs.iter().rposition(|tab| !is_open(tab))?;
        self.tabs.drain(index..).next()
    }
}

#[cfg(test)]
#[path = "../tests/unit/closed_tabs.rs"]
mod tests;
