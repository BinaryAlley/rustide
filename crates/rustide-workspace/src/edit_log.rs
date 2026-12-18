//! The [`EditLog`] type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{SourcePosition, document_edit::DocumentEdit};

/// The edits made to documents, in order, for places that were reported before some of them and are asked for later.
///
/// Taking note of an edit costs the same however many there are. Following them costs one step for each edit of the document that the place is in.
#[derive(Debug, Clone, Default)]
pub(crate) struct EditLog {
    /// The edits of each document, each with its number.
    edits: HashMap<PathBuf, Vec<(u64, DocumentEdit)>>,
    /// The number the next edit gets.
    next_number: u64,
}

impl EditLog {
    /// Returns the number the next edit gets.
    pub(crate) const fn next_number(&self) -> u64 {
        self.next_number
    }

    /// Adds `edits` of the document at `path`.
    pub(crate) fn record(&mut self, path: &Path, edits: &[DocumentEdit]) {
        if !self.edits.contains_key(path) {
            self.edits.insert(path.to_path_buf(), Vec::new());
        }
        let Some(recorded) = self.edits.get_mut(path) else { return };
        for edit in edits {
            recorded.push((self.next_number, edit.clone()));
            self.next_number = self.next_number.saturating_add(1);
        }
    }

    /// Returns where the code at `position` of the document at `path` is after the edits with the number `first_number` and later ones.
    pub(crate) fn map(&self, path: &Path, position: SourcePosition, first_number: u64) -> SourcePosition {
        let edits = self.edits.get(path).map_or(&[][..], Vec::as_slice);
        let first = edits.partition_point(|(number, _)| *number < first_number);
        edits.iter().skip(first).fold(position, |current, (_, edit)| edit.map(current))
    }

    /// Forgets the edits of the document at `path`.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.edits.remove(path);
    }

    /// Forgets the edits before the one with the number `first_number`.
    pub(crate) fn forget_before(&mut self, first_number: u64) {
        self.edits.retain(|_, edits| {
            edits.retain(|(number, _)| *number >= first_number);
            !edits.is_empty()
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/edit_log.rs"]
mod tests;
