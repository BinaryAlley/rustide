//! The [`TakenParts`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_text::{LineIndex, TextSnapshot};

use crate::{
    IndexPart, RepositoryPath,
    index_part::{has_all, have_common},
};

/// Lines of a comparison that were taken over: those that went, and those that came.
pub(crate) type MovedLines = (Range<LineIndex>, Range<LineIndex>);

/// The lines of one comparison that were staged or unstaged one after the other, and what the index had after the last of them. While it still has that, the
/// place of the next lines is certain, also among equal ones (COMPARE-086).
#[derive(Debug, Clone)]
pub(crate) struct TakenParts {
    /// The top folder of the repository.
    top_folder: PathBuf,
    /// The file.
    path: RepositoryPath,
    /// The text that the lines were put into, as the comparison shows it.
    seen: TextSnapshot,
    /// The text that they are from.
    source: TextSnapshot,
    /// The id of the staged content after the last of them.
    object: String,
    /// The lines.
    moved: Vec<MovedLines>,
}

impl TakenParts {
    /// Creates the note that the lines of `part` came after `before`, and that the index of the repository in `top_folder` has `object` since. Returns `None`
    /// when some of the lines were among those before, so that it is not known which ones came now.
    pub(crate) fn new(top_folder: &Path, part: &IndexPart, before: Vec<MovedLines>, object: String) -> Option<Self> {
        let mut moved = before;
        moved.retain(|(gone, come)| !(has_all(&part.replaced, gone) && has_all(&part.taken, come)));
        if moved.iter().any(|(gone, come)| have_common(gone, &part.replaced) || have_common(come, &part.taken)) {
            return None;
        }
        moved.push((part.replaced.clone(), part.taken.clone()));
        Some(Self { top_folder: top_folder.to_owned(), path: part.path.clone(), seen: part.seen.clone(), source: part.source.clone(), object, moved })
    }

    /// Returns the lines that were taken over from the comparison of `part`, when the index of the repository in `top_folder` has `object`, which is what they
    /// left there.
    pub(crate) fn before(&self, top_folder: &Path, part: &IndexPart, object: &str) -> Option<&[MovedLines]> {
        let is_same_file = self.top_folder == top_folder && self.path == part.path && self.object == object;
        (is_same_file && self.seen.is_same_text(&part.seen) && self.source.is_same_text(&part.source)).then_some(&self.moved)
    }
}
