//! The [`MemorySession`] type.

use std::{iter, mem, sync::Arc, thread};

use async_channel::{Receiver, Sender};
use rustide_heap_snapshot::AnalysisProgress;
use rustide_process_diagnostics::SessionClock;

use crate::{
    KeptHeap, MemoryComparison, MemoryComparisonState, MemorySessionError, MemorySessionNews, MemorySnapshot, MemorySnapshotId, MemorySnapshotStage,
    MemorySnapshotState, ProfiledProgram,
    background_drop::drop_in_background,
    characters_in_one_line,
    memory_comparison::compare_types,
    memory_profiler::ProfilerCore,
    memory_session_news::{NewsKind, SnapshotEnd, SnapshotNews},
    snapshot_budget::WorkSlot,
    snapshot_taker::{SnapshotTaker, send},
    snapshot_work::SnapshotWork,
};

/// How many characters the name of a snapshot has at most (MEMPROF-031).
const MAXIMUM_NAME_LENGTH: usize = 200;

/// The snapshots of the memory of one program, and the comparison of two of them.
///
/// It is a value that never waits. The work happens on background threads, which send [`MemorySessionNews`]: whoever owns the session waits for them at
/// [`Self::news`] and gives each to [`Self::take_news`], after which the state can be shown again. Dropping the session cancels what goes on.
///
/// The snapshots stay when the program has ended or the session is detached.
#[derive(Debug)]
pub struct MemorySession {
    /// What all sessions share.
    core: Arc<ProfilerCore>,
    /// The program.
    program: ProfiledProgram,
    /// The clock of the program, which stands still while the program is paused.
    clock: SessionClock,
    /// Whether the program can still be asked.
    connection: Connection,
    /// The snapshots in the order of time.
    snapshots: Vec<MemorySnapshot>,
    /// The number of the next id, which is never used twice.
    next_id: u64,
    /// The number in the name of the next snapshot.
    next_name: u64,
    /// The number of the next work on a snapshot. It is used up also when the work cannot begin.
    next_work: u64,
    /// The comparison that is shown.
    comparison: Option<MemoryComparison>,
    /// The number of the next comparison.
    next_comparison: u64,
    /// Where the threads send their news.
    sender: Sender<MemorySessionNews>,
    /// Where the news arrive.
    news: Receiver<MemorySessionNews>,
}

/// Whether the program of a session can still be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Connection {
    /// It can.
    Attached,
    /// The program has ended.
    Ended,
    /// The user has detached the session.
    Detached,
}

impl MemorySession {
    /// Creates a session without snapshots for `program`, whose clock is `clock`.
    pub(crate) fn new(core: Arc<ProfilerCore>, program: ProfiledProgram, clock: SessionClock) -> Self {
        let (sender, news) = async_channel::unbounded();
        Self {
            core,
            program,
            clock,
            connection: Connection::Attached,
            snapshots: Vec::new(),
            next_id: 1,
            next_name: 1,
            next_work: 1,
            comparison: None,
            next_comparison: 1,
            sender,
            news,
        }
    }

    /// Returns the program.
    pub const fn program(&self) -> &ProfiledProgram {
        &self.program
    }

    /// Returns the snapshots in the order of time.
    pub fn snapshots(&self) -> &[MemorySnapshot] {
        &self.snapshots
    }

    /// Returns the snapshot `id`.
    pub fn snapshot(&self, id: MemorySnapshotId) -> Option<&MemorySnapshot> {
        self.snapshots.iter().find(|snapshot| snapshot.id == id)
    }

    /// Returns the comparison that was asked for last, if it was not cleared.
    pub const fn comparison(&self) -> Option<&MemoryComparison> {
        self.comparison.as_ref()
    }

    /// Returns where the news of the background threads arrive, for [`Self::take_news`]. It closes when the session is dropped.
    pub fn news(&self) -> Receiver<MemorySessionNews> {
        self.news.clone()
    }

