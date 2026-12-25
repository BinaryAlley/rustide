//! The [`RecoveryKeeper`] type.

use std::{
    collections::HashMap,
    mem,
    time::{Duration, SystemTime},
};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, BackgroundExecutor, EntityId, FutureExt as _, Task};
use rustide_text::TextSnapshot;
use rustide_workspace::{CopiedDocument, CopyId, CopyOutcome, FileComparison, LeftCopies, LeftCopy, LeftCopyId, RecoveryError, RecoveryStore};

/// How long it takes until a copy that could not be removed is tried again (RECOVER-006).
const REMOVAL_PAUSE: Duration = Duration::from_secs(10);

/// Something to do with copies of the kind `C`.
type KeeperOrder<C> = Box<dyn FnOnce(&mut C) + Send>;

/// Reads and writes the copies of unsaved changes. One task in the background does everything with those of this Rustide, in the order it is told to, so that
/// a copy is never written after its document was saved, and the user interface never waits for the disk. Another task has those that were left behind, so that
/// what takes long with them keeps nothing from being copied (RECOVER-004).
///
/// Dropping it leaves the copies behind, as a crash does.
#[derive(Debug)]
pub(crate) struct RecoveryKeeper {
    /// What reads and writes. They come before the orders, so that they are dropped before the channels close.
    _tasks: [Task<()>; 2],
    /// Where it is told what to do with the copies of this Rustide.
    orders: Sender<KeeperOrder<KeptCopies>>,
    /// Where it is told what to do with those that were left behind.
    left_orders: Sender<KeeperOrder<HeldCopies>>,
}

/// The copies of this Rustide, as their background task has them.
#[derive(Debug)]
pub(crate) struct KeptCopies {
    /// The copies.
    pub(crate) store: RecoveryStore,
    /// Which copy belongs to the document in which view.
    ids: HashMap<EntityId, CopyId>,
    /// The copies that belong to no document any more and could not be removed yet.
    unremoved: Vec<CopyId>,
}

/// The copies that others have left behind, while the user is asked about them or gets them back, as their background task has them. Nobody else offers them
/// meanwhile (RECOVER-021).
#[derive(Debug, Default)]
pub(crate) struct HeldCopies {
    /// The copies.
    left: LeftCopies,
}

/// A copy that is held, with what its file is compared with, which is `None` when it has no file or cannot be read.
pub(crate) type ListedCopy = (LeftCopy, Option<FileComparison>);

impl RecoveryKeeper {
    /// Starts the tasks, which keep the copies in `store`.
    pub(crate) fn new(store: RecoveryStore, app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        let (left_orders, left_ordered) = async_channel::unbounded::<KeeperOrder<HeldCopies>>();
        let copies = KeptCopies { store, ids: HashMap::new(), unremoved: Vec::new() };
        let keeping = app.background_spawn(follow_orders(copies, ordered, app.background_executor().clone()));
        let holding = app.background_spawn(async move {
            let mut held = HeldCopies::default();
            while let Ok(order) = left_ordered.recv().await {
                order(&mut held);
            }
        });
        Self { _tasks: [keeping, holding], orders, left_orders }
    }

    /// Lets the task for the copies of this Rustide do `work` when everything before it is done, and returns what gives its result.
    pub(crate) fn ask<T: Send + 'static>(&self, work: impl FnOnce(&mut KeptCopies) -> T + Send + 'static) -> oneshot::Receiver<T> {
        order(&self.orders, work)
    }

    /// Does what [`Self::ask`] does with the copies that were left behind. `work` asks nothing of the files that they belong to.
    pub(crate) fn ask_left<T: Send + 'static>(&self, work: impl FnOnce(&mut HeldCopies) -> T + Send + 'static) -> oneshot::Receiver<T> {
        order(&self.left_orders, work)
    }

    /// Removes the copy of the document in `view`, if there is one, as soon as that is possible (RECOVER-006).
    pub(crate) fn remove(&self, view: EntityId) {
        drop(self.ask(move |copies| {
            if let Some(id) = copies.ids.remove(&view) {
                copies.unremoved.push(id);
                copies.remove_unneeded();
            }
        }));
    }
}

impl KeptCopies {
    /// Writes the copy of `document`, which is open in `view`, with its unsaved `text`.
    ///
    /// # Errors
    ///
    /// Returns the error of [`RecoveryStore::write`].
    pub(crate) fn write(&mut self, view: EntityId, document: &CopiedDocument, text: &TextSnapshot) -> Result<CopyOutcome, RecoveryError> {
        self.store.check_length(text.length().get())?;
        let id = *self.ids.entry(view).or_insert_with(|| self.store.open_copy());
        self.store.write(id, document, &text.to_text(), SystemTime::now())
    }

