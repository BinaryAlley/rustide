//! The [`KeptBreakpoints`] type.

use std::{
    collections::{HashMap, hash_map::Entry},
    path::{Path, PathBuf},
};

use rustide_platform::part_key;

use crate::{Breakpoint, BreakpointGroups, BreakpointId, SourcePosition};

/// The breakpoints of a solution with the groups that they are in, as a file keeps them (BREAKPOINT-017, BREAKPOINT-071).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeptBreakpoints {
    /// The breakpoints. What one waits for is named by its place in this list, counted from one, since its identifier does not outlive Rustide. None
    /// waits for itself, also not through others.
    pub breakpoints: Vec<Breakpoint>,
    /// The groups, also those that no breakpoint is in. Each group of a breakpoint is one of them.
    pub groups: BreakpointGroups,
}

/// The first spelling of each path, since every way to write the path of a file means the same file.
#[derive(Debug, Default)]
struct FirstSpellings {
    /// The first spelling, by the parts of the path as the operating system compares them.
    by_parts: HashMap<Vec<String>, PathBuf>,
    /// The first spelling by each one that was met, so that the parts of a path are looked at once.
    by_spelling: HashMap<PathBuf, PathBuf>,
}

impl FirstSpellings {
    /// Returns the first spelling of `path` that was met, which is `path` itself for a new file.
    fn of(&mut self, path: &Path) -> PathBuf {
        if let Some(known) = self.by_spelling.get(path) {
            return known.clone();
        }
        let first = self.by_parts.entry(path.components().map(part_key).collect()).or_insert_with(|| path.to_path_buf()).clone();
        self.by_spelling.insert(path.to_path_buf(), first.clone());
        first
    }
}

impl KeptBreakpoints {
    /// Returns whether there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.breakpoints.is_empty() && self.groups.is_empty()
    }

    /// Adds those breakpoints of `other` behind the others that begin where none does yet, with the groups that they are in, and all groups of `other`. One
    /// that was there stays as it is. Returns how many breakpoints were added.
    pub fn add(&mut self, other: Self) -> usize {
        for name in other.groups.names() {
            self.groups.add(name);
        }
        let mut spellings = FirstSpellings::default();
        let mut places: HashMap<(PathBuf, SourcePosition), BreakpointId> = HashMap::new();
        for (breakpoint, place) in self.breakpoints.iter().zip((1_u64..).map(BreakpointId::new)) {
            places.entry((spellings.of(&breakpoint.path), breakpoint.statement.start)).or_insert(place);
        }
        let count = self.breakpoints.len();
        let mut next = (1_u64..).map(BreakpointId::new).skip(count);
        // What a breakpoint waits for is named by its place in `other`, which can be that of one that was there before.
        let mut new_places: HashMap<BreakpointId, BreakpointId> = HashMap::new();
        for (breakpoint, place) in other.breakpoints.into_iter().zip((1_u64..).map(BreakpointId::new)) {
            let path = spellings.of(&breakpoint.path);
            let new_place = match places.entry((path.clone(), breakpoint.statement.start)) {
                Entry::Occupied(there) => *there.get(),
                Entry::Vacant(free) => {
                    let Some(added) = next.next() else { break };
                    // The group can be there already with other capitals.
                    let group = breakpoint.group.as_deref().and_then(|name| self.groups.add(name));
                    self.breakpoints.push(Breakpoint { path, group, ..breakpoint });
                    *free.insert(added)
                }
            };
            new_places.insert(place, new_place);
        }
        // No circle comes of it: those that were there before wait for none of the new ones, and `other` has none.
        for added in self.breakpoints.iter_mut().skip(count) {
            added.settings.waits_for = added.settings.waits_for.and_then(|awaited| new_places.get(&awaited).copied());
        }
        self.breakpoints.len().saturating_sub(count)
    }
}

#[cfg(test)]
#[path = "../tests/unit/kept_breakpoints.rs"]
mod tests;
