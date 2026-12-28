//! The [`EditsSinceSearches`] type.

use std::{path::Path, sync::Arc};

use parking_lot::Mutex;
use rustide_platform::is_same_path;
use rustide_text::{ByteOffset, ChangedPlaces, TextChange, TextSnapshot};
use rustide_workspace::{DocumentEdit, EditLog};

/// The edits made to the open documents while searches run, so that places found in the texts from before them can be mapped forward (FINDREF-029).
///
/// Clones share the edits. While no search runs, none are kept.
#[derive(Debug, Clone, Default)]
pub(crate) struct EditsSinceSearches {
    /// What the clones share.
    state: Arc<Mutex<EditsState>>,
}

/// What the clones of an [`EditsSinceSearches`] share.
#[derive(Debug, Default)]
struct EditsState {
    /// The edits since the first of the running searches began.
    log: EditLog,
    /// The files of the documents that have edits in `log`, as the documents were opened.
    edited_paths: Vec<Arc<Path>>,
    /// How many searches run.
    search_count: usize,
}

impl EditsSinceSearches {
    /// Takes note that a search begins, in the texts as they are now, until what this returns is dropped.
    pub(crate) fn begin(&self) -> EditsSinceSearch {
        let mut state = self.state.lock();
        state.search_count = state.search_count.saturating_add(1);
        EditsSinceSearch { first_edit: state.log.next_number(), edits: self.clone() }
    }

    /// Takes note that the document at `path` was changed from `before` to `after`, by `changes` or, when that is `None`, by edits that are not known.
    /// What lies between the places that changed keeps its names.
    pub(crate) fn record(&self, path: &Path, before: &TextSnapshot, after: &TextSnapshot, changes: Option<ChangedPlaces>) {
        let mut state = self.state.lock();
        if state.search_count == 0 {
            return;
        }
        // Nobody can say where a name went by unknown edits, so they count as if they had replaced the whole text.
        let changes = changes.unwrap_or_else(|| TextChange { start: ByteOffset::new(0), old_end: before.length(), new_end: after.length() }.into());
        state.log.record(path, &[DocumentEdit::new(before, after, changes)]);
        if !state.edited_paths.iter().any(|edited| **edited == *path) {
            state.edited_paths.push(Arc::from(path));
        }
    }

    /// Takes note that the document at `path` was closed, so that its text is that of its file again.
    pub(crate) fn forget(&self, path: &Path) {
        let mut state = self.state.lock();
        state.log.forget(path);
        state.edited_paths.retain(|edited| **edited != *path);
    }
}

/// The edits since a search began. The search runs until this is dropped.
#[derive(Debug)]
pub(crate) struct EditsSinceSearch {
    /// The edits since any of the searches began.
    edits: EditsSinceSearches,
    /// The number of the first edit since this one began.
    first_edit: u64,
}

impl EditsSinceSearch {
    /// Returns the edits of the document at `path` since the search began, in order; none when it is not open or was not changed.
    pub(crate) fn of(&self, path: &Path) -> Vec<DocumentEdit> {
        let state = self.edits.state.lock();
        let edited = state.edited_paths.iter().find(|edited| is_same_path(edited, path));
        edited.map_or_else(Vec::new, |edited| state.log.steps(edited, self.first_edit..state.log.next_number()).collect())
    }
}

impl Drop for EditsSinceSearch {
    fn drop(&mut self) {
        let mut state = self.edits.state.lock();
        state.search_count = state.search_count.saturating_sub(1);
        if state.search_count == 0 {
            *state = EditsState::default();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/edits_since_searches.rs"]
mod tests;
