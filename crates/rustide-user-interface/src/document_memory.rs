//! The [`DocumentMemory`] type.

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{RememberedDocuments, SolutionStateFolder};

use crate::{FileAccess, documents_for_opener::documents_for_opener};

/// Reads and writes which documents were open with solutions. One task in the background does everything, in the order it is told to, so that whoever opens a
/// solution again right after closing it reads what was just written.
#[derive(Debug)]
pub(crate) struct DocumentMemory {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<MemoryOrder>,
}

/// What the task is told to do.
#[derive(Debug)]
enum MemoryOrder {
    /// Read what is remembered in this folder and comes back for somebody with this access.
    Read(SolutionStateFolder, FileAccess, oneshot::Sender<RememberedDocuments>),
    /// Remember these documents in this folder.
    Write(SolutionStateFolder, RememberedDocuments),
    /// Say when everything before this is done.
    Tell(oneshot::Sender<()>),
}

impl DocumentMemory {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives those of the documents that are remembered in `folder` that come back for whoever opened the solution, who has `access`.
    pub(crate) fn read(&self, folder: SolutionStateFolder, access: FileAccess) -> oneshot::Receiver<RememberedDocuments> {
        let (answer, answered) = oneshot::channel();
        self.order(MemoryOrder::Read(folder, access, answer));
        answered
    }

    /// Remembers `documents` in `folder`, in place of what was remembered.
    pub(crate) fn write(&self, folder: SolutionStateFolder, documents: RememberedDocuments) {
        self.order(MemoryOrder::Write(folder, documents));
    }

    /// Returns what ends when everything so far was done.
    pub(crate) fn finish(&self) -> oneshot::Receiver<()> {
        let (done, finished) = oneshot::channel();
        self.order(MemoryOrder::Tell(done));
        finished
    }

    /// Gives `order` to the task.
    fn order(&self, order: MemoryOrder) {
        if let Err(error) = self.orders.try_send(order) {
            tracing::warn!(%error, "the documents of solutions are not remembered any more");
        }
    }
}

/// Does what is `ordered`, one after the other.
async fn follow_orders(ordered: Receiver<MemoryOrder>) {
    while let Ok(order) = ordered.recv().await {
        let is_heard = match order {
            MemoryOrder::Read(folder, access, answer) => answer.send(documents_for_opener(&folder, &access)).is_ok(),
            MemoryOrder::Write(folder, documents) => {
                if let Err(error) = documents.write(&folder) {
                    tracing::warn!(%error, "the open documents are not remembered");
                }
                true
            }
            MemoryOrder::Tell(done) => done.send(()).is_ok(),
        };
        if !is_heard {
            tracing::debug!("nobody waits any more for what the open documents were");
        }
    }
}
