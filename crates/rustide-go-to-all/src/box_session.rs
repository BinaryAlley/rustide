//! The [`BoxSession`] type: what is typed, found and selected while the box is open.

use std::{path::PathBuf, sync::Arc};

use gpui::{Entity, Task};
use rustide_commands::Guarded;
use rustide_editor_view::EditorView;
use rustide_user_interface::{FileAccess, ModalDialog};

use crate::{
    MAXIMUM_ROW_COUNT,
    box_choices::BoxChoices,
    found_row::{FoundRow, RowIdentity},
    name_search::FoundRows,
    typed_query::TypedQuery,
};

/// Who has the box open (GOTOALL-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxOwner {
    /// A person, who sees it.
    Person,
    /// An agent. Nothing is drawn.
    Agent,
}

/// One of the two searches of the box, for names and for lines.
#[derive(Debug, Default)]
pub(crate) struct PartOfSearch {
    /// What it has found. Until it has something to say, it is what the search before found.
    pub(crate) found: FoundRows,
    /// Whether that is from the search before.
    pub(crate) is_from_before: bool,
    /// The search, while it goes on.
    pub(crate) task: Option<Task<()>>,
}

/// The preview of the selected row (GOTOALL-013).
#[derive(Debug)]
pub(crate) struct ShownPreview {
    /// The row.
    pub(crate) row: Arc<FoundRow>,
    /// Shows its file.
    pub(crate) editor: Entity<EditorView>,
}

/// The box while it is open.
#[derive(Debug)]
pub(crate) struct BoxSession {
    /// Whose it is.
    pub(crate) owner: BoxOwner,
    /// Which files they may use, also for what goes on after their command.
    pub(crate) access: FileAccess,
    /// The whole text of the field.
    pub(crate) typed: Guarded<String>,
    /// How often something other than typing has set the text, after which it is selected.
    pub(crate) set_count: u64,
    /// What the box is set to.
    pub(crate) choices: BoxChoices,
    /// The search for names. Without a text it has the files that were open last.
    pub(crate) names: PartOfSearch,
    /// The search for lines.
    pub(crate) lines: PartOfSearch,
    /// The rows of both, in their order.
    pub(crate) rows: Vec<Arc<FoundRow>>,
    /// Whether more was found than the rows.
    pub(crate) has_more: bool,
    /// The place of the selected row.
    pub(crate) selected: usize,
    /// The row that was chosen. While there is none, the first one is selected, whatever comes in.
    pub(crate) chosen: Option<RowIdentity>,
    /// Why there is no search, such as what is wrong with a regular expression, or why the last row could not be gone to.
    pub(crate) message: Option<Guarded<String>>,
    /// The preview.
    pub(crate) preview: Option<ShownPreview>,
    /// Waits a moment before it shows another preview.
    pub(crate) preview_task: Option<Task<()>>,
    /// Looks for the file before the box closes.
    pub(crate) going: Option<Task<()>>,
    /// The window, for a person.
    pub(crate) dialog: Option<ModalDialog>,
}

impl PartOfSearch {
    /// Begins a search with `task`, or none. What the one before found stays until there is something else to show.
    pub(crate) fn begin(&mut self, task: Option<Task<()>>) {
        self.is_from_before = task.is_some();
        if task.is_none() {
            self.found = FoundRows::default();
        }
        self.task = task;
    }

    /// Takes the rows `found`, behind those of the same search.
    pub(crate) fn add(&mut self, found: FoundRows) {
        if std::mem::take(&mut self.is_from_before) {
            self.found = found;
        } else {
            self.found.rows.extend(found.rows);
            self.found.has_more |= found.has_more;
        }
    }

    /// Ends the search. What is left of the one before goes.
    pub(crate) fn finish(&mut self) {
        self.task = None;
        if std::mem::take(&mut self.is_from_before) {
            self.found = FoundRows::default();
        }
    }
}

impl BoxSession {
    /// Creates what the box of `owner`, who may use the files that `access` allows, holds with the text `typed` before anything is found.
    pub(crate) fn new((owner, access): (BoxOwner, FileAccess), typed: Guarded<String>, choices: BoxChoices) -> Self {
        Self {
            owner,
            access,
            typed,
            set_count: 0,
            choices,
            names: PartOfSearch::default(),
            lines: PartOfSearch::default(),
            rows: Vec::new(),
            has_more: false,
            selected: 0,
            chosen: None,
            message: None,
            preview: None,
            preview_task: None,
            going: None,
            dialog: None,
        }
    }

    /// Returns what the text asks for.
    pub(crate) fn query(&self) -> TypedQuery {
        TypedQuery::of(self.typed.unguarded())
    }

    /// Returns whether something is still being looked for.
    pub(crate) const fn is_searching(&self) -> bool {
        self.names.task.is_some() || self.lines.task.is_some()
    }

    /// Returns the selected row.
    pub(crate) fn selected_row(&self) -> Option<&Arc<FoundRow>> {
        self.rows.get(self.selected)
    }

    /// Selects the row at `position`, which somebody chose, or the last one when there are fewer.
    pub(crate) fn choose(&mut self, position: usize) {
        self.selected = position.min(self.rows.len().saturating_sub(1));
        self.chosen = self.selected_row().map(|row| row.identity());
    }

    /// Puts the rows of both searches together: names, then lines (GOTOALL-010). The row that was chosen stays selected wherever it is now, and without one the
    /// first row is (GOTOALL-012).
    pub(crate) fn join_rows(&mut self) {
        let count = self.names.found.rows.len().saturating_add(self.lines.found.rows.len());
        self.rows = self.names.found.rows.iter().chain(&self.lines.found.rows).take(MAXIMUM_ROW_COUNT).cloned().collect();
        self.has_more = self.names.found.has_more || self.lines.found.has_more || count > MAXIMUM_ROW_COUNT;
        let place = self.chosen.as_ref().and_then(|chosen| self.rows.iter().position(|row| row.identity() == *chosen));
        self.selected = place.unwrap_or_else(|| if self.chosen.is_some() { self.selected.min(self.rows.len().saturating_sub(1)) } else { 0 });
    }

    /// Returns every file that a row is in, once.
    pub(crate) fn paths(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = self.rows.iter().map(|row| row.path.clone()).collect();
        paths.sort_unstable();
        paths.dedup();
        paths
    }
}

#[cfg(test)]
#[path = "../tests/unit/box_session.rs"]
mod tests;