    /// Removes all copies of this Rustide. Those that cannot be removed now are tried again while this lives.
    ///
    /// # Errors
    ///
    /// Returns the error of [`RecoveryStore::remove_all`].
    pub(crate) fn remove_all(&mut self) -> Result<(), RecoveryError> {
        self.unremoved.extend(mem::take(&mut self.ids).into_values());
        let removed = self.store.remove_all();
        if removed.is_ok() {
            self.unremoved.clear();
        }
        removed
    }

    /// Removes the copies that belong to no document any more. What another program has open stays until the next time.
    fn remove_unneeded(&mut self) {
        let store = &mut self.store;
        self.unremoved.retain(|id| {
            let removed = store.remove(*id);
            if let Err(error) = &removed {
                tracing::warn!(%error, "a copy of changes that are saved or given up cannot be removed yet");
            }
            removed.is_err()
        });
    }
}

impl HeldCopies {
    /// Holds the copies that `find` finds until [`Self::release`]. Those go that the user decided against more than `days` days ago (RECOVER-050).
    ///
    /// # Errors
    ///
    /// Returns the error of `find`.
    pub(crate) fn find(&mut self, find: impl FnOnce() -> Result<LeftCopies, RecoveryError>, days: u16) -> Result<(), RecoveryError> {
        // What is held already would count as held by somebody else.
        self.release();
        self.left = find()?;
        self.left.remove_expired(SystemTime::now(), days.into());
        Ok(())
    }

    /// Returns whether another Rustide seemed to run when they were found, which can also be one that has just crashed (RECOVER-022).
    pub(crate) const fn is_another_running(&self) -> bool {
        self.left.is_another_running()
    }

    /// Returns the copies that are held.
    pub(crate) fn list(&mut self) -> Vec<ListedCopy> {
        self.left.copies().iter().map(|copy| (copy.clone(), self.left.read(copy.id()).ok().and_then(|(_, comparison)| comparison))).collect()
    }

    /// Returns the text of the copy `id`, with what its file is compared with.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeftCopies::read`].
    pub(crate) fn read(&self, id: LeftCopyId) -> Result<(String, Option<FileComparison>), RecoveryError> {
        self.left.read(id)
    }

    /// Keeps the copy `id` for some days, since the user does not want it back now (RECOVER-043).
    pub(crate) fn decline(&mut self, id: LeftCopyId) {
        if let Err(error) = self.left.decline(id, SystemTime::now()) {
            tracing::warn!(%error, "a copy of unsaved changes is offered again, because nobody could write down that the user does not want it");
        }
    }

    /// Removes the copy `id`.
    pub(crate) fn remove(&mut self, id: LeftCopyId) {
        if let Err(error) = self.left.remove(id) {
            tracing::warn!(%error, "a copy of unsaved changes that is of no use any more could not be removed");
        }
    }

    /// Lets others offer the copies.
    pub(crate) fn release(&mut self) {
        self.left = LeftCopies::default();
    }
}

/// Puts `work` behind everything else in `orders`, and returns what gives its result.
fn order<C: 'static, T: Send + 'static>(orders: &Sender<KeeperOrder<C>>, work: impl FnOnce(&mut C) -> T + Send + 'static) -> oneshot::Receiver<T> {
    let (answer, answered) = oneshot::channel();
    let order: KeeperOrder<C> = Box::new(move |copies| {
        if answer.send(work(copies)).is_err() {
            tracing::debug!("nobody waits any more for what came of an order about copies of unsaved changes");
        }
    });
    if orders.try_send(order).is_err() {
        tracing::warn!("copies of unsaved changes are not kept any more");
    }
    answered
}

/// Does what is `ordered` with `copies`, one after the other. While there are copies that could not be removed, it tries again whenever `executor` says that a
/// while has passed, however many orders come meanwhile.
async fn follow_orders(mut copies: KeptCopies, ordered: Receiver<KeeperOrder<KeptCopies>>, executor: BackgroundExecutor) {
    let mut next_removal = None;
    loop {
        let order = if copies.unremoved.is_empty() {
            next_removal = None;
            ordered.recv().await
        } else {
            let now = executor.now();
            let wait = next_removal.get_or_insert(now + REMOVAL_PAUSE).saturating_duration_since(now);
            let Ok(order) = ordered.recv().with_timeout(wait, &executor).await else {
                copies.remove_unneeded();
                next_removal = None;
                continue;
            };
            order
        };
        let Ok(order) = order else { return };
        order(&mut copies);
    }
}
