//! The [`EditedFiles`] type.

use std::collections::HashMap;

use parking_lot::Mutex;
use rustide_text::TextSnapshot;

use crate::path_key::PathKey;

/// The files that were edited in Rustide since a search began. One that is searched only after that is searched as it is then.
///
/// Places that were found follow the edits made since the text in which they were found, so whoever searches a file has to know which edits are in its text.
/// The user interface thread takes note of an edit while it is made, so before anything can save it. Whoever finds the same here before and after having read a
/// file therefore knows which edits are in what was read.
#[derive(Debug, Default)]
pub(crate) struct EditedFiles {
    /// The files by their keys.
    files: Mutex<HashMap<PathKey, EditedFile>>,
}

/// A file that was edited.
#[derive(Debug, Clone)]
pub(crate) struct EditedFile {
    /// The text in the editor, or `None` when it was closed without saving, so that the file holds the text again.
    pub(crate) text: Option<TextSnapshot>,
    /// The number of the first edit that is not in the text.
    pub(crate) first_edit: u64,
}

impl EditedFiles {
    /// Takes note of what the file with the key `key` is now.
    pub(crate) fn set(&self, key: &PathKey, file: EditedFile) {
        self.files.lock().insert(key.clone(), file);
    }

    /// Returns what the file with the key `key` is now, or `None` when it was not edited.
    pub(crate) fn get(&self, key: &PathKey) -> Option<EditedFile> {
        self.files.lock().get(key).cloned()
    }
}
