//! The [`ChangeTurns`] type.

use std::collections::VecDeque;

use async_channel::{Receiver, Sender};
use rustide_user_interface::{PackageRestoreEnd, PackageTurn};

/// Which change of packages has its turn in the open solution, and those that wait for theirs, in the order in which they came (NUGET-058).
#[derive(Debug, Default)]
pub(crate) struct ChangeTurns {
    /// The number of the last turn.
    last_number: u64,
    /// The number of the turn that runs, if one does.
    current: Option<u64>,
    /// Those that wait.
    waiting: VecDeque<Sender<PackageTurn>>,
    /// Who hears how the restore within the turn ends, while one runs.
    restore: Option<Sender<PackageRestoreEnd>>,
}

impl ChangeTurns {
    /// Returns whether a change has its turn.
    pub(crate) const fn is_taken(&self) -> bool {
        self.current.is_some()
    }

    /// Adds a change to those that wait, and returns what gives it its turn.
    pub(crate) fn wait(&mut self) -> Receiver<PackageTurn> {
        let (sender, turn) = async_channel::bounded(1);
        self.waiting.push_back(sender);
        turn
    }

    /// Gives the turn to the first that still waits, and returns its number with what closes when it is dropped. It is `None` when nobody waits.
    pub(crate) fn give(&mut self) -> Option<(u64, Receiver<()>)> {
        while let Some(next) = self.waiting.pop_front() {
            let (turn, released) = PackageTurn::new();
            if next.try_send(turn).is_ok() {
                self.last_number = self.last_number.saturating_add(1);
                self.current = Some(self.last_number);
                return Some((self.last_number, released));
            }
        }
        None
    }

    /// Ends the turn `number`, and returns whether it was running still.
    pub(crate) fn end(&mut self, number: u64) -> bool {
        let is_current = self.current == Some(number);
        if is_current {
            self.current = None;
            self.restore = None;
        }
        is_current
    }

    /// Ends the turn that runs and lets nobody wait any more, because the solution was closed.
    pub(crate) fn close(&mut self) {
        self.current = None;
        self.waiting.clear();
        self.restore = None;
    }

    /// Returns what tells how the restore ends that was just started within the turn.
    pub(crate) fn wait_for_restore(&mut self) -> Receiver<PackageRestoreEnd> {
        let (sender, end) = async_channel::bounded(1);
        self.restore = Some(sender);
        end
    }

    /// Tells whoever waits for the restore within the turn that it ended as `end` says. Without anybody it is not asked.
    pub(crate) fn tell_restore_end(&mut self, end: impl FnOnce() -> PackageRestoreEnd) {
        if let Some(waiter) = self.restore.take()
            && waiter.try_send(end()).is_err()
        {
            tracing::debug!("a restore ended for a change of packages that nobody follows any more");
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/change_turns.rs"]
mod tests;
