//! The [`SharedErrorList`] type.

use std::{
    mem,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_platform::is_same_path;

use crate::{
    EarlierEntries, EntryPlace, EntrySources, ErrorList, ErrorListEntry, ErrorListEntryId, ErrorListSnapshot, LiveReport, SourcePosition,
    document_edit::DocumentEdit,
};

/// An [`ErrorList`] that several threads fill while the user interface thread reads it. Clones share the list.
///
/// There are two halves, each with its own lock. Sources add to the list itself, on threads of their own, and [`Self::publish`] puts a snapshot of it in front,
/// which takes as long as there are entries. The user interface thread only ever touches the front, where every lock is held for a few steps: it takes the
/// snapshot, and leaves there what it has to say, the edits of documents and the closing of the solution. A run that begins
/// and a snapshot that is made take these over first, all at once, so that many edits cost little more than one. An entry that a run adds in between has the
/// place it had when the run began, so it follows them later, with those before it.
#[derive(Debug, Clone)]
pub struct SharedErrorList {
    /// What the clones share.
    shared: Arc<SharedLists>,
}

/// What the clones of a [`SharedErrorList`] share. A thread that takes both locks takes `back` first.
#[derive(Debug)]
struct SharedLists {
    /// The list, for threads that may wait.
    back: Mutex<BackList>,
    /// What the user interface thread reads and writes.
    front: Mutex<FrontList>,
    /// Tells that the snapshot in front changed. It holds one signal, so further ones add nothing until that one is taken.
    signals: Sender<()>,
    /// Where that is heard.
    changes: Receiver<()>,
}

/// The list itself.
#[derive(Debug, Default)]
struct BackList {
    /// The entries.
    list: ErrorList,
    /// Whether the list differs from the snapshot in front.
    is_changed: bool,
}

/// What the user interface thread reads and writes.
#[derive(Debug, Default)]
struct FrontList {
    /// The entries as they were published last.
    snapshot: ErrorListSnapshot,
    /// What happened in the user interface that the snapshot does not show yet, in order.
    pending: Vec<PendingChange>,
    /// How many of `pending`, from the first on, the list knows already.
    taken_count: usize,
    /// Whether the list was emptied here and does not know it yet.
    is_cleared: bool,
}

/// Something that happened in the user interface and changes the list.
#[derive(Debug, Clone)]
enum PendingChange {
    /// The document at `path` was edited.
    Edit {
        /// The document.
        path: PathBuf,
        /// The edit.
        edit: DocumentEdit,
    },
    /// The document at this path was closed without saving.
    ForgetEdits(PathBuf),
    /// This is wrong in the open document at the path, or nothing is known of it any more because it was closed.
    Live(PathBuf, Option<LiveReport>),
    /// The entries of these sources are shown from now on.
    ShowSources(EntrySources),
    /// The list was emptied.
    Clear,
}

impl SharedErrorList {
    /// Creates an empty list.
    pub fn new() -> Self {
        let (signals, changes) = async_channel::bounded(1);
        Self { shared: Arc::new(SharedLists { back: Mutex::default(), front: Mutex::default(), signals, changes }) }
    }

    /// Begins a run of `source` with the number `number`, as [`ErrorList::begin_run`] does. Call it off the user interface thread.
    pub fn begin_run(&self, source: &'static str, number: u64) {
        self.begin(|list| list.begin_run(source, number));
    }

    /// Begins a run of `source` that is no build, as [`ErrorList::begin_run_without_number`] does. Call it off the user interface thread.
    pub fn begin_run_without_number(&self, source: &'static str) {
        self.begin(|list| list.begin_run_without_number(source));
    }

    /// Makes `begin` begin a run.
    fn begin(&self, begin: impl FnOnce(&mut ErrorList)) {
        let mut back = self.shared.back.lock();
        // The run reads the files with the edits made so far, so these come first.
        self.take_over(&mut back);
        begin(&mut back.list);
        back.is_changed = true;
    }

    /// Adds `entry`, which `source` found, as [`ErrorList::add`] does. Call it off the user interface thread.
    pub fn add(&self, source: &'static str, entry: ErrorListEntry) {
        self.change(source, |list| list.add(source, entry));
    }

    /// Ends the current run of `source` for the project whose file is `project`, as [`ErrorList::finish_project`] does. Call it off the user interface thread.
    pub fn finish_project(&self, source: &'static str, project: &Path, earlier: EarlierEntries) {
        self.change(source, |list| list.finish_project(source, project, earlier));
    }

    /// Ends the current run of `source` as a whole, as [`ErrorList::finish_run`] does. Call it off the user interface thread.
    pub fn finish_run(&self, source: &'static str) {
        self.change(source, ErrorList::finish_run);
    }

    /// Makes everything that happened so far readable. Call it off the user interface thread, because it goes over all entries.
    pub fn publish(&self) {
        let replaced = {
            let mut back = self.shared.back.lock();
            self.take_over(&mut back);
            self.put_in_front(&mut back)
        };
        self.signal();
        drop(replaced);
    }

    /// Makes the edits of documents and the emptying of the list readable, if there were any. Call it off the user interface thread, some time after
    /// [`Self::has_pending_changes`] became true.
    pub fn publish_pending_changes(&self) {
        let replaced = {
            let mut back = self.shared.back.lock();
            self.take_over(&mut back);
            if !back.is_changed {
                // No entry is in the documents that were edited, so the snapshot in front is right already.
                let mut front = self.shared.front.lock();
                front.forget_taken();
                return;
            }
            self.put_in_front(&mut back)
        };
        self.signal();
        drop(replaced);
    }

    /// Returns the entries as they were published last. It never waits for a source.
    pub fn snapshot(&self) -> ErrorListSnapshot {
        self.shared.front.lock().snapshot.clone()
    }

    /// Returns what receives a signal when other entries were published. Changes that come before a signal is taken add no further one.
    pub fn changes(&self) -> Receiver<()> {
        self.shared.changes.clone()
    }

    /// Returns whether there are edits, or an emptying of the list, that wait for [`Self::publish_pending_changes`] or for the next [`Self::publish`].
    pub fn has_pending_changes(&self) -> bool {
        !self.shared.front.lock().pending.is_empty()
    }

    /// Returns where the entry `id` points to after every edit so far, those that the entries do not show yet included. It costs a step for each of these.
    pub fn current_place(&self, id: ErrorListEntryId) -> Option<EntryPlace> {
        let front = self.shared.front.lock();
        let mut place = front.snapshot.entry(id)?.entry.place.clone()?;
        for change in &front.pending {
            if let PendingChange::Edit { path, edit } = change
                && (*path == place.path || is_same_path(path, &place.path))
            {
                place.start = place.start.map(|position| edit.map(position));
                place.end = place.end.map(|position| edit.map(position));
            }
        }
        Some(place)
    }

    /// Takes note of an edit of the document at `path`, for [`ErrorList::map_through_edit`]. It costs the same however many entries there are.
    pub fn map_through_edit(&self, path: &Path, replaced: Range<SourcePosition>, new_end: SourcePosition) {
        self.leave(PendingChange::Edit { path: path.to_path_buf(), edit: DocumentEdit { replaced, new_end } });
    }

    /// Takes note that the document at `path` was closed without saving, so that its edits are gone (ERRORLIST-033).
    pub fn forget_edits(&self, path: &Path) {
        self.leave(PendingChange::ForgetEdits(path.to_path_buf()));
    }

    /// Takes note of what is wrong in the open document at `path`, for [`ErrorList::report_live`]; `None` says that it was closed. The places in it follow the
    /// edits that are noted after it. It costs the same however much was found.
    pub fn report_live(&self, path: &Path, report: Option<LiveReport>) {
        self.leave(PendingChange::Live(path.to_path_buf(), report));
    }

    /// Takes note that the entries of `sources` are shown from now on (DIAG-055).
    pub fn show_sources(&self, sources: EntrySources) {
        self.leave(PendingChange::ShowSources(sources));
    }

    /// Empties the list, which is readable at once (ERRORLIST-036), and returns what was there. When that may be much, drop it off the user interface thread.
    pub fn clear(&self) -> ErrorListSnapshot {
        let mut front = self.shared.front.lock();
        front.taken_count = 0;
        // Which sources are shown is no entry, so it outlives them. Choosing the same once more changes nothing.
        front.pending.retain(|change| matches!(change, PendingChange::ShowSources(_)));
        front.pending.push(PendingChange::Clear);
        front.is_cleared = true;
        mem::take(&mut front.snapshot)
    }

    /// Runs `change`, which `source` makes, on the list. What is pending waits, unless the list was emptied, or the source began no run, so that its places are
    /// those of now.
    fn change(&self, source: &'static str, change: impl FnOnce(&mut ErrorList)) {
        let mut back = self.shared.back.lock();
        let is_cleared = self.shared.front.lock().is_cleared;
        if is_cleared || !back.list.has_run(source) {
            self.take_over(&mut back);
        }
        change(&mut back.list);
        back.is_changed = true;
    }

    /// Leaves `change` for whoever works on the list next.
    fn leave(&self, change: PendingChange) {
        self.shared.front.lock().pending.push(change);
    }

    /// Makes the changes left by the user interface that `back` does not know yet.
    fn take_over(&self, back: &mut BackList) {
        let left: Vec<PendingChange> = {
            let mut front = self.shared.front.lock();
            front.is_cleared = false;
            let pending_count = front.pending.len();
            let taken_count = mem::replace(&mut front.taken_count, pending_count);
            front.pending.iter().skip(taken_count).cloned().collect()
        };
        let mut remaining = left.into_iter().peekable();
        while let Some(change) = remaining.next() {
            match change {
                PendingChange::Edit { path, edit } => {
                    let mut edits = vec![edit];
                    while let Some(PendingChange::Edit { edit: next, .. }) =
                        remaining.next_if(|later| matches!(later, PendingChange::Edit { path: later_path, .. } if *later_path == path))
                    {
                        edits.push(next);
                    }
                    back.is_changed |= back.list.map_through_edits(&path, &edits);
                }
                PendingChange::Live(path, Some(report)) => {
                    back.list.report_live(&path, &report);
                    back.is_changed = true;
                }
                PendingChange::Live(path, None) => back.is_changed |= back.list.close_live(&path),
                PendingChange::ShowSources(sources) => {
                    back.list.show_sources(sources);
                    back.is_changed = true;
                }
                PendingChange::ForgetEdits(path) => back.is_changed |= back.list.forget_edits(&path),
                PendingChange::Clear => {
                    back.list.clear();
                    back.is_changed = true;
                }
            }
        }
    }

    /// Puts a snapshot of `back` in front and returns the one it replaces. When the list was emptied meanwhile, the one in front stays, because it is right.
    fn put_in_front(&self, back: &mut BackList) -> ErrorListSnapshot {
        let snapshot = back.list.snapshot();
        let mut front = self.shared.front.lock();
        if front.is_cleared {
            return snapshot;
        }
        front.forget_taken();
        back.is_changed = false;
        mem::replace(&mut front.snapshot, snapshot)
    }

    /// Tells the listener that something changed.
    fn signal(&self) {
        // The channel stays open while this list exists, so it only fails because a signal is waiting already.
        let _is_waiting: bool = self.shared.signals.try_send(()).is_err();
    }
}

impl FrontList {
    /// Forgets the changes that the snapshot shows.
    fn forget_taken(&mut self) {
        let taken_count = mem::take(&mut self.taken_count);
        self.pending.drain(..taken_count.min(self.pending.len()));
    }
}

impl Default for SharedErrorList {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "../tests/unit/shared_error_list.rs"]
mod tests;
