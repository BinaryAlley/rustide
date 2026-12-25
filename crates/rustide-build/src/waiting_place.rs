//! The [`WaitingPlace`] type.

use std::slice;

use rustide_user_interface::{DocumentEditsEvent, RunPlace};
use rustide_workspace::EditLog;

/// The place that a program runs to once it is started, while its build runs: it moves with the text of its file (DEBUGRUN-120).
#[derive(Debug)]
pub(crate) struct WaitingPlace {
    /// The place in the text as it was when the start was asked for.
    asked: RunPlace,
    /// The edits since then.
    edits: EditLog,
}

impl WaitingPlace {
    /// Creates the place `asked` in the texts as they are now.
    pub(crate) fn new(asked: RunPlace) -> Self {
        Self { asked, edits: EditLog::default() }
    }

    /// Follows `event`, which happened to the text of a document.
    pub(crate) fn follow(&mut self, event: &DocumentEditsEvent<'_>) {
        match event {
            DocumentEditsEvent::Edited { path, edit, .. } => self.edits.record(path, slice::from_ref(*edit)),
            DocumentEditsEvent::Saved { path, unsaved_count } => self.edits.mark_saved(path, *unsaved_count),
            DocumentEditsEvent::Discarded { path } => self.edits.take_back_unsaved(path),
        }
    }

    /// Returns the place in the texts as they are now.
    pub(crate) fn now(&self) -> RunPlace {
        RunPlace { path: self.asked.path.clone(), start: self.edits.map(&self.asked.path, self.asked.start, 0) }
    }
}