    /// Checks whether a snapshot can be taken now.
    ///
    /// # Errors
    ///
    /// Returns the reason why not, to be shown at the dimmed command (MEMPROF-037, MEMPROF-039).
    pub fn check_can_take(&self) -> Result<(), MemorySessionError> {
        match self.connection {
            Connection::Ended => Err(MemorySessionError::ProgramEnded),
            Connection::Detached => Err(MemorySessionError::Detached),
            Connection::Attached if !self.clock.is_running() => Err(MemorySessionError::ProgramPaused),
            Connection::Attached if self.core.budget.is_working() => Err(MemorySessionError::Busy),
            Connection::Attached => Ok(()),
        }
    }

    /// Starts to take a snapshot, which is the last of [`Self::snapshots`] from now on (MEMPROF-032).
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_take`], or [`MemorySessionError::NoThread`].
    pub fn take_snapshot(&mut self) -> Result<MemorySnapshotId, MemorySessionError> {
        self.check_can_take()?;
        let id = MemorySnapshotId::new(self.next_id);
        let (work, taker) = self.begin_work(MemorySnapshotStage::Starting)?;
        let (program, clock) = (self.program.clone(), self.clock.clone());
        spawn("memory snapshot", move || taker.take(&program, &clock))?;
        self.snapshots.push(MemorySnapshot {
            id,
            name: format!("Snapshot {}", self.next_name),
            process_bytes: None,
            standstill: None,
            state: MemorySnapshotState::Working,
            heap: None,
            work: Some(work),
            missing_before: None,
            attempt_error: None,
        });
        self.next_id = self.next_id.saturating_add(1);
        self.next_name = self.next_name.saturating_add(1);
        Ok(id)
    }

    /// Cancels the work on the snapshot `id`, which removes it (MEMPROF-035). When only its retained sizes are worked out all the same, it stays as it was
    /// before that. Returns whether there was any work.
    pub fn cancel_snapshot(&mut self, id: MemorySnapshotId) -> bool {
        let is_last = self.snapshots.last().is_some_and(|last| last.id == id);
        let Some(snapshot) = self.snapshots.iter_mut().find(|snapshot| snapshot.id == id) else { return false };
        let Some(work) = snapshot.work.take() else { return false };
        work.cancel();
        if let Some(missing) = snapshot.missing_before.take() {
            snapshot.state = MemorySnapshotState::WithoutRetainedSizes { missing };
        } else {
            // A later one can have the next number already, while the news that this one has ended are still on their way.
            if is_last {
                self.next_name = self.next_name.saturating_sub(1);
            }
            self.remove(id);
        }
        true
    }

    /// Deletes the snapshot `id` and a comparison with it (MEMPROF-038). One that is still being taken is canceled. Returns whether it was there.
    pub fn delete_snapshot(&mut self, id: MemorySnapshotId) -> bool {
        if self.snapshot(id).is_some_and(|snapshot| snapshot.work.is_some() && snapshot.missing_before.is_none()) {
            return self.cancel_snapshot(id);
        }
        self.remove(id)
    }

    /// Gives the snapshot `id` the name `name`, made one line of at most 200 characters without spaces around it. An empty one changes nothing (MEMPROF-031).
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::UnknownSnapshot`] when there is no such snapshot.
    pub fn rename_snapshot(&mut self, id: MemorySnapshotId, name: &str) -> Result<(), MemorySessionError> {
        let snapshot = self.snapshots.iter_mut().find(|snapshot| snapshot.id == id).ok_or(MemorySessionError::UnknownSnapshot)?;
        let line: String = characters_in_one_line(name.trim()).take(MAXIMUM_NAME_LENGTH).collect();
        let line = line.trim();
        if !line.is_empty() {
            line.clone_into(&mut snapshot.name);
        }
        Ok(())
    }

    /// Starts to work out the retained sizes that the snapshot `id` lacks, although too little memory was free (MEMPROF-125).
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::UnknownSnapshot`], [`MemorySessionError::NothingMissing`], [`MemorySessionError::Busy`] or
    /// [`MemorySessionError::NoThread`].
    pub fn work_out_retained_sizes(&mut self, id: MemorySnapshotId) -> Result<(), MemorySessionError> {
        let snapshot = self.snapshot(id).ok_or(MemorySessionError::UnknownSnapshot)?;
        let MemorySnapshotState::WithoutRetainedSizes { missing } = snapshot.state else { return Err(MemorySessionError::NothingMissing) };
        let parts = snapshot.heap.as_ref().and_then(KeptHeap::without_tree);
        let (objects, links) = parts.ok_or(MemorySessionError::NothingMissing)?;
        let (work, taker) = self.begin_work(MemorySnapshotStage::FindingHolders)?;
        spawn("retained sizes", move || taker.work_out_retained_sizes(&objects, &links))?;
        if let Some(changed) = self.snapshots.iter_mut().find(|other| other.id == id) {
            (changed.state, changed.work, changed.missing_before) = (MemorySnapshotState::Working, Some(work), Some(missing));
            changed.attempt_error = None;
        }
        Ok(())
    }

    /// Starts to compare two snapshots by type, the older one with the newer one, whichever is named first (MEMPROF-040, MEMPROF-041). This ends the comparison
    /// before.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::SameSnapshot`], [`MemorySessionError::UnknownSnapshot`], [`MemorySessionError::NotOpen`] or
    /// [`MemorySessionError::NoThread`].
    pub fn compare(&mut self, first: MemorySnapshotId, second: MemorySnapshotId) -> Result<(), MemorySessionError> {
        if first == second {
            return Err(MemorySessionError::SameSnapshot);
        }
        // A later snapshot has a larger id.
        let (before, after) = (first.min(second), first.max(second));
        let (heap_before, heap_after) = (self.open_heap(before)?, self.open_heap(after)?);
        let progress = Arc::new(AnalysisProgress::default());
        let (number, news, thread_progress) = (self.next_comparison, self.sender.clone(), Arc::clone(&progress));
        spawn("memory comparison", move || {
            let result = compare_types(&heap_before, &heap_after, &thread_progress);
            // Somebody can have deleted a snapshot meanwhile, which is then freed here.
            drop((heap_before, heap_after));
            send(&news, NewsKind::Compared(number, result.map_err(Into::into)));
        })?;
        self.next_comparison = number.saturating_add(1);
        self.clear_comparison();
        self.comparison = Some(MemoryComparison { before, after, state: MemoryComparisonState::Working, number, progress });
        Ok(())
    }

    /// Ends and forgets the comparison.
    pub fn clear_comparison(&mut self) {
        if let Some(comparison) = self.comparison.take() {
            drop_in_background(comparison);
        }
    }

    /// Takes note that the program has ended. No more snapshots can be taken; one that is being taken goes on, and fails if the program had not told
    /// everything.
    pub fn end_program(&mut self) {
        if self.connection == Connection::Attached {
            self.connection = Connection::Ended;
        }
    }

    /// Lets go of the program, which runs on. The snapshot that is being taken of it is canceled, and all finished ones stay.
    pub fn detach(&mut self) {
        if self.connection == Connection::Attached {
            self.connection = Connection::Detached;
        }
        let unfinished = self.snapshots.iter().find(|snapshot| snapshot.work.is_some() && snapshot.missing_before.is_none());
        if let Some(id) = unfinished.map(|snapshot| snapshot.id) {
            self.cancel_snapshot(id);
        }
    }

    /// Takes in what a background thread has finished. News about something that was canceled or deleted meanwhile change nothing, but a snapshot can be taken
    /// again after them.
    pub fn take_news(&mut self, news: MemorySessionNews) {
        match news.0 {
            NewsKind::Snapshot(number, news) => {
                let snapshot = self.snapshots.iter_mut().find(|snapshot| snapshot.work.as_ref().is_some_and(|work| work.number() == number));
                match snapshot {
                    Some(snapshot) => take_snapshot_news(snapshot, news),
                    None => drop_in_background(news),
                }
            }
            NewsKind::Compared(number, result) => {
                if let Some(comparison) = self.comparison.as_mut().filter(|comparison| comparison.number == number) {
                    comparison.state = match result {
                        Ok(rows) => MemoryComparisonState::Finished(rows),
                        Err(error) => MemoryComparisonState::Failed(error),
                    };
                }
            }
        }
    }

    /// Begins work on a snapshot with `stage`, and returns it with what does it on a thread.
    fn begin_work(&mut self, stage: MemorySnapshotStage) -> Result<(Arc<SnapshotWork>, SnapshotTaker), MemorySessionError> {
        let slot: WorkSlot = self.core.budget.begin_work().ok_or(MemorySessionError::Busy)?;
        let work = Arc::new(SnapshotWork::beginning_with(self.next_work, stage));
        self.next_work = self.next_work.saturating_add(1);
        let taker = SnapshotTaker { core: Arc::clone(&self.core), work: Arc::clone(&work), news: self.sender.clone(), slot };
        Ok((work, taker))
    }

    /// Returns the heap of the snapshot `id`, which can be opened.
    fn open_heap(&self, id: MemorySnapshotId) -> Result<KeptHeap, MemorySessionError> {
        let snapshot = self.snapshot(id).ok_or(MemorySessionError::UnknownSnapshot)?;
        snapshot.heap.clone().ok_or(MemorySessionError::NotOpen)
    }

    /// Removes the snapshot `id` and a comparison with it, and returns whether it was there.
    fn remove(&mut self, id: MemorySnapshotId) -> bool {
        let Some(place) = self.snapshots.iter().position(|snapshot| snapshot.id == id) else { return false };
        let snapshot = self.snapshots.remove(place);
        if let Some(work) = &snapshot.work {
            work.cancel();
        }
        if self.comparison.as_ref().is_some_and(|comparison| comparison.before == id || comparison.after == id) {
            self.clear_comparison();
        }
        drop_in_background(snapshot);
        true
    }
}

