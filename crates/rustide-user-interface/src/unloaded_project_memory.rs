//! The [`UnloadedProjectMemory`] type.

use std::path::PathBuf;

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{RememberedUnloadedProjects, SolutionStateFolder};

/// Reads and writes which projects of a solution are unloaded (SECTX-055, SOLSTATE-014). One task in the background does everything, in the order it is told
/// to, so that whoever opens a solution again right after closing it reads what was just written.
#[derive(Debug)]
pub(crate) struct UnloadedProjectMemory {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<MemoryOrder>,
}

/// What the task is told to do.
#[derive(Debug)]
enum MemoryOrder {
    /// Read what is remembered in this folder.
    Read(SolutionStateFolder, Sender<Vec<PathBuf>>),
    /// Remember this in this folder.
    Write(SolutionStateFolder, RememberedUnloadedProjects),
    /// Say when everything before this is done.
    Tell(Sender<()>),
}

impl UnloadedProjectMemory {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives the files of the projects that are remembered in `folder` as unloaded.
    pub(crate) fn read(&self, folder: SolutionStateFolder) -> Receiver<Vec<PathBuf>> {
        let (answer, answered) = async_channel::bounded(1);
        self.order(MemoryOrder::Read(folder, answer));
        answered
    }

    /// Remembers in `folder` that the projects whose files are `projects` are unloaded, and no others.
    pub(crate) fn write(&self, folder: SolutionStateFolder, projects: Vec<PathBuf>) {
        self.order(MemoryOrder::Write(folder, RememberedUnloadedProjects { projects }));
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
            tracing::warn!(%error, "it is not remembered any more which projects are unloaded");
        }
    }
}

/// Does what is `ordered`, one after the other. Of several lists for one folder that wait, only the last one is written.
async fn follow_orders(ordered: Receiver<MemoryOrder>) {
    let mut next = ordered.recv().await.ok();
    while let Some(order) = next.take() {
        let following = ordered.try_recv().ok();
        let is_heard = match order {
            MemoryOrder::Read(folder, answer) => answer.try_send(RememberedUnloadedProjects::read(&folder).unwrap_or_default().projects).is_ok(),
            MemoryOrder::Write(folder, unloaded) => {
                let is_replaced = matches!(&following, Some(MemoryOrder::Write(other, _)) if other.path() == folder.path());
                // When it cannot be written, nothing is remembered, and the log says so (SOLSTATE-007).
                if !is_replaced && let Err(error) = unloaded.write(&folder) {
                    tracing::warn!(%error, "it is not remembered which projects are unloaded");
                }
                true
            }
            MemoryOrder::Tell(done) => done.try_send(()).is_ok(),
        };
        if !is_heard {
            tracing::debug!("nobody waits any more for which projects are unloaded");
        }
        next = if following.is_some() { following } else { ordered.recv().await.ok() };
    }
}
