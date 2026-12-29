//! The [`BreakpointList`] type.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::Path,
    slice,
};

use rustide_platform::{is_same_path, path_after_rename};
use rustide_workspace::{BreakpointId, DocumentEdit};

use crate::ListedBreakpoint;

/// Breakpoints by file and by place in it. It knows where those of each file are, so that an edit of a document costs nothing for the breakpoints of the others
/// (BREAKPOINT-070).
#[derive(Debug, Clone, Default)]
pub(crate) struct BreakpointList {
    /// The breakpoints, in order.
    all: Vec<ListedBreakpoint>,
    /// Where those of each file are in the list.
    files: Vec<Range<usize>>,
    /// Where each breakpoint is in the list.
    places: HashMap<BreakpointId, usize>,
}

/// What edits have done to the breakpoints of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreakpointMovement {
    /// Every breakpoint is where it was.
    Nothing,
    /// At least one is elsewhere, and all are still there.
    Moved,
    /// At least one is gone.
    SomeGone,
}

impl BreakpointList {
    /// Creates the list of `breakpoints`, which can be in any order.
    pub(crate) fn new(breakpoints: Vec<ListedBreakpoint>) -> Self {
        let mut list = Self { all: breakpoints, ..Self::default() };
        list.sort();
        list
    }

    /// Returns every breakpoint, by file and by place in it.
    pub(crate) fn all(&self) -> &[ListedBreakpoint] {
        &self.all
    }

    /// Returns whether there is none.
    pub(crate) const fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Returns the breakpoint `id`, or `None` when it is not in the list.
    pub(crate) fn get(&self, id: BreakpointId) -> Option<&ListedBreakpoint> {
        self.all.get(*self.places.get(&id)?)
    }

    /// Returns the files that have breakpoints. One whose path is written in several ways is there once for each.
    pub(crate) fn files(&self) -> impl Iterator<Item = &Path> {
        self.files.iter().filter_map(|range| self.all.get(range.start)).map(|listed| listed.breakpoint.path.as_path())
    }

    /// Returns the breakpoints in the file at `path`, by place.
    pub(crate) fn in_file(&self, path: &Path) -> impl Iterator<Item = &ListedBreakpoint> {
        self.files.iter().filter_map(|range| self.all.get(range.clone())).filter(move |of_file| are_in(of_file, path)).flatten()
    }

    /// Returns the breakpoints to be changed in everything but their identifiers, their files and their places.
    pub(crate) fn iter_mut(&mut self) -> slice::IterMut<'_, ListedBreakpoint> {
        self.all.iter_mut()
    }

    /// Adds `breakpoints`, which can be in any order.
    pub(crate) fn add(&mut self, breakpoints: Vec<ListedBreakpoint>) {
        self.all.extend(breakpoints);
        self.sort();
    }

    /// Removes the breakpoints `gone`, as far as they are there, and returns whether any was.
    pub(crate) fn remove(&mut self, gone: &HashSet<BreakpointId>) -> bool {
        let count = self.all.len();
        self.all.retain(|listed| !gone.contains(&listed.id));
        let has_changed = self.all.len() != count;
        if has_changed {
            self.find_places();
        }
        has_changed
    }

    /// Takes that the file or folder at `old` is the one at `new` now, and returns whether it has any breakpoints, or a file below it has.
    pub(crate) fn rename(&mut self, old: &Path, new: &Path) -> bool {
        let mut has_changed = false;
        for listed in &mut self.all {
            if let Some(path) = path_after_rename(&listed.breakpoint.path, old, new) {
                listed.breakpoint.path = path;
                has_changed = true;
            }
        }
        if has_changed {
            self.sort();
        }
        has_changed
    }

    /// Moves the breakpoints in the file at `path` as `edits` do, one after the other. One whose statement is gone goes too, and two that come together at one
    /// place become one.
    pub(crate) fn follow_edits(&mut self, path: &Path, edits: &[DocumentEdit]) -> BreakpointMovement {
        let mut has_moved = false;
        let mut gone = HashSet::new();
        for range in &self.files {
            let Some(of_file) = self.all.get_mut(range.clone()).filter(|of_file| are_in(of_file, path)) else { continue };
            let mut last_start = None;
            for listed in of_file {
                let before = listed.breakpoint.statement.clone();
                let is_there = edits.iter().all(|edit| {
                    let after = listed.breakpoint.statement_after(edit);
                    after.map(|statement| listed.breakpoint.statement = statement).is_some()
                });
                let start = Some(listed.breakpoint.statement.start);
                if is_there && start != last_start {
                    has_moved |= listed.breakpoint.statement != before;
                    last_start = start;
                } else {
                    gone.insert(listed.id);
                }
            }
        }
        if self.remove(&gone) {
            BreakpointMovement::SomeGone
        } else if has_moved {
            BreakpointMovement::Moved
        } else {
            BreakpointMovement::Nothing
        }
    }

    /// Puts the breakpoints in order.
    fn sort(&mut self) {
        self.all.sort_by(|left, right| {
            let place = |listed: &ListedBreakpoint| listed.breakpoint.statement.start;
            left.breakpoint.path.cmp(&right.breakpoint.path).then_with(|| place(left).cmp(&place(right)))
        });
        self.find_places();
    }

    /// Finds out where each file and each breakpoint is in the list, which is in order.
    fn find_places(&mut self) {
        self.files.clear();
        let mut start = 0_usize;
        for of_file in self.all.chunk_by(|left, right| left.breakpoint.path == right.breakpoint.path) {
            let end = start.saturating_add(of_file.len());
            self.files.push(start..end);
            start = end;
        }
        self.places = self.all.iter().enumerate().map(|(place, listed)| (listed.id, place)).collect();
    }
}

/// Returns whether `of_file`, breakpoints that are all in one file, are in the one at `path`.
fn are_in(of_file: &[ListedBreakpoint], path: &Path) -> bool {
    of_file.first().is_some_and(|listed| is_at(&listed.breakpoint.path, path))
}

/// Returns whether `known` and `path` are the same file.
fn is_at(known: &Path, path: &Path) -> bool {
    known == path || is_same_path(known, path)
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_list.rs"]
mod tests;
