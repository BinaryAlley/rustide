//! The [`RecoveryChoice`] and [`RecoveryRows`] types.

use std::{cmp::Reverse, collections::BTreeSet, path::PathBuf, sync::Arc};

use rustide_workspace::LeftCopyId;

use crate::{ListRows, ListSelection, SelectionChange, offered_copy::OfferedCopy};

/// What the user has chosen so far in the dialog that offers unsaved work (RECOVER-041, RECOVER-045).
#[derive(Debug)]
pub(crate) struct RecoveryChoice {
    /// The copies, with those that are ticked.
    pub(crate) rows: RecoveryRows,
    /// The row that the keys go on from.
    pub(crate) selection: ListSelection<RecoveryRows>,
    /// The solution that is offered too.
    pub(crate) solution: Option<OfferedSolution>,
}

/// The solution that was open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OfferedSolution {
    /// Its file.
    pub(crate) path: PathBuf,
    /// Whether it is to be opened.
    pub(crate) is_ticked: bool,
}

/// The copies that are offered, the newest first.
#[derive(Debug, Clone)]
pub(crate) struct RecoveryRows {
    /// The copies.
    copies: Arc<[OfferedCopy]>,
    /// Those that are ticked.
    ticked: Arc<BTreeSet<LeftCopyId>>,
}

impl RecoveryChoice {
    /// Offers `copies`, all ticked that can be, but of several copies of one file only the newest. The solution of the newest copy is offered too, unless
    /// `has_solution` says that one is open already.
    pub(crate) fn new(mut copies: Vec<OfferedCopy>, has_solution: bool) -> Self {
        copies.sort_by_key(|copy| Reverse(copy.written_at));
        let mut ticked = BTreeSet::new();
        for (position, copy) in copies.iter().enumerate() {
            let mut newer = copies.iter().take(position).filter(|earlier| ticked.contains(&earlier.id));
            if copy.can_be_recovered() && !newer.any(|earlier| is_of_same_file(earlier, copy)) {
                ticked.insert(copy.id);
            }
        }
        let solution = copies.iter().filter(|copy| copy.can_be_recovered()).find_map(|copy| copy.document.as_ref()?.solution.clone());
        let mut selection = ListSelection::default();
        let first = copies.first().map(|copy| copy.id);
        let rows = RecoveryRows { copies: copies.into(), ticked: Arc::new(ticked) };
        if let Some(key) = first {
            drop(selection.select(&rows, key, SelectionChange::Only));
        }
        Self { rows, selection, solution: solution.filter(|_| !has_solution).map(|path| OfferedSolution { path, is_ticked: true }) }
    }

    /// Turns the tick of the copy `id` around. Ticking one takes the tick of the other copies of its file away.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be ticked.
    pub(crate) fn toggle(&mut self, id: LeftCopyId) -> Result<(), String> {
        let copy = self.rows.copy(id).ok_or("There is no such copy.")?.clone();
        if !copy.can_be_recovered() {
            return Err(format!("{} cannot be recovered: the copy is {}.", copy.name(), copy.remark.text()));
        }
        let ticked = Arc::make_mut(&mut self.rows.ticked);
        if !ticked.remove(&id) {
            for other in self.rows.copies.iter().filter(|other| is_of_same_file(other, &copy)) {
                ticked.remove(&other.id);
            }
            ticked.insert(id);
        }
        Ok(())
    }

    /// Selects the row of the copy `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such copy.
    pub(crate) fn select(&mut self, id: LeftCopyId) -> Result<(), String> {
        self.rows.copy(id).ok_or("There is no such copy.")?;
        drop(self.selection.select(&self.rows, id, SelectionChange::Only));
        Ok(())
    }
}

impl RecoveryRows {
    /// Returns the copies, the newest first.
    pub(crate) fn copies(&self) -> &[OfferedCopy] {
        &self.copies
    }

    /// Returns whether the copy `id` is ticked.
    pub(crate) fn is_ticked(&self, id: LeftCopyId) -> bool {
        self.ticked.contains(&id)
    }

    /// Returns the copy `id`.
    fn copy(&self, id: LeftCopyId) -> Option<&OfferedCopy> {
        self.copies.iter().find(|copy| copy.id == id)
    }
}

impl ListRows for RecoveryRows {
    type Key = LeftCopyId;

    fn row_count(&self) -> usize {
        self.copies.len()
    }

    fn key_at(&self, position: usize) -> Option<LeftCopyId> {
        self.copies.get(position).map(|copy| copy.id)
    }

    fn position(&self, key: LeftCopyId) -> Option<usize> {
        self.copies.iter().position(|copy| copy.id == key)
    }
}

/// Returns whether `one` and `other` are copies of the same file. Documents that were never saved have none.
fn is_of_same_file(one: &OfferedCopy, other: &OfferedCopy) -> bool {
    one.destination.is_some() && one.destination == other.destination
}

#[cfg(test)]
#[path = "../tests/unit/recovery_choice.rs"]
mod tests;
