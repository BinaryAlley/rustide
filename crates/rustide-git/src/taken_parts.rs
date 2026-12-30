//! The [`TakenParts`] type.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_text::{LineIndex, TextSnapshot, WhiteSpaceAtEnds};

use crate::{
    IndexPart, RepositoryPath,
    index_part::{has_all, have_common},
};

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
    /// when some of the lines were among those before, or white space meant something else then, so that it is not known which ones came now.
    pub(crate) fn new(top_folder: &Path, part: &IndexPart, before: Vec<MovedLines>, object: String) -> Option<Self> {
        let mut moved = before;
        for one in part.each() {
            let own = MovedLines::of(&one);
            if moved.contains(&own) {
                // They were there already and were passed over.
                continue;
            }
            moved.retain(|lines| !(has_all(&own.gone, &lines.gone) && has_all(&own.come, &lines.come)));
            if moved.iter().any(|lines| lines.white_space != own.white_space || lines.has_some_of(&one)) {
                return None;
            }
            moved.push(own);
        }
        Some(Self { top_folder: top_folder.to_owned(), path: part.path.clone(), seen: part.seen.clone(), source: part.source.clone(), object, moved })
    }

    /// Returns the lines that were taken over from the texts of `part`, when the index of the repository in `top_folder` has `object`, which is what they
    /// left there.
    pub(crate) fn before(&self, top_folder: &Path, part: &IndexPart, object: &str) -> Option<&[MovedLines]> {
        let is_same_file = self.top_folder == top_folder && self.path == part.path && self.object == object;
        (is_same_file && self.seen.is_same_text(&part.seen) && self.source.is_same_text(&part.source)).then_some(&self.moved)
    }
}

/// Lines of a comparison that were taken over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MovedLines {
    /// The lines that went.
    pub(crate) gone: Range<LineIndex>,
    /// The lines that came.
    pub(crate) come: Range<LineIndex>,
    /// What white space at the ends of lines meant in the comparison.
    pub(crate) white_space: WhiteSpaceAtEnds,
}

impl MovedLines {
    /// Returns the lines of `part`, without those of further differences.
    pub(crate) fn of(part: &IndexPart) -> Self {
        Self { gone: part.replaced.clone(), come: part.taken.clone(), white_space: part.white_space }
    }

    /// Returns whether some of the lines are those of `part`.
    pub(crate) fn has_some_of(&self, part: &IndexPart) -> bool {
        have_common(&self.gone, &part.replaced) || have_common(&self.come, &part.taken)
    }
}
