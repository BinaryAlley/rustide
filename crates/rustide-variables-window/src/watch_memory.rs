//! The [`WatchMemory`] type.

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{MOST_WATCHES, RememberedWatches, SolutionStateFolder};

/// Reads and writes the watches of solutions. One task in the background does everything, in the order it is told to, so that whoever opens a solution again
/// right after closing it reads what was just written.
#[derive(Debug)]
pub(crate) struct WatchMemory {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<MemoryOrder>,
}

/// What the task is told to do.
#[derive(Debug)]
enum MemoryOrder {
    /// Read what is remembered in this folder.
    Read(SolutionStateFolder, Sender<RememberedWatches>),
    /// Remember this in this folder.
    Write(SolutionStateFolder, RememberedWatches),
    /// Remember these in this folder too, behind what is remembered.
    Add(SolutionStateFolder, RememberedWatches),
    /// Say when everything before this is done.
    Tell(Sender<()>),
}

impl WatchMemory {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives what is remembered in `folder`.
    pub(crate) fn read(&self, folder: SolutionStateFolder) -> Receiver<RememberedWatches> {
        let (answer, answered) = async_channel::bounded(1);
        self.order(MemoryOrder::Read(folder, answer));
        answered
    }

    /// Remembers `watches` in `folder`, in place of what was remembered.
    pub(crate) fn write(&self, folder: SolutionStateFolder, watches: RememberedWatches) {
        self.order(MemoryOrder::Write(folder, watches));
    }

    /// Remembers `watches` in `folder` behind what is remembered there, for somebody who has not read that.
    pub(crate) fn add(&self, folder: SolutionStateFolder, watches: RememberedWatches) {
        self.order(MemoryOrder::Add(folder, watches));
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
            tracing::warn!(%error, "the watches of solutions are not remembered any more");
        }
    }
}

/// Does what is `ordered`, one after the other. Of several lists for one folder that wait, only the last one is written.
async fn follow_orders(ordered: Receiver<MemoryOrder>) {
    let mut next = ordered.recv().await.ok();
    while let Some(order) = next.take() {
        let following = ordered.try_recv().ok();
        let is_heard = match order {
            MemoryOrder::Read(folder, answer) => answer.try_send(RememberedWatches::read(&folder).unwrap_or_default()).is_ok(),
            MemoryOrder::Write(folder, watches) => {
                let is_replaced = matches!(&following, Some(MemoryOrder::Write(other, _)) if other.path() == folder.path());
                if !is_replaced && let Err(error) = watches.write(&folder) {
                    tracing::warn!(%error, "the watches are not remembered");
                }
                true
            }
            MemoryOrder::Add(folder, added) => {
                add_to(&folder, added);
                true
            }
            MemoryOrder::Tell(done) => done.try_send(()).is_ok(),
        };
        if !is_heard {
            tracing::debug!("nobody waits any more for what the watches were");
        }
        next = if following.is_some() { following } else { ordered.recv().await.ok() };
    }
}

/// Remembers `added` in `folder` behind what is remembered there.
fn add_to(folder: &SolutionStateFolder, added: RememberedWatches) {
    let mut watches = RememberedWatches::read(folder).unwrap_or_default();
    for (stored, more) in watches.windows.iter_mut().zip(added.windows) {
        let left_out = leave_room(stored, more.len());
        if left_out > 0 {
            tracing::warn!(left_out, "watches of a solution had no room beside those that were added");
        }
        stored.extend(more);
    }
    if let Err(error) = watches.write(folder) {
        tracing::warn!(%error, "the watches are not remembered");
    }
}

/// Takes the last of the `stored` expressions of a window away that have no room beside `added_count` others, and returns how many these are.
pub(crate) fn leave_room(stored: &mut Vec<String>, added_count: usize) -> usize {
    let room = MOST_WATCHES.saturating_sub(added_count);
    let left_out = stored.len().saturating_sub(room);
    stored.truncate(room);
    left_out
}
