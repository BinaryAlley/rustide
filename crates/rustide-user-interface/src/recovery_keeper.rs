//! The [`RecoveryKeeper`] type.

use std::{collections::HashMap, time::SystemTime};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, EntityId, Task};
use rustide_workspace::{CopiedDocument, CopyId, CopyOutcome, RecoveryError, RecoveryStore};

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
}

impl RecoveryKeeper {
    /// Starts the task, which keeps the copies in `store`.
    pub(crate) fn new(store: RecoveryStore, app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        let copies = KeptCopies { store, ids: HashMap::new() };
        Self { _task: app.background_spawn(follow_orders(copies, ordered)), orders }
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

    /// Removes the copy of the document in `view`, if there is one.
    pub(crate) fn remove(&self, view: EntityId) {
        drop(self.ask(move |copies| {
            if let Some(id) = copies.ids.remove(&view)
                && let Err(error) = copies.store.remove(id)
            {
                tracing::warn!(%error, "a copy of changes that are saved or given up could not be removed");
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

    /// Removes all copies of this Rustide.
    ///
    /// # Errors
    ///
    /// Returns the error of [`RecoveryStore::remove_all`].
    pub(crate) fn remove_all(&mut self) -> Result<(), RecoveryError> {
        self.ids.clear();
        self.store.remove_all()
    }
}

/// Does what is `ordered` with `copies`, one after the other.
async fn follow_orders(mut copies: KeptCopies, ordered: Receiver<KeeperOrder>) {
    while let Ok(order) = ordered.recv().await {
        order(&mut copies);
    }
}
