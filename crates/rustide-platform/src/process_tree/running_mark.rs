//! The [`RunningMark`] type.

use std::collections::BTreeSet;

use parking_lot::Mutex;

/// The numbers of the programs of all trees that there are.
static RUNNING: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

/// Lists a program among those that Rustide runs in the background, for as long as it lives.
#[derive(Debug)]
pub(super) struct RunningMark(u32);

impl RunningMark {
    /// Lists the program with the number `id`.
    pub(super) fn new(id: u32) -> Self {
        RUNNING.lock().insert(id);
        Self(id)
    }

    /// Returns the number of the program.
    pub(super) const fn id(&self) -> u32 {
        self.0
    }

    /// Returns the numbers of all programs that are listed.
    pub(super) fn all() -> Vec<u32> {
        RUNNING.lock().iter().copied().collect()
    }
}

impl Drop for RunningMark {
    fn drop(&mut self) {
        RUNNING.lock().remove(&self.0);
    }
}
