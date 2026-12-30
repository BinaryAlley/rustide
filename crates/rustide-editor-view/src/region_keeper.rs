//! The [`RegionKeeper`] type.

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{RememberedRegions, SolutionStateFolder};

/// Reads and writes which `#region` blocks the user has expanded in the files of solutions (SOLSTATE-019). One task in the background does everything, in the
/// order it is told to, so that whoever opens a solution again right after closing it reads what was just written.
#[derive(Debug)]
pub(crate) struct RegionKeeper {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<KeeperOrder>,
}

/// What the task is told to do.
#[derive(Debug)]
enum KeeperOrder {
    /// Read what is remembered in this folder.
    Read(SolutionStateFolder, Sender<RememberedRegions>),
    /// Remember this in this folder.
    Write(SolutionStateFolder, RememberedRegions),
    /// Say when everything before this is done.
    Tell(Sender<()>),
}

impl RegionKeeper {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives what is remembered in `folder`.
    pub(crate) fn read(&self, folder: SolutionStateFolder) -> Receiver<RememberedRegions> {
        let (answer, answered) = async_channel::bounded(1);
        self.order(KeeperOrder::Read(folder, answer));
        answered
    }

    /// Remembers `regions` in `folder`, in place of what was remembered.
    pub(crate) fn write(&self, folder: SolutionStateFolder, regions: RememberedRegions) {
        self.order(KeeperOrder::Write(folder, regions));
    }

    /// Returns what tells when everything so far was done.
    pub(crate) fn finish(&self) -> Receiver<()> {
        let (done, finished) = async_channel::bounded(1);
        self.order(KeeperOrder::Tell(done));
        finished
    }

    /// Gives `order` to the task.
    fn order(&self, order: KeeperOrder) {
        if let Err(error) = self.orders.try_send(order) {
            tracing::warn!(%error, "it is not remembered any more which regions are expanded");
        }
    }
}

/// Does what is `ordered`, one after the other. Of several states for one folder that wait, only the last one is written.
async fn follow_orders(ordered: Receiver<KeeperOrder>) {
    let mut next = ordered.recv().await.ok();
    while let Some(order) = next.take() {
        let following = ordered.try_recv().ok();
        let is_heard = match order {
            KeeperOrder::Read(folder, answer) => answer.try_send(RememberedRegions::read(&folder).unwrap_or_default()).is_ok(),
            KeeperOrder::Write(folder, regions) => {
                let is_replaced = matches!(&following, Some(KeeperOrder::Write(other, _)) if other.path() == folder.path());
                // When it cannot be written, nothing is remembered, and the log says so (SOLSTATE-007).
                if !is_replaced && let Err(error) = regions.write(&folder) {
                    tracing::warn!(%error, "it is not remembered which regions are expanded");
                }
                true
            }
            KeeperOrder::Tell(done) => done.try_send(()).is_ok(),
        };
        if !is_heard {
            tracing::debug!("nobody waits any more for which regions are expanded");
        }
        next = if following.is_some() { following } else { ordered.recv().await.ok() };
    }
}
