//! The [`OtherCalls`] type: the calls that led to where a paused program is (DEBUGRUN-041).

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Entity, EntityId};
use rustide_debug_adapter::CallFrame;
use rustide_editor::TextMarks;
use rustide_platform::{is_same_path, plain_path};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{DocumentEntry, DocumentWell, TextMarkKind, TextSurfaceHandle};
use rustide_workspace::PausedFrames;

use crate::next_statement::NextStatement;

/// The marks of the calls of the frames below the newest one: a gray fill, without an arrow (DEBUGRUN-041). They lie over what the editor marks by itself, and
/// under the matches of a search and the next statement, which stay readable on them.
static OTHER_CALL: TextMarkKind = TextMarkKind {
    id: "debug.other-call",
    order: 10,
    fill: |colors| colors.other_call_fill,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// The calls of the frames below the newest one in one pause of the program, and the open documents that show marks for them. It opens no document.
///
/// However deep the stack is, each place counts once, and each opening of a document is looked at once. So an endless recursion costs one mark, and typing
/// while the program is paused costs a glance at the list of open documents.
pub(crate) struct OtherCalls {
    /// The calls in each file that has any.
    files: Vec<CallsInFile>,
    /// The views of the documents that were looked at.
    looked_at: BTreeSet<EntityId>,
    /// The texts that have marks. One whose document was closed stays here until the pause is over.
    marked: Vec<TextSurfaceHandle>,
}

impl OtherCalls {
    /// Returns the calls that `frames` tell, whose newest frame comes first. A frame without a source file or a line has no call to mark.
    pub(crate) fn of(frames: &PausedFrames) -> Self {
        let listed: &[CallFrame] = match frames {
            PausedFrames::Listed { frames, .. } => frames,
            PausedFrames::Unknown | PausedFrames::Refused { .. } => &[],
        };
        let mut places = BTreeSet::new();
        let mut calls_by_path: BTreeMap<&str, Vec<NextStatement>> = BTreeMap::new();
        for frame in listed.iter().skip(1) {
            let Some(source) = &frame.source else { continue };
            if places.insert((source.path.as_str(), frame.line, frame.column, frame.end_line, frame.end_column)) {
                calls_by_path.entry(&source.path).or_default().extend(NextStatement::of_frame(frame));
            }
        }
        let files = calls_by_path.into_iter().map(|(path, calls)| CallsInFile::new(Path::new(path), calls)).collect();
        Self { files, looked_at: BTreeSet::new(), marked: Vec::new() }
    }

    /// Marks the calls in each of the open `documents` that has any and was not looked at yet. A document that is still being read gets its marks once it has
    /// loaded, and one that is opened again gets them again, so this runs whenever the open documents change. The marks are set on the text that the document
    /// has then, and move with it from there on (DEBUGRUN-044).
    pub(crate) fn mark(&mut self, documents: &Entity<DocumentWell>, app: &mut App) {
        if self.files.is_empty() {
            return;
        }
        let is_new = |entry: &&DocumentEntry| !self.looked_at.contains(&entry.view().entity_id()) && !entry.is_loading(app);
        let new_entries: Vec<DocumentEntry> = documents.read(app).documents().into_iter().filter(is_new).cloned().collect();
        for entry in new_entries {
            let calls: Vec<&NextStatement> = self.files.iter().filter(|file| file.is_at(entry.path())).flat_map(|file| &file.calls).collect();
            if !calls.is_empty() {
                // A document that is closed to whoever acts right now is asked again with the next change.
                let Ok(surface) = entry.text_surface(app) else { continue };
                if let Some((shown, marks)) = surface.and_then(|shown| Some((shown.clone(), marks_in(&shown.text_snapshot(app)?, &calls)?))) {
                    shown.set_marks(&OTHER_CALL, Some(marks), app);
                    self.marked.push(shown);
                }
            }
            self.looked_at.insert(entry.view().entity_id());
        }
    }

    /// Takes all marks away, because the pause is over (DEBUGRUN-043).
    pub(crate) fn unmark(self, app: &mut App) {
        for surface in self.marked {
            surface.set_marks(&OTHER_CALL, None, app);
        }
    }
}

/// The calls in one source file.
struct CallsInFile {
    /// The path as the debugger told it.
    path: PathBuf,
    /// The path written plainly, if its text alone tells that.
    plain_path: Option<PathBuf>,
    /// The calls, each place once.
    calls: Vec<NextStatement>,
}

impl CallsInFile {
    /// Creates the value for `calls` in the file at `path`.
    fn new(path: &Path, calls: Vec<NextStatement>) -> Self {
        Self { path: path.to_path_buf(), plain_path: plain_path(path), calls }
    }

    /// Returns whether the document at `document_path` shows the file, which the debugger may spell in another way.
    fn is_at(&self, document_path: &Path) -> bool {
        self.path == document_path || self.plain_path.as_ref().is_some_and(|plain| is_same_path(document_path, plain))
    }
}

/// Returns the marks of `calls` in `text`; `None` when the text has none of their lines.
fn marks_in(text: &TextSnapshot, calls: &[&NextStatement]) -> Option<TextMarks> {
    let ranges = without_overlaps(calls.iter().filter_map(|call| call.range_in(text)).collect());
    if ranges.is_empty() {
        return None;
    }
    TextMarks::new(Arc::from(ranges), text.version()).inspect_err(|error| tracing::warn!(%error, "the calls of a paused program cannot be marked")).ok()
}

/// Returns `ranges` in the order of the text. Those that overlap become one, such as the call of a method and a call in a lambda that is passed to it.
fn without_overlaps(mut ranges: Vec<Range<ByteOffset>>) -> Vec<Range<ByteOffset>> {
    ranges.sort_by_key(|range| (range.start, range.end));
    ranges.dedup();
    let mut separate: Vec<Range<ByteOffset>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match separate.last_mut() {
            Some(last) if range.start < last.end => last.end = last.end.max(range.end),
            Some(_) | None => separate.push(range),
        }
    }
    separate
}

#[cfg(test)]
#[path = "../tests/unit/other_calls.rs"]
mod tests;
