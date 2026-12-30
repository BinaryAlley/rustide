//! The [`CallOrder`] type.

use std::collections::{HashMap, HashSet};

use rustide_heap_snapshot::AllocationTree;

use crate::numbers::{to_number, to_place};

/// Which rows of a tree of calls are in view, and in which order (MEMPROF-092). Only what the user has opened is in it, however large the tree is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct CallOrder {
    /// The numbers of the rows in view with their levels, from the top.
    shown: Vec<(u32, usize)>,
    /// Where each of them is.
    positions: HashMap<u32, usize>,
    /// The rows whose rows below them are in view, or would be if those above them were open too.
    opened: HashSet<u32>,
}

impl CallOrder {
    /// Returns the uppermost rows of `tree`. A single one is opened.
    pub(crate) fn new(tree: &AllocationTree) -> Self {
        let mut opened = HashSet::new();
        let roots = tree.roots();
        if roots.len() == 1 {
            open_chain(tree, to_number(roots.start), &mut opened);
        }
        Self::with_opened(tree, opened)
    }

    /// Returns the rows of `tree` in view when those of `opened` are open.
    fn with_opened(tree: &AllocationTree, opened: HashSet<u32>) -> Self {
        let mut shown = Vec::new();
        let mut levels = vec![tree.roots()];
        while let Some(below) = levels.last_mut() {
            let Some(place) = below.next() else {
                levels.pop();
                continue;
            };
            let number = to_number(place);
            shown.push((number, levels.len().saturating_sub(1)));
            let children = tree.rows().get(place).map(|row| row.children.clone());
            levels.extend(children.filter(|_| opened.contains(&number)));
        }
        let positions = shown.iter().enumerate().map(|(position, (number, _))| (*number, position)).collect();
        Self { shown, positions, opened }
    }

    /// Returns the order after the row `number` of `tree` was opened or closed, or `None` when nothing is below it. While there is only one row below the
    /// opened one, that opens too, because there is nothing to choose between.
    pub(crate) fn toggled(&self, tree: &AllocationTree, number: u32) -> Option<Self> {
        tree.rows().get(to_place(number)).filter(|row| !row.children.is_empty())?;
        let mut opened = self.opened.clone();
        if !opened.remove(&number) {
            open_chain(tree, number, &mut opened);
        }
        Some(Self::with_opened(tree, opened))
    }

    /// Returns the rows in view with their levels.
    pub(crate) fn shown(&self) -> &[(u32, usize)] {
        &self.shown
    }

    /// Returns where the row `number` is in view.
    pub(crate) fn position(&self, number: u32) -> Option<usize> {
        self.positions.get(&number).copied()
    }

    /// Returns whether the row `number` is open.
    pub(crate) fn is_open(&self, number: u32) -> bool {
        self.opened.contains(&number)
    }

    /// Returns the row above the one at `position`, to which it belongs.
    pub(crate) fn parent_at(&self, position: usize) -> Option<u32> {
        let (_, level) = self.shown.get(position)?;
        let before = self.shown.iter().take(position).rev();
        before.copied().find(|(_, other)| other < level).map(|(number, _)| number)
    }
}

/// Opens the row `number` of `tree` in `opened`, and those below it as long as each has only one below it.
fn open_chain(tree: &AllocationTree, number: u32, opened: &mut HashSet<u32>) {
    let mut next = Some(number);
    while let Some(present) = next {
        let Some(row) = tree.rows().get(to_place(present)).filter(|row| !row.children.is_empty()) else { return };
        opened.insert(present);
        next = (row.children.len() == 1).then(|| to_number(row.children.start));
    }
}

#[cfg(test)]
#[path = "../tests/unit/call_order.rs"]
pub(crate) mod tests;
