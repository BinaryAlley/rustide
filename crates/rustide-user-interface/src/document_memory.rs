//! The [`DocumentMemory`] type.

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{RememberedDocumentGroups, RememberedDocuments, RememberedTabs, SolutionStateFolder};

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

/// What is open with a solution.
#[derive(Debug, Default)]
pub(crate) struct OpenWork {
    /// The files.
    pub(crate) documents: RememberedDocuments,
    /// The tabs that are no files.
    pub(crate) tabs: RememberedTabs,
    /// The groups that they are in, when there are several (SOLSTATE-037).
    pub(crate) groups: RememberedDocumentGroups,
}

/// What the task is told to do.
#[derive(Debug)]
enum MemoryOrder {
    /// Read what is remembered in this folder and comes back for somebody with this access.
    Read(SolutionStateFolder, FileAccess, oneshot::Sender<OpenWork>),
    /// Remember this in this folder.
    Write(SolutionStateFolder, OpenWork),
    /// Say when everything before this is done.
    Tell(oneshot::Sender<()>),
}

impl DocumentMemory {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives what is remembered in `folder` and comes back for whoever opened the solution, who has `access`.
    pub(crate) fn read(&self, folder: SolutionStateFolder, access: FileAccess) -> oneshot::Receiver<OpenWork> {
        let (answer, answered) = oneshot::channel();
        self.order(MemoryOrder::Read(folder, access, answer));
        answered
    }

    /// Remembers `open` in `folder`, in place of what was remembered.
    pub(crate) fn write(&self, folder: SolutionStateFolder, open: OpenWork) {
        self.order(MemoryOrder::Write(folder, open));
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
            MemoryOrder::Read(folder, access, answer) => answer.send(work_for_opener(&folder, &access)).is_ok(),
            MemoryOrder::Write(folder, OpenWork { documents, tabs, groups }) => {
                if let Err(error) = documents.write(&folder).and_then(|()| tabs.write(&folder)).and_then(|()| groups.write(&folder)) {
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

/// Returns what is remembered in `folder` and comes back for whoever opened the solution, who has `access`. Tabs that are no files are opened for the person,
/// so an agent gets none of them (SOLSTATE-035).
fn work_for_opener(folder: &SolutionStateFolder, access: &FileAccess) -> OpenWork {
    let tabs = if access.is_unrestricted() { RememberedTabs::read(folder).unwrap_or_default() } else { RememberedTabs::default() };
    OpenWork { documents: documents_for_opener(folder, access), tabs, groups: RememberedDocumentGroups::read(folder).unwrap_or_default() }
}
