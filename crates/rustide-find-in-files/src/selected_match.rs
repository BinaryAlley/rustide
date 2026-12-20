//! The [`SelectedMatch`] type.

use std::{path::PathBuf, sync::Arc};

use rustide_text::{TextEdit, TextSnapshot};
use rustide_text_search::{ReplacementText, TextPattern};

use crate::{
    file_to_search::TextSource,
    files_to_search::FilesToSearch,
    find_step::StepStart,
    search_access::SearchAccess,
    search_round::{FileStand, RoundOrigin, RoundStand},
};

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
    /// Returns how far a round is that begins with replacing this: it ends before the new text, which is not searched.
    pub(crate) fn round_stand(&self) -> RoundStand {
        let origin = RoundOrigin { offset: self.start.selection.start, version: self.text.version() };
        RoundStand { first: self.start.key.clone(), in_file: FileStand { origin: Some(origin), has_passed_end: false } }
    }

    /// Returns the edit that replaces what is selected, or `None` when that is no match of this search: it has to be one as a whole and where it stands, in a
    /// document that is searched. It reads the text and can read folders, so it runs off the user interface thread.
    pub(crate) fn replace(self) -> Option<TextEdit> {
        let Self { start, path, text, pattern, new_text, files, access } = self;
        let pattern = pattern.compile().ok()?;
        let edit = new_text.for_pattern(&pattern).edit_at(&text.to_text(), &pattern, &start.selection)?;
        access.prepare();
        files.check(&access).and_then(|()| access.follow(&path).map(drop)).ok()?;
        let has_selection = |source: &TextSource| match source {
            TextSource::Part(_, parts) => parts.contains(&edit.range),
            TextSource::Document(_) | TextSource::Disk | TextSource::Closed(_) => true,
        };
        let is_searched = files.into_ordered(&Arc::default()).any(|file| file.key == start.key && has_selection(&file.source));
        is_searched.then_some(edit)
    }
}

#[cfg(test)]
#[path = "../tests/unit/selected_match.rs"]
mod tests;
