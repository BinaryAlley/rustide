//! The [`ListedDeclaration`] type, and the places of the results in a text.

use std::{path::Path, sync::Arc};

use gpui::WeakEntity;
use rustide_platform::is_same_path;
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_workspace::{EditLog, SourcePosition};

use crate::EditorView;

/// The declaration whose uses a list by file has (REFHINT-050). It follows the edits as the places do, so that the search can be repeated (REFHINT-060).
#[derive(Debug, Clone)]
pub(crate) struct ListedDeclaration {
    /// Its name with that of its type in front, such as `Cart.Total`.
    pub(crate) name: String,
    /// The file.
    pub(crate) path: Arc<Path>,
    /// Where its name begins before the edit with the number [`Self::first_edit`].
    pub(crate) place: SourcePosition,
    /// The number of the first edit that it follows.
    pub(crate) first_edit: u64,
    /// The editor in which the list was opened.
    pub(crate) editor: WeakEntity<EditorView>,
}

impl ListedDeclaration {
    /// Returns where the name begins after `edits`.
    pub(crate) fn place_after(&self, edits: &EditLog) -> SourcePosition {
        edits.map(&self.path, self.place, self.first_edit)
    }

    /// Moves the declaration, if it is in the file at `path`, to where it is before the edit with the number `end` in `edits`, so that the edits before it are
    /// not needed for it any more.
    pub(crate) fn move_to(&mut self, end: u64, path: &Path, edits: &EditLog) {
        if self.first_edit < end && is_same_path(&self.path, path) {
            self.place = edits.steps(path, self.first_edit..end).fold(self.place, |current, edit| edit.map(current));
            self.first_edit = end;
        }
    }
}

/// Returns where `offset` is in `snapshot`, as a line counted from 1 and a column in UTF-16 code units counted from 1.
pub(crate) fn place_of_offset(snapshot: &TextSnapshot, offset: ByteOffset) -> Option<SourcePosition> {
    let line = snapshot.line_of(offset);
    let column = snapshot.utf16_of(offset).saturating_sub(snapshot.utf16_of(snapshot.line_start(line)?));
    let number = |index: usize| u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
    Some(SourcePosition { line: number(line.get()), column: Some(number(column)) })
}

/// Returns the offset of `place` in `snapshot`, no further than the end of its line, or `None` when there is no such line.
pub(crate) fn offset_of_place(snapshot: &TextSnapshot, place: SourcePosition) -> Option<ByteOffset> {
    let index = |number: u32| usize::try_from(number).unwrap_or(usize::MAX).checked_sub(1);
    let line = LineIndex::new(index(place.line)?);
    let units = index(place.column.unwrap_or(1))?;
    let start = snapshot.line_start(line)?;
    Some(snapshot.offset_of_utf16(snapshot.utf16_of(start).saturating_add(units)).min(snapshot.line_end(line)?))
}

#[cfg(test)]
#[path = "../tests/unit/listed_declaration.rs"]
mod tests;