impl Drop for MemorySession {
    fn drop(&mut self) {
        self.news.close();
        self.clear_comparison();
        for work in self.snapshots.iter().filter_map(|snapshot| snapshot.work.as_ref()) {
            work.cancel();
        }
        let waiting: Vec<MemorySessionNews> = iter::from_fn(|| self.news.try_recv().ok()).collect();
        let snapshots = mem::take(&mut self.snapshots);
        if !(snapshots.is_empty() && waiting.is_empty()) {
            drop_in_background((snapshots, waiting));
        }
    }
}

/// Takes `news` into `snapshot`, which is being worked on.
fn take_snapshot_news(snapshot: &mut MemorySnapshot, news: SnapshotNews) {
    match news {
        SnapshotNews::Opened { process_bytes, standstill, objects } => {
            (snapshot.process_bytes, snapshot.standstill) = (process_bytes, Some(standstill));
            snapshot.heap = Some(KeptHeap::new(objects));
        }
        SnapshotNews::Linked(links) => {
            if let Some(heap) = &mut snapshot.heap {
                heap.add_links(links);
            }
        }
        SnapshotNews::Ended(end) => {
            snapshot.work = None;
            let missing_before = snapshot.missing_before.take();
            snapshot.state = match (end, missing_before) {
                (SnapshotEnd::Complete(tree), _) => {
                    if let Some(heap) = &mut snapshot.heap {
                        heap.add_tree(tree);
                    }
                    MemorySnapshotState::Complete
                }
                (SnapshotEnd::WithoutRetainedSizes(missing), _) => MemorySnapshotState::WithoutRetainedSizes { missing },
                (SnapshotEnd::Failed(error), Some(missing)) => {
                    snapshot.attempt_error = Some(error);
                    MemorySnapshotState::WithoutRetainedSizes { missing }
                }
                (SnapshotEnd::Failed(error), None) => {
                    drop_in_background(snapshot.heap.take());
                    MemorySnapshotState::Failed(error)
                }
            };
        }
    }
}

/// Starts a thread with `name` that does `work`.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), MemorySessionError> {
    let spawned = thread::Builder::new().name(name.to_owned()).spawn(work);
    spawned.map(drop).map_err(|error| MemorySessionError::NoThread { reason: error.to_string() })
}

#[cfg(test)]
#[path = "../tests/unit/memory_session.rs"]
mod tests;
