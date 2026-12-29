//! [`FakeTurns`]: the feature that restores packages, as the tests play it.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
};

use async_channel::{Receiver, Sender};
use gpui::{App, Task};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{PackageRestoreEnd, PackageTurn, PackageTurns};

/// Gives everybody a turn at once and restores nothing. A restore ends as the test has said before, or else when it says so.
#[derive(Debug, Default)]
pub(crate) struct FakeTurns {
    /// Why packages cannot be restored at all, if so.
    pub(crate) refusal: RefCell<Option<String>>,
    /// Whether the packages are out of date.
    pub(crate) needs_restore: Cell<bool>,
    /// Whether nobody gets a turn.
    pub(crate) is_busy: Cell<bool>,
    /// How the next restores end.
    pub(crate) ends: RefCell<VecDeque<PackageRestoreEnd>>,
    /// Who has restored, in this order.
    pub(crate) restored_for: RefCell<Vec<CommandOrigin>>,
    /// The restore that runs until the test ends it.
    running: RefCell<Option<Sender<PackageRestoreEnd>>>,
    /// Those that wait for a turn while nobody gets one.
    waiting: RefCell<Vec<Sender<PackageTurn>>>,
    /// Close when the turns that were given are over.
    released: RefCell<Vec<Receiver<()>>>,
}

impl FakeTurns {
    /// Returns whether a restore runs until the test ends it.
    pub(crate) fn is_restoring(&self) -> bool {
        self.running.borrow().is_some()
    }

    /// Ends the restore that runs.
    pub(crate) fn end_restore(&self, end: PackageRestoreEnd) {
        if let Some(running) = self.running.take() {
            // Nobody listens any more when the change was given up.
            let _is_unheard: bool = running.try_send(end).is_err();
        }
    }

    /// Returns whether every turn that was given is over.
    pub(crate) fn is_released(&self) -> bool {
        self.released.borrow().iter().all(Receiver::is_closed)
    }
}

impl PackageTurns for FakeTurns {
    fn check(&self, _app: &App) -> Result<(), String> {
        self.refusal.borrow().clone().map_or(Ok(()), Err)
    }

    fn take_turn(&self, _app: &mut App) -> Receiver<PackageTurn> {
        let (sender, receiver) = async_channel::bounded(1);
        if self.is_busy.get() {
            self.waiting.borrow_mut().push(sender);
            return receiver;
        }
        let (turn, released) = PackageTurn::new();
        self.released.borrow_mut().push(released);
        let _is_unheard: bool = sender.try_send(turn).is_err();
        receiver
    }

    fn needs_restore(&self, _app: &mut App) -> Task<bool> {
        Task::ready(self.needs_restore.get())
    }

    fn restore(&self, origin: CommandOrigin, _app: &mut App) -> Result<Receiver<PackageRestoreEnd>, String> {
        self.restored_for.borrow_mut().push(origin);
        let (sender, receiver) = async_channel::bounded(1);
        match self.ends.borrow_mut().pop_front() {
            Some(end) => {
                let _is_unheard: bool = sender.try_send(end).is_err();
            }
            None => {
                self.running.replace(Some(sender));
            }
        }
        Ok(receiver)
    }

    fn cancel_restore(&self, _app: &mut App) {
        self.end_restore(PackageRestoreEnd::Cancelled);
    }
}
