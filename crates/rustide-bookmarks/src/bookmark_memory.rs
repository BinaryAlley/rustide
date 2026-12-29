//! The [`BookmarkMemory`] type.

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{RememberedBookmarks, SolutionStateFolder};

/// Reads and writes the bookmarks of solutions (BOOKMARK-051). One task in the background does everything, in the order it is told to, so that whoever opens a
/// solution again right after closing it reads what was just written.
#[derive(Debug)]
pub(crate) struct BookmarkMemory {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<MemoryOrder>,
}

/// What the task is told to do.
#[derive(Debug)]
enum MemoryOrder {
    /// Read what is remembered in this folder.
    Read(SolutionStateFolder, Sender<RememberedBookmarks>),
    /// Remember this in this folder.
    Write(SolutionStateFolder, RememberedBookmarks),
    /// Remember these in this folder too, behind what is remembered.
    Add(SolutionStateFolder, RememberedBookmarks),
    /// Say when everything before this is done.
    Tell(Sender<()>),
}

impl BookmarkMemory {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives what is remembered in `folder`.
    pub(crate) fn read(&self, folder: SolutionStateFolder) -> Receiver<RememberedBookmarks> {
        let (answer, answered) = async_channel::bounded(1);
        self.order(MemoryOrder::Read(folder, answer));
        answered
    }

    /// Remembers `bookmarks` in `folder`, in place of what was remembered.
    pub(crate) fn write(&self, folder: SolutionStateFolder, bookmarks: RememberedBookmarks) {
        self.order(MemoryOrder::Write(folder, bookmarks));
    }

    /// Remembers `bookmarks` in `folder` behind what is remembered there, for somebody who has not read that.
    pub(crate) fn add(&self, folder: SolutionStateFolder, bookmarks: RememberedBookmarks) {
        self.order(MemoryOrder::Add(folder, bookmarks));
    }

    /// Returns what tells when everything so far was done.
    pub(crate) fn finish(&self) -> Receiver<()> {
        let (done, finished) = async_channel::bounded(1);
        self.order(MemoryOrder::Tell(done));
        finished
    }

    /// Gives `order` to the task.
    fn order(&self, order: MemoryOrder) {
        if let Err(error) = self.orders.try_send(order) {
            tracing::warn!(%error, "the bookmarks of solutions are not remembered any more");
        }
    }
}

/// Does what is `ordered`, one after the other. Of several lists for one folder that wait, only the last one is written.
async fn follow_orders(ordered: Receiver<MemoryOrder>) {
    let mut next = ordered.recv().await.ok();
    while let Some(order) = next.take() {
        let following = ordered.try_recv().ok();
        let is_heard = match order {
            MemoryOrder::Read(folder, answer) => answer.try_send(RememberedBookmarks::read(&folder).unwrap_or_default()).is_ok(),
            MemoryOrder::Write(folder, bookmarks) => {
                let is_replaced = matches!(&following, Some(MemoryOrder::Write(other, _)) if other.path() == folder.path());
                if !is_replaced {
                    write(&folder, &bookmarks);
                }
                true
            }
            MemoryOrder::Add(folder, added) => {
                let mut bookmarks = RememberedBookmarks::read(&folder).unwrap_or_default();
                bookmarks.append(added);
                write(&folder, &bookmarks);
                true
            }
            MemoryOrder::Tell(done) => done.try_send(()).is_ok(),
        };
        if !is_heard {
            tracing::debug!("nobody waits any more for what the bookmarks were");
        }
        next = if following.is_some() { following } else { ordered.recv().await.ok() };
    }
}

/// Writes `bookmarks` into `folder`. When that fails, nothing is remembered, and the log says so (SOLSTATE-007).
fn write(folder: &SolutionStateFolder, bookmarks: &RememberedBookmarks) {
    if let Err(error) = bookmarks.write(folder) {
        tracing::warn!(%error, "the bookmarks are not remembered");
    }
}
