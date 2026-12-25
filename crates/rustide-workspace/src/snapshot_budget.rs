//! The [`SnapshotBudget`], [`SnapshotReservation`] and [`WorkSlot`] types.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};

use crate::MemorySnapshotError;

/// What all memory sessions together may keep and do: so many objects and references (MEMPROF-124), and one snapshot at a time (MEMPROF-039).
#[derive(Debug)]
pub(crate) struct SnapshotBudget {
    /// How many objects all snapshots have at most.
    maximum_objects: u64,
    /// How many references all snapshots have at most.
    maximum_references: u64,
    /// What is taken of it.
    used: Mutex<UsedBudget>,
    /// Wakes whoever waits until nobody works on a snapshot any more.
    idle: Condvar,
}

/// What is taken of a [`SnapshotBudget`].
#[derive(Debug, Default)]
struct UsedBudget {
    /// How many objects the kept snapshots have.
    objects: u64,
    /// How many references they have.
    references: u64,
    /// Whether a snapshot is being worked on.
    is_working: bool,
}

impl SnapshotBudget {
    /// Creates a budget of which nothing is taken.
    pub(crate) fn new(maximum_objects: u64, maximum_references: u64) -> Self {
        Self { maximum_objects, maximum_references, used: Mutex::default(), idle: Condvar::new() }
    }

    /// Returns whether a snapshot is being worked on.
    pub(crate) fn is_working(&self) -> bool {
        self.used.lock().is_working
    }

    /// Waits until nobody works on a snapshot, but not longer than `limit`, and returns whether that is so.
    pub(crate) fn wait_until_idle(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut used = self.used.lock();
        while used.is_working {
            if self.idle.wait_until(&mut used, deadline).timed_out() {
                return !used.is_working;
            }
        }
        true
    }

    /// Takes the right to work on a snapshot, or returns `None` when somebody has it.
    pub(crate) fn begin_work(self: &Arc<Self>) -> Option<WorkSlot> {
        let mut used = self.used.lock();
        if used.is_working {
            return None;
        }
        used.is_working = true;
        Some(WorkSlot(Arc::clone(self)))
    }

    /// Takes the room for a snapshot with `objects` objects and `references` references.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySnapshotError::TooManyTogether`] when all snapshots would have too many then.
    pub(crate) fn reserve(self: &Arc<Self>, objects: u64, references: u64) -> Result<SnapshotReservation, MemorySnapshotError> {
        let mut used = self.used.lock();
        let (all_objects, all_references) = (used.objects.saturating_add(objects), used.references.saturating_add(references));
        if all_objects > self.maximum_objects || all_references > self.maximum_references {
            return Err(MemorySnapshotError::TooManyTogether { maximum_objects: self.maximum_objects, maximum_references: self.maximum_references });
        }
        (used.objects, used.references) = (all_objects, all_references);
        Ok(SnapshotReservation { budget: Arc::clone(self), objects, references })
    }
}

/// The room that a kept snapshot takes of a [`SnapshotBudget`]. Dropping it gives the room back.
#[derive(Debug)]
#[must_use]
pub(crate) struct SnapshotReservation {
    /// The budget.
    budget: Arc<SnapshotBudget>,
    /// How many objects the snapshot has.
    objects: u64,
    /// How many references it has.
    references: u64,
}

impl Drop for SnapshotReservation {
    fn drop(&mut self) {
        let mut used = self.budget.used.lock();
        used.objects = used.objects.saturating_sub(self.objects);
        used.references = used.references.saturating_sub(self.references);
    }
}

/// The right to work on a snapshot, which one thread has at a time. Dropping it gives the right back.
#[derive(Debug)]
#[must_use]
pub(crate) struct WorkSlot(Arc<SnapshotBudget>);

impl Drop for WorkSlot {
    fn drop(&mut self) {
        self.0.used.lock().is_working = false;
        self.0.idle.notify_all();
    }
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_budget.rs"]
mod tests;
