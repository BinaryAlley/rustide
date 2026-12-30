//! The [`LeftReferenceLists`] type.

use std::{path::Path, sync::Arc};

use rustide_editor::EditorModel;
use rustide_text::{Bias, ByteOffset, TextVersion};

/// How the lists of references of the members of a document were left when they were closed, so that they come back that way as long as the document is open
/// (REFHINT-064).
#[derive(Debug, Default)]
pub(crate) struct LeftReferenceLists {
    /// The lists, each with where the name of its member began in the text at a version. Edits move it from there.
    lists: Vec<((ByteOffset, TextVersion), LeftReferenceList)>,
}

impl LeftReferenceLists {
    /// Remembers `list`, that of the member whose name begins at `name` in the text at a version, in place of what was remembered of that member.
    pub(crate) fn keep(&mut self, name: (ByteOffset, TextVersion), list: LeftReferenceList, model: &EditorModel) {
        self.lists.retain(|(known, _)| place_now(*known, model) != Some(name.0));
        if list != LeftReferenceList::default() {
            self.lists.push((name, list));
        }
    }

    /// Returns how the list of the member was left whose name begins at `name` in the text of `model` now.
    pub(crate) fn find(&self, name: ByteOffset, model: &EditorModel) -> Option<&LeftReferenceList> {
        self.lists.iter().find(|(known, _)| place_now(*known, model) == Some(name)).map(|(_, list)| list)
    }
}

/// How a list of references was left.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct LeftReferenceList {
    /// The paths of the files that were folded.
    pub(crate) folded: Vec<String>,
    /// The row that was chosen last.
    pub(crate) chosen: Option<ChosenRow>,
}

/// A row of a list of references that can be recognized in a later one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChosenRow {
    /// The heading of the file with this path.
    File(String),
    /// A place.
    Place {
        /// Its file.
        path: Arc<Path>,
        /// The line it was on, counted from 1. Edits can have moved it since.
        line: u32,
        /// The column it began in, counted from 1, if that is known. It tells several in one line apart.
        column: Option<u32>,
        /// The text of that line.
        code: String,
    },
}

/// Returns where a name is in the text of `model` now that began at an offset in the text at a version.
fn place_now((offset, version): (ByteOffset, TextVersion), model: &EditorModel) -> Option<ByteOffset> {
    model.map_offset(offset, version, Bias::Right).ok()
}

#[cfg(test)]
#[path = "../tests/unit/left_reference_lists.rs"]
mod tests;
