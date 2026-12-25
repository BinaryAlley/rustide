//! The [`RecoveryKeeper`] type.

use std::{
    collections::HashMap,
    mem,
    time::{Duration, SystemTime},
};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, BackgroundExecutor, EntityId, FutureExt as _, Task};
use rustide_workspace::{CopiedDocument, CopyDiskState, CopyId, CopyOutcome, LeftCopies, LeftCopy, LeftCopyId, RecoveryError, RecoveryStore};

use crate::offered_copy::OfferedCopy;

/// How long it takes until a copy that could not be removed is tried again (RECOVER-006).
const REMOVAL_PAUSE: Duration = Duration::from_secs(10);

/// Something to do with the copies.
type KeeperOrder = Box<dyn FnOnce(&mut KeptCopies) + Send>;

/// Reads and writes the copies of unsaved changes. One task in the background does everything, in the order it is told to, so that a copy is never written
/// after its document was saved, and the user interface never waits for the disk (RECOVER-004).
///
/// Dropping it leaves the copies behind, as a crash does.
#[derive(Debug)]
pub(crate) struct RecoveryKeeper {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<KeeperOrder>,
}

/// The copies as the background task has them.
#[derive(Debug)]
pub(crate) struct KeptCopies {
    /// The copies of this Rustide.
    pub(crate) store: RecoveryStore,
    /// Which copy belongs to the document in which view.
    ids: HashMap<EntityId, CopyId>,
    /// The copies that belong to no document any more and could not be removed yet.
    unremoved: Vec<CopyId>,
    /// The copies that others have left behind, while the user is asked about them or gets them back. Nobody else offers them meanwhile (RECOVER-021).
    left: LeftCopies,
}

/// What there is of copies that others have left behind.
#[derive(Debug, Default)]
pub(crate) struct FoundCopies {
    /// The copies.
    pub(crate) copies: Vec<OfferedCopy>,
    /// Whether another Rustide seemed to run, which can also be one that has just crashed (RECOVER-022).
    pub(crate) is_another_running: bool,
}

impl RecoveryKeeper {
    /// Starts the task, which keeps the copies in `store`.
    pub(crate) fn new(store: RecoveryStore, app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        let copies = KeptCopies { store, ids: HashMap::new(), unremoved: Vec::new(), left: LeftCopies::default() };
        Self { _task: app.background_spawn(follow_orders(copies, ordered, app.background_executor().clone())), orders }
    }

    /// Lets the task do `work` when everything before it is done, and returns what gives its result.
    pub(crate) fn ask<T: Send + 'static>(&self, work: impl FnOnce(&mut KeptCopies) -> T + Send + 'static) -> oneshot::Receiver<T> {
        let (answer, answered) = oneshot::channel();
        let order: KeeperOrder = Box::new(move |copies| {
            if answer.send(work(copies)).is_err() {
                tracing::debug!("nobody waits any more for what came of an order about copies of unsaved changes");
            }
        });
        if self.orders.try_send(order).is_err() {
            tracing::warn!("copies of unsaved changes are not kept any more");
        }
        answered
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
    pub(crate) fn write(&mut self, view: EntityId, document: &CopiedDocument, text: &str) -> Result<CopyOutcome, RecoveryError> {
        let id = *self.ids.entry(view).or_insert_with(|| self.store.open_copy());
        self.store.write(id, document, text, SystemTime::now())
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

    /// Looks for the copies that others have left behind and holds them until [`Self::release_left`]. Those go that the user decided against more than `days`
    /// days ago (RECOVER-050), and those whose file holds their text already (RECOVER-033).
    ///
    /// # Errors
    ///
    /// Returns the error of [`RecoveryStore::find_left`].
    pub(crate) fn find_left(&mut self, days: u16) -> Result<FoundCopies, RecoveryError> {
        // What is held already would count as held by somebody else.
        self.release_left();
        self.left = self.store.find_left()?;
        self.left.remove_expired(SystemTime::now(), days.into());
        Ok(FoundCopies { copies: self.list_left(), is_another_running: self.left.is_another_running() })
    }

    /// Returns the copies that are held, with how their files are now.
    pub(crate) fn list_left(&mut self) -> Vec<OfferedCopy> {
        let ids: Vec<LeftCopyId> = self.left.copies().iter().map(LeftCopy::id).collect();
        for id in ids {
            if matches!(self.left.disk_state(id), Ok(Some(CopyDiskState::SameAsCopy))) {
                self.remove_left(id);
            }
        }
        self.left.copies().iter().map(|copy| OfferedCopy::of(copy, self.left.disk_state(copy.id()).ok().flatten())).collect()
    }

    /// Returns the text of the copy `id` that is held, and how its file is now.
    ///
    /// # Errors
    ///
    /// Returns the error of [`LeftCopies::disk_state`].
    pub(crate) fn read_left(&self, id: LeftCopyId) -> Result<(String, Option<CopyDiskState>), RecoveryError> {
        Ok((self.left.text(id)?, self.left.disk_state(id)?))
    }

    /// Keeps the copy `id` that is held for some days, since the user does not want it back now (RECOVER-043).
    pub(crate) fn decline_left(&mut self, id: LeftCopyId) {
        if let Err(error) = self.left.decline(id, SystemTime::now()) {
            tracing::warn!(%error, "a copy of unsaved changes is offered again, because nobody could write down that the user does not want it");
        }
    }

    /// Removes the copy `id` that is held.
    pub(crate) fn remove_left(&mut self, id: LeftCopyId) {
        if let Err(error) = self.left.remove(id) {
            tracing::warn!(%error, "a copy of unsaved changes that is of no use any more could not be removed");
        }
    }

    /// Lets others offer the copies that are held.
    pub(crate) fn release_left(&mut self) {
        self.left = LeftCopies::default();
    }
}

/// Does what is `ordered` with `copies`, one after the other. While there are copies that could not be removed, it tries again whenever `executor` says that a
/// while has passed, however many orders come meanwhile.
async fn follow_orders(mut copies: KeptCopies, ordered: Receiver<KeeperOrder>, executor: BackgroundExecutor) {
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
