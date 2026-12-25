//! Where breakpoints stand in the files on the disk while the documents have edits that are not saved (BREAKPOINT-017, BREAKPOINT-018).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;
use rustide_workspace::{BreakpointGroups, DocumentEdit, EditLog};

use crate::ListedBreakpoint;

/// The breakpoints of a solution that has closed while a document with some of them has edits that are not saved. They follow the document, so that they can be
/// put right in the user's file when it is saved.
#[derive(Debug)]
pub(crate) struct LeftBreakpoints {
    /// The solution file.
    pub(crate) solution_path: PathBuf,
    /// All its breakpoints, where their text is in the documents.
    pub(crate) breakpoints: Vec<ListedBreakpoint>,
    /// Its groups.
    pub(crate) groups: BreakpointGroups,
}

/// Returns whether the breakpoint `listed` is in the file at `path`.
pub(crate) fn is_in(listed: &ListedBreakpoint, path: &Path) -> bool {
    listed.breakpoint.path == path || is_same_path(&listed.breakpoint.path, path)
}

/// Moves those of `breakpoints` that are in the file at `path` as `edits` do, one after the other, and returns whether that changed any. One whose statement is
/// gone goes too, and two that come together at one place become one.
pub(crate) fn move_breakpoints(breakpoints: &mut Vec<ListedBreakpoint>, path: &Path, edits: &[DocumentEdit]) -> bool {
    let mut has_changed = false;
    breakpoints.retain_mut(|listed| {
        if !is_in(listed, path) {
            return true;
        }
        for edit in edits {
            let Some(statement) = listed.breakpoint.statement_after(edit) else {
                has_changed = true;
                return false;
            };
            has_changed |= statement != listed.breakpoint.statement;
            listed.breakpoint.statement = statement;
        }
        true
    });
    if has_changed {
        breakpoints.dedup_by(|later, earlier| {
            later.breakpoint.path == earlier.breakpoint.path && later.breakpoint.statement.start == earlier.breakpoint.statement.start
        });
    }
    has_changed
}

/// Returns whether a file with one of `breakpoints` has edits that are not saved.
pub(crate) fn have_unsaved_edits(breakpoints: &[ListedBreakpoint], edits: &EditLog) -> bool {
    files_of(breakpoints).into_iter().any(|path| unsaved_edits(path, edits).next().is_some())
}

/// Returns `breakpoints`, which are where their text is in the documents, where it is in the files on the disk. Those whose text is in no file are left out.
pub(crate) fn as_in_files(breakpoints: &[ListedBreakpoint], edits: &EditLog) -> Vec<ListedBreakpoint> {
    let mut in_files = breakpoints.to_vec();
    for path in files_of(breakpoints) {
        let mut taken_back = edits.clone();
        let before = taken_back.next_number();
        taken_back.take_back_unsaved(path);
        let steps: Vec<DocumentEdit> = taken_back.steps(path, before..taken_back.next_number()).collect();
        move_breakpoints(&mut in_files, path, &steps);
    }
    in_files
}

/// Returns `breakpoints`, which are where their text is in the files on the disk, where it is in the documents.
pub(crate) fn as_in_documents(breakpoints: &[ListedBreakpoint], edits: &EditLog) -> Vec<ListedBreakpoint> {
    let mut in_documents = breakpoints.to_vec();
    for path in files_of(breakpoints) {
        let steps: Vec<DocumentEdit> = unsaved_edits(path, edits).collect();
        move_breakpoints(&mut in_documents, path, &steps);
    }
    in_documents
}

/// Returns the files that `breakpoints` are in.
fn files_of(breakpoints: &[ListedBreakpoint]) -> BTreeSet<&Path> {
    breakpoints.iter().map(|listed| listed.breakpoint.path.as_path()).collect()
}

/// Returns the edits of the document at `path` that are not in its file, in order.
fn unsaved_edits(path: &Path, edits: &EditLog) -> impl Iterator<Item = DocumentEdit> {
    edits.steps(path, edits.first_unsaved(path)..edits.next_number())
}
