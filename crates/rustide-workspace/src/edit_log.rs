//! The [`EditLog`] type.

use std::{ops::Range, path::Path, sync::Arc};

use rustide_platform::PathMap;

use crate::{DocumentEdit, SourcePosition};

/// The edits made to documents, in order, for places that were reported before some of them and are asked for later.
///
/// Taking note of an edit costs the same however many there are. Following them costs one step for each edit of the document that the place is in.
/// However the path of a document is spelled, it means the same document ([`PathMap`]). A clone shares the edits of every document until one of the two changes
/// them, and then only those of that document are copied.
#[derive(Debug, Clone, Default)]
pub struct EditLog {
    /// The edits of each document.
    documents: PathMap<Arc<EditedDocument>>,
    /// The number the next edit gets.
    next_number: u64,
}

/// The edits of a document.
#[derive(Debug, Clone, Default)]
struct EditedDocument {
    /// The edits, in order.
    edits: Vec<RecordedEdit>,
    /// The number of the first edit that is not in the file, as far as the document was saved since the first edit.
    first_unsaved: u64,
}

/// An edit of a document.
#[derive(Debug, Clone)]
struct RecordedEdit {
    /// Its number.
    number: u64,
    /// The edit.
    edit: DocumentEdit,
    /// The number at which the edit was taken back, because the document was closed without saving it; `None` while it was not.
    taken_back_at: Option<u64>,
}

impl EditedDocument {
    /// Keeps only those edits of `document` for which `should_keep` holds, and returns whether there are any. Edits that all stay are not copied.
    fn keep(document: &mut Arc<Self>, should_keep: impl Fn(&RecordedEdit) -> bool) -> bool {
        if !document.edits.iter().all(&should_keep) {
            Arc::make_mut(document).edits.retain(should_keep);
        }
        !document.edits.is_empty()
    }
}

impl EditLog {
    /// Returns the number the next edit gets.
    pub const fn next_number(&self) -> u64 {
        self.next_number
    }

    /// Adds `edits` of the document at `path`.
    pub fn record(&mut self, path: &Path, edits: &[DocumentEdit]) {
        if !self.documents.contains(path) {
            self.documents.insert(path, Arc::default());
        }
        let Some(document) = self.documents.get_mut(path).map(Arc::make_mut) else { return };
        for edit in edits {
            document.edits.push(RecordedEdit { number: self.next_number, edit: edit.clone(), taken_back_at: None });
            self.next_number = self.next_number.saturating_add(1);
        }
    }

    /// Returns where the code at `position` of the document at `path` is after the edits with the number `first_number` and later ones.
    pub fn map(&self, path: &Path, position: SourcePosition, first_number: u64) -> SourcePosition {
        self.steps(path, first_number..self.next_number).fold(position, |current, edit| edit.map(current))
    }

    /// Returns the edits that lead from the text of the document at `path` before the edit with the number `numbers.start` to the one before that with the
    /// number `numbers.end`, in order.
    ///
    /// Edits that were taken back in between ([`Self::take_back_unsaved`]) are not among them, so that places in text which one of them deleted are found
    /// again. Of those that the first text has already, the opposite is.
    pub fn steps(&self, path: &Path, numbers: Range<u64>) -> impl Iterator<Item = DocumentEdit> {
        let edits = self.documents.get(path).map_or(&[][..], |document| document.edits.as_slice());
        let (earlier, later) = edits.split_at(edits.partition_point(|recorded| recorded.number < numbers.start));
        let Range { start, end } = numbers;
        let is_taken_back = move |recorded: &&RecordedEdit| recorded.taken_back_at.is_some_and(|number| (start..end).contains(&number));
        let opposites = earlier.iter().rev().take_while(is_taken_back).map(|recorded| recorded.edit.opposite());
        let made = later.iter().take_while(move |recorded| recorded.number < end).filter(move |recorded| !is_taken_back(recorded));
        opposites.chain(made.map(|recorded| recorded.edit.clone()))
    }

    /// Takes note that the document at `path` was saved with all its edits but the last `unsaved_count`, so that [`Self::take_back_unsaved`] leaves them.
    pub fn mark_saved(&mut self, path: &Path, unsaved_count: usize) {
        if let Some(document) = self.documents.get_mut(path).map(Arc::make_mut) {
            let saved_count = document.edits.len().saturating_sub(unsaved_count);
            document.first_unsaved = document.edits.get(saved_count).map_or(self.next_number, |recorded| recorded.number);
        }
    }

    /// Returns the number of the first edit of the document at `path` that is not in its file, or 0 when it was not saved since its first edit.
    pub fn first_unsaved(&self, path: &Path) -> u64 {
        self.documents.get(path).map_or(0, |document| document.first_unsaved)
    }

    /// Takes note that the document at `path` was closed without saving, so that its text is that of its file again. This takes a number, as an edit does, so
    /// that the text before it has another one than the text after it.
    pub fn take_back_unsaved(&mut self, path: &Path) {
        let number = self.next_number;
        self.next_number = number.saturating_add(1);
        if let Some(document) = self.documents.get_mut(path).map(Arc::make_mut) {
            let first = document.edits.partition_point(|recorded| recorded.number < document.first_unsaved);
            for recorded in document.edits.iter_mut().skip(first) {
                recorded.taken_back_at = Some(number);
            }
            document.first_unsaved = self.next_number;
        }
    }

    /// Lets the edits of the document at `from` be those of the document at `to`, because its file was renamed with the document open.
    pub fn follow_rename(&mut self, from: &Path, to: &Path) {
        let document = self.documents.remove(from);
        self.documents.remove(to);
        if let Some(document) = document {
            self.documents.insert(to, document);
        }
    }

    /// Forgets the edits of the document at `path`.
    pub fn forget(&mut self, path: &Path) {
        self.documents.remove(path);
    }

    /// Forgets the edits before the one with the number `first_number`.
    pub fn forget_before(&mut self, first_number: u64) {
        self.retain(|_, recorded| recorded.number >= first_number);
    }

    /// Forgets the edits of each document before the one with the number that `first_number` returns for its path, and all of them when it returns `None`.
    /// This asks only for the documents that have edits.
    pub fn keep_from(&mut self, first_number: impl Fn(&Path) -> Option<u64>) {
        self.documents.retain(|path, document| {
            let first_kept = first_number(path);
            EditedDocument::keep(document, |recorded| first_kept.is_some_and(|first| recorded.number >= first))
        });
    }

    /// Forgets the edits of every document that are in its file, or were taken back.
    pub fn forget_saved(&mut self) {
        self.retain(|first_unsaved, recorded| recorded.number >= first_unsaved);
    }

    /// Forgets the edits of the document at `path` that are in its file, or were taken back, as far as they are before the one with the number `end`.
    pub fn forget_saved_in(&mut self, path: &Path, end: u64) {
        if let Some(document) = self.documents.get_mut(path) {
            let first_kept = document.first_unsaved.min(end);
            if !EditedDocument::keep(document, |recorded| recorded.number >= first_kept) {
                self.documents.remove(path);
            }
        }
    }

    /// Keeps only those edits for which `should_keep` holds, which gets the number of the first unsaved edit of the document too.
    fn retain(&mut self, should_keep: impl Fn(u64, &RecordedEdit) -> bool) {
        self.documents.retain(|_, document| {
            let first_unsaved = document.first_unsaved;
            EditedDocument::keep(document, |recorded| should_keep(first_unsaved, recorded))
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/edit_log.rs"]
mod tests;
