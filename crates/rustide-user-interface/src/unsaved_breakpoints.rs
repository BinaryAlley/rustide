//! Where breakpoints stand in the files on the disk while the documents have edits that are not saved (BREAKPOINT-017, BREAKPOINT-018).

use std::path::{Path, PathBuf};

use rustide_workspace::{BreakpointGroups, DocumentEdit, EditLog};

use crate::breakpoint_list::BreakpointList;

/// The breakpoints of a solution that has closed while a document with some of them has edits that are not saved. They follow the document, so that they can be
/// put right in the user's file when it is saved.
#[derive(Debug)]
pub(crate) struct LeftBreakpoints {
    /// The solution file.
    pub(crate) solution_path: PathBuf,
    /// All its breakpoints, where their text is in the documents.
    pub(crate) breakpoints: BreakpointList,
    /// Its groups.
    pub(crate) groups: BreakpointGroups,
}

/// Returns whether a file with one of `breakpoints` has edits that are not saved.
pub(crate) fn have_unsaved_edits(breakpoints: &BreakpointList, edits: &EditLog) -> bool {
    breakpoints.files().any(|path| unsaved_edits(path, edits).next().is_some())
}

/// Returns `breakpoints`, which are where their text is in the documents, where it is in the files on the disk. Those whose text is in no file are left out.
pub(crate) fn as_in_files(breakpoints: &BreakpointList, edits: &EditLog) -> BreakpointList {
    let mut in_files = breakpoints.clone();
    let mut taken_back = edits.clone();
    for path in breakpoints.files() {
        let before = taken_back.next_number();
        taken_back.take_back_unsaved(path);
        let steps: Vec<DocumentEdit> = taken_back.steps(path, before..taken_back.next_number()).collect();
        in_files.follow_edits(path, &steps);
    }
    in_files
}

/// Returns `breakpoints`, which are where their text is in the files on the disk, where it is in the documents.
pub(crate) fn as_in_documents(breakpoints: &BreakpointList, edits: &EditLog) -> BreakpointList {
    let mut in_documents = breakpoints.clone();
    for path in breakpoints.files() {
        let steps: Vec<DocumentEdit> = unsaved_edits(path, edits).collect();
        in_documents.follow_edits(path, &steps);
    }
    in_documents
}
/// Returns the edits of the document at `path` that are not in its file, in order.
fn unsaved_edits(path: &Path, edits: &EditLog) -> impl Iterator<Item = DocumentEdit> {
    edits.steps(path, edits.first_unsaved(path)..edits.next_number())
}
