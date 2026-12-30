//! The [`WindowMemory`] type.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{RememberedWindowPlace, SolutionStateFolder};

use crate::remembered_window::{PlaceReader, PlaceWriter, ReadPlace};

/// Reads and writes what windows showed with solutions. One task in the background does everything, in the order it is told to, so that whoever opens a
/// solution again right after closing it reads what was just written.
#[derive(Debug)]
pub(crate) struct WindowMemory {
    /// What reads and writes. It comes before `orders`, so that it is dropped before the channel closes.
    _task: Task<()>,
    /// Where it is told what to do.
    orders: Sender<WindowOrder>,
}

/// What the task is told to do.
enum WindowOrder {
    /// Read what is remembered in this folder of the windows with these names.
    Read(SolutionStateFolder, Vec<(&'static str, PlaceReader)>, oneshot::Sender<ReadPlaces>),
    /// Remember in this folder what the windows with these names show.
    Write(SolutionStateFolder, Vec<(&'static str, PlaceWriter)>, WritingOccasion),
    /// Say when everything before this is done.
    Tell(oneshot::Sender<()>),
}

/// When something is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WritingOccasion {
    /// While the solution is open. What was written last is not written again.
    Change,
    /// When the solution closes or Rustide exits. It is written in any case, because the user may have deleted the folder.
    End,
}

/// What was read of each window, by its name.
pub(crate) type ReadPlaces = HashMap<&'static str, ReadPlace>;

impl WindowMemory {
    /// Starts the task.
    pub(crate) fn new(app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        Self { _task: app.background_spawn(follow_orders(ordered)), orders }
    }

    /// Returns what gives what is remembered in `folder` of `windows`, each with what reads its place.
    pub(crate) fn read(&self, folder: SolutionStateFolder, windows: Vec<(&'static str, PlaceReader)>) -> oneshot::Receiver<ReadPlaces> {
        let (answer, answered) = oneshot::channel();
        self.order(WindowOrder::Read(folder, windows, answer));
        answered
    }

    /// Remembers in `folder` what `windows` show, in place of what was remembered of them.
    pub(crate) fn write(&self, folder: SolutionStateFolder, windows: Vec<(&'static str, PlaceWriter)>, occasion: WritingOccasion) {
        self.order(WindowOrder::Write(folder, windows, occasion));
    }

    /// Returns what ends when everything so far was done.
    pub(crate) fn finish(&self) -> oneshot::Receiver<()> {
        let (done, finished) = oneshot::channel();
        self.order(WindowOrder::Tell(done));
        finished
    }

    /// Gives `order` to the task.
    fn order(&self, order: WindowOrder) {
        if self.orders.try_send(order).is_err() {
            tracing::warn!("what the windows show is not remembered any more");
        }
    }
}

/// Does what is `ordered`, one after the other.
async fn follow_orders(ordered: Receiver<WindowOrder>) {
    // What was written last of each window, as a hash, because a tree can have megabytes.
    let mut written = HashMap::new();
    while let Ok(order) = ordered.recv().await {
        let is_heard = match order {
            WindowOrder::Read(folder, windows, answer) => {
                written.clear();
                answer.send(read_places(&folder, windows)).is_ok()
            }
            WindowOrder::Write(folder, windows, occasion) => {
                for (window, place) in windows {
                    write_place(&folder, (window, place), occasion, &mut written);
                }
                true
            }
            WindowOrder::Tell(done) => done.send(()).is_ok(),
        };
        if !is_heard {
            tracing::debug!("nobody waits any more for what the windows showed");
        }
    }
}

/// Returns what is remembered in `folder` of `windows`.
fn read_places(folder: &SolutionStateFolder, windows: Vec<(&'static str, PlaceReader)>) -> ReadPlaces {
    let solution_path = folder.solution_path();
    let read = |(window, reader): (&'static str, PlaceReader)| {
        let value = RememberedWindowPlace::read(folder, window).value?;
        Some((window, reader(&value, &solution_path)))
    };
    windows.into_iter().filter_map(read).collect()
}

/// Remembers in `folder` what a window shows, unless that is what was `written` last and the `occasion` does not ask for it.
fn write_place(
    folder: &SolutionStateFolder,
    (window, place): (&'static str, PlaceWriter),
    occasion: WritingOccasion,
    written: &mut HashMap<&'static str, u64>,
) {
    let place = RememberedWindowPlace { value: place(&folder.solution_path()) };
    let mut hasher = DefaultHasher::new();
    place.value.as_ref().map(ToString::to_string).hash(&mut hasher);
    let hash = hasher.finish();
    if occasion == WritingOccasion::Change && written.get(window) == Some(&hash) {
        return;
    }
    match place.write(folder, window) {
        Ok(()) => {
            written.insert(window, hash);
        }
        Err(error) => tracing::warn!(%error, window, "what a window shows is not remembered"),
    }
}
