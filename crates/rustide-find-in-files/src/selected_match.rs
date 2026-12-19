//! The [`SelectedMatch`] type.

use std::{ops::Range, path::PathBuf, sync::Arc};

use rustide_text::{ByteOffset, LineEnding, TextEdit, TextSnapshot};
use rustide_text_search::{ReplacementText, TextPattern};

use crate::{files_to_search::FilesToSearch, find_step::StepStart, search_access::SearchAccess};

/// What is selected in the active document when Replace Next is run, and what it would be replaced with (FINDFILES-050).
#[derive(Debug)]
pub(crate) struct SelectedMatch {
    /// The document and the selection.
    pub(crate) start: StepStart,
    /// The path of the document.
    pub(crate) path: PathBuf,
    /// Its text.
    pub(crate) text: TextSnapshot,
    /// What is looked for.
    pub(crate) pattern: TextPattern,
    /// What takes its place.
    pub(crate) new_text: ReplacementText,
    /// The files that are searched. Only a document among them is changed.
    pub(crate) files: FilesToSearch,
    /// Which files may be read.
    pub(crate) access: Arc<SearchAccess>,
}

impl SelectedMatch {
    /// Returns the edit that replaces what is selected, or `None` when that is no match of this search: it has to be one as a whole and where it stands, in a
    /// document that is searched. It reads the text and can read folders, so it runs off the user interface thread.
    pub(crate) fn replace(self) -> Option<TextEdit> {
        let Self { start, path, text, pattern, new_text, files, access } = self;
        let Range { start: from, end } = start.selection;
        if from == end {
            return None;
        }
        let pattern = pattern.compile().ok()?;
        let whole = text.to_text();
        let found = pattern.captures_at(&whole, whole.floor_char_boundary(from)).filter(|captures| captures.get_match().range() == (from..end))?;
        let line_break = LineEnding::detect(&whole).unwrap_or_else(LineEnding::of_system).as_str();
        let replaced = new_text.for_pattern(&pattern).for_match(&found, line_break);
        access.prepare();
        files.check(&access).and_then(|()| access.follow(&path).map(drop)).ok()?;
        let is_searched = files.into_ordered(&Arc::default()).any(|file| file.key == start.key);
        is_searched.then(|| TextEdit::new(ByteOffset::new(from)..ByteOffset::new(end), replaced))
    }
}

#[cfg(test)]
#[path = "../tests/unit/selected_match.rs"]
mod tests;
