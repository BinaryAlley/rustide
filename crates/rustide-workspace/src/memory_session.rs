//! The [`MemorySession`] type.

use std::{
    iter, mem,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, SystemTime},
};

use async_channel::{Receiver, Sender};
use rustide_heap_snapshot::{AnalysisProgress, DominatorTreeBuffer};
use rustide_process_diagnostics::{ProcessDiagnostics, ProcessDiagnosticsEvents, SessionClock};

use crate::{
    AllocationStatus, AllocationStretch, KeptHeap, MemoryComparison, MemoryComparisonState, MemorySessionError, MemorySessionNews, MemorySnapshot,
    MemorySnapshotId, MemorySnapshotStage, MemorySnapshotState, NewObjectBytes, OpenedSnapshot, ProfiledProgram, RecordedAllocations, SnapshotCopy,
    UnfollowedError,
    allocation_recorder::AllocationRecorder,
    background_drop::drop_in_background,
    characters_in_one_line,
    kept_heap::KeptTree,
    memory_comparison::{ComparedSnapshots, compare_objects, compare_types, compare_types_by_name},
    memory_profiler::ProfilerCore,
    memory_session_news::{NewsKind, SnapshotEnd, SnapshotNews},
    object_follower::{FollowedSnapshot, ObjectFollower},
    snapshot_budget::WorkSlot,
    snapshot_description::{SnapshotDescription, seconds_of},
    snapshot_dump_taker::DumpSource,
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
    /// What follows the objects from the first snapshot on that was taken when that was wanted (MEMPROF-044).
    follower: Option<Arc<ObjectFollower>>,
    /// What records the allocations (MEMPROF-097).
    recorder: AllocationRecorder,
    /// The comparison that is shown.
    comparison: Option<MemoryComparison>,
    /// The number of the next comparison.
    next_comparison: u64,
    /// Whether the program was asked to collect its garbage and has not ended that.
    is_collecting: bool,
    /// Why the last collection that was asked for, or the end of the program, has failed.
    request_problem: Option<String>,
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
    /// There is none, because the first snapshot comes from a file.
    NoProgram,
}

impl MemorySession {
    /// Creates a session without snapshots for `program`, whose clock is `clock`.
    pub(crate) fn new(core: Arc<ProfilerCore>, program: ProfiledProgram, clock: SessionClock) -> Self {
        let (sender, news) = async_channel::unbounded();
        let recorder = AllocationRecorder::new(clock.clone(), sender.clone());
        Self {
            core,
            program,
            clock,
            connection: Connection::Attached,
            snapshots: Vec::new(),
            next_id: 1,
            next_name: 1,
            next_work: 1,
            follower: None,
            recorder,
            comparison: None,
            next_comparison: 1,
            is_collecting: false,
            request_problem: None,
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
            Connection::NoProgram => Err(MemorySessionError::FromFile),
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
        let (program, clock) = (self.program.clone(), self.clock.clone());
        let id = MemorySnapshotId::new(self.next_id);
        let (follower, oldest) = (self.present_follower(), self.snapshots.first().map_or(id, |snapshot| snapshot.id));
        self.begin_snapshot(false, move |taker| {
            let begun = follower.map(|follower| FollowedSnapshot::begin(follower, id, oldest, taker.work.analysis()));
            taker.take(&program, &clock, begun);
        })
    }

    /// Starts to take a snapshot with the texts and values of the program, which is the last of [`Self::snapshots`] from now on (MEMPROF-084). The runtime
    /// writes a dump for it, which has everything that the program knows; it is deleted as soon as it was read (MEMPROF-106).
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_take`], or [`MemorySessionError::NoThread`].
    pub fn take_snapshot_with_contents(&mut self) -> Result<MemorySnapshotId, MemorySessionError> {
        self.check_can_take()?;
        let source = DumpSource::Program(self.program.clone(), self.clock.clone());
        self.begin_snapshot(false, move |taker| taker.take_with_contents(&source))
    }

    /// Starts to read the dump at `path`, which stays, into a snapshot of this session (MEMPROF-104).
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::Busy`] or [`MemorySessionError::NoThread`].
    pub(crate) fn read_dump(&mut self, path: PathBuf) -> Result<MemorySnapshotId, MemorySessionError> {
        let source = DumpSource::File(path);
        self.begin_snapshot(true, move |taker| taker.take_with_contents(&source))
    }

    /// Starts `take` on a thread and adds the snapshot that it works on. When it `is_opened` from a file, its types have other numbers than those of the
    /// session.
    fn begin_snapshot(&mut self, is_opened: bool, take: impl FnOnce(SnapshotTaker) + Send + 'static) -> Result<MemorySnapshotId, MemorySessionError> {
        let id = MemorySnapshotId::new(self.next_id);
        let (work, mut taker) = self.begin_work(MemorySnapshotStage::Starting)?;
        let session_time = (!is_opened).then(|| self.clock.session_time());
        let (name, taken_at) = (format!("Snapshot {}", self.next_name), SystemTime::now());
        taker.description = Some(self.description(name.clone(), taken_at));
        spawn("memory snapshot", move || take(taker))?;
        self.snapshots.push(MemorySnapshot {
            id,
            name,
            process_bytes: None,
            standstill: None,
            state: MemorySnapshotState::Working,
            heap: None,
            work: Some(work),
            missing_before: None,
            attempt_error: None,
            taken_at,
            session_time,
            storage_error: None,
            file: None,
            is_opened,
        });
        self.next_id = self.next_id.saturating_add(1);
        self.next_name = self.next_name.saturating_add(1);
        Ok(id)
    }

    /// Adds the snapshot `opened`, which can be of another program or session, to those of this one, so that they can be compared (MEMPROF-045).
    pub fn add_opened(&mut self, opened: OpenedSnapshot) -> MemorySnapshotId {
        let OpenedSnapshot { heap, description, file } = opened;
        let id = MemorySnapshotId::new(self.next_id);
        let state = if heap.tree.is_some() {
            MemorySnapshotState::Complete
        } else {
            let object_count = heap.objects.objects.types().len();
            MemorySnapshotState::WithoutRetainedSizes { missing: DominatorTreeBuffer::required_memory(object_count) }
        };
        let (process_bytes, standstill, taken_at) = (description.process_bytes, description.standstill_time(), description.time());
        self.snapshots.push(MemorySnapshot {
            id,
            name: description.name,
            process_bytes,
            standstill,
            state,
            heap: Some(heap),
            work: None,
            missing_before: None,
            attempt_error: None,
            taken_at,
            session_time: None,
            storage_error: None,
            file: Some(file),
            is_opened: true,
        });
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// Returns the snapshot `id` for a file of the user, with the name that it has now (MEMPROF-102).
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::UnknownSnapshot`], or [`MemorySessionError::NotOpen`] until its objects are linked.
    pub fn copy_for_file(&self, id: MemorySnapshotId) -> Result<SnapshotCopy, MemorySessionError> {
        let snapshot = self.snapshot(id).ok_or(MemorySessionError::UnknownSnapshot)?;
        let heap = snapshot.heap.clone().filter(|heap| heap.links.is_some()).ok_or(MemorySessionError::NotOpen)?;
        let standstill = snapshot.standstill.and_then(|standstill| u64::try_from(standstill.as_millis()).ok());
        let known = self.description(snapshot.name.clone(), snapshot.taken_at);
        Ok(SnapshotCopy { heap, description: SnapshotDescription { process_bytes: snapshot.process_bytes, standstill, ..known } })
    }

    /// Notes that no program can be asked.
    pub(crate) const fn leave_program(&mut self) {
        self.connection = Connection::NoProgram;
    }

    /// Returns what is known before of a snapshot `name` of the program that was taken at `taken_at`.
    fn description(&self, name: String, taken_at: SystemTime) -> SnapshotDescription {
        SnapshotDescription {
            name,
            program: self.program.name.clone(),
            process_id: self.program.process_id,
            program_start: self.program.start.map(seconds_of),
            taken_at: seconds_of(taken_at),
            process_bytes: None,
            standstill: None,
        }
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
            if let Some(file) = &snapshot.file {
                file.note_name(line);
            }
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
        // One from a file has its file already.
        let copy = self.copy_for_file(id).ok().filter(|_| !snapshot.is_in_file());
        let (work, mut taker) = self.begin_work(MemorySnapshotStage::FindingHolders)?;
        taker.description = copy.map(|copy| copy.description);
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
        let (one, other) = (self.snapshot(first), self.snapshot(second));
        let (one, other) = one.zip(other).ok_or(MemorySessionError::UnknownSnapshot)?;
        // Of the snapshots of the session a later one has a larger id. Those from files come later into it, whenever they were taken.
        let has_opened = one.is_opened || other.is_opened;
        let is_in_order = if has_opened { (one.taken_at, first) < (other.taken_at, second) } else { first < second };
        let (before, after) = if is_in_order { (first, second) } else { (second, first) };
        let (heap_before, heap_after) = (self.open_heap(before)?, self.open_heap(after)?);
        // Another run of a program gives its types other numbers, and a dump need not know them by those of the events.
        let is_mixed = heap_before.has_contents() != heap_after.has_contents();
        let compare = if has_opened || is_mixed { compare_types_by_name } else { compare_types };
        let follower = self.follower.clone();
        let progress = Arc::new(AnalysisProgress::default());
        let (number, news, thread_progress) = (self.next_comparison, self.sender.clone(), Arc::clone(&progress));
        spawn("memory comparison", move || {
            let result = compare(&heap_before, &heap_after, &thread_progress).map(|types| {
                let heaps = (&heap_before, &heap_after);
                let objects = if has_opened {
                    Err(UnfollowedError::FromFile)
                } else {
                    compare_objects((before, after), heaps, &types, follower.as_deref(), &thread_progress)
                };
                ComparedSnapshots { types, objects }
            });
            // Somebody can have deleted a snapshot meanwhile, which is then freed here.
            drop((heap_before, heap_after));
            send(&news, NewsKind::Compared(number, result.map_err(Into::into)));
        })?;
        self.next_comparison = number.saturating_add(1);
        self.clear_comparison();
        self.comparison = Some(MemoryComparison { before, after, state: MemoryComparisonState::Working, objects: None, number, progress });
        Ok(())
    }

    /// Ends and forgets the comparison.
    pub fn clear_comparison(&mut self) {
        if let Some(comparison) = self.comparison.take() {
            drop_in_background(comparison);
        }
    }

    /// Returns the time on the clock of the session.
    pub fn session_time(&self) -> Duration {
        self.clock.session_time()
    }

    /// Starts to measure the memory of the program while it runs, or returns `None` when there is no program that can be asked (MEMPROF-023).
    pub fn measure_memory(&self) -> Option<(ProcessDiagnostics, ProcessDiagnosticsEvents)> {
        (self.connection == Connection::Attached).then(|| (self.core.tools.start_measuring)(self.program.process_id, &self.clock))
    }

    /// Checks whether the allocations of the program can be recorded from now on.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_end`], [`MemorySessionError::Recording`] or [`MemorySessionError::RecordFull`].
    pub fn check_can_record(&self) -> Result<(), MemorySessionError> {
        self.check_can_end()?;
        let status = self.recorder.status();
        match status.limit {
            Some(limit) => Err(MemorySessionError::RecordFull { limit }),
            None if status.is_recording => Err(MemorySessionError::Recording),
            None => Ok(()),
        }
    }

    /// Records what the program allocates from now on, beside what was recorded before (MEMPROF-097). It works a little longer for that.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_record`].
    pub fn record_allocations(&mut self) -> Result<(), MemorySessionError> {
        self.check_can_record()?;
        self.recorder.start(&self.core.tools, self.program.process_id);
        Ok(())
    }

    /// Checks whether allocations are being recorded.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::NotRecording`].
    pub fn check_can_stop_recording(&self) -> Result<(), MemorySessionError> {
        if self.recorder.status().is_recording { Ok(()) } else { Err(MemorySessionError::NotRecording) }
    }

    /// Ends the recording of the allocations. What was recorded stays.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::NotRecording`].
    pub fn stop_recording_allocations(&mut self) -> Result<(), MemorySessionError> {
        self.check_can_stop_recording()?;
        self.recorder.stop();
        Ok(())
    }

    /// Returns how the recording of the allocations goes.
    pub fn allocation_status(&self) -> AllocationStatus {
        self.recorder.status()
    }

    /// Returns the recorded allocations, for questions on a background thread (MEMPROF-099).
    pub fn recorded_allocations(&self) -> RecordedAllocations {
        self.recorder.recorded()
    }

    /// Returns the session times at which `stretch` begins and ends (MEMPROF-090).
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::UnknownSnapshot`], [`MemorySessionError::SameSnapshot`], or [`MemorySessionError::NotOfSession`] for a snapshot from a
    /// file.
    pub fn times_of(&self, stretch: AllocationStretch) -> Result<(Duration, Duration), MemorySessionError> {
        let time_of = |id| self.snapshot(id).ok_or(MemorySessionError::UnknownSnapshot)?.session_time().ok_or(MemorySessionError::NotOfSession);
        let (first, second) = match stretch {
            AllocationStretch::Between(first, second) => (first, second),
            AllocationStretch::UntilSnapshot(id) => (Duration::ZERO, time_of(id)?),
            AllocationStretch::BetweenSnapshots(first, second) if first == second => return Err(MemorySessionError::SameSnapshot),
            AllocationStretch::BetweenSnapshots(first, second) => (time_of(first)?, time_of(second)?),
        };
        Ok((first.min(second), first.max(second)))
    }

    /// Returns what tells how many bytes the new objects of each type have in the later of two snapshots, for what was collected between them (MEMPROF-095).
    /// The present comparison has to be of these two, whichever is named first.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::NotCompared`] when it is not or is not finished, and [`MemorySessionError::Unfollowed`] when nobody knows which objects
    /// are new.
    pub fn new_object_bytes(&self, first: MemorySnapshotId, second: MemorySnapshotId) -> Result<NewObjectBytes, MemorySessionError> {
        let comparison = self.comparison.as_ref().filter(|comparison| [(first, second), (second, first)].contains(&(comparison.before, comparison.after)));
        let comparison = comparison.ok_or(MemorySessionError::NotCompared)?;
        let MemoryComparisonState::Finished(types) = &comparison.state else { return Err(MemorySessionError::NotCompared) };
        let objects = comparison.objects().ok_or(MemorySessionError::NotCompared)?;
        let objects = objects.map_err(|error| MemorySessionError::Unfollowed { error: error.clone() })?;
        Ok(NewObjectBytes { types: Arc::clone(types), objects: Arc::clone(objects), after: self.open_heap(comparison.after)? })
    }

    /// Returns why the last collection that was asked for, or the end of the program, has failed.
    pub fn request_problem(&self) -> Option<&str> {
        self.request_problem.as_deref()
    }

    /// Checks whether the program can be asked to collect its garbage now.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_take`], or [`MemorySessionError::Collecting`].
    pub fn check_can_collect(&self) -> Result<(), MemorySessionError> {
        self.check_can_take()?;
        if self.is_collecting { Err(MemorySessionError::Collecting) } else { Ok(()) }
    }

    /// Lets the program collect all of its garbage, in the background (MEMPROF-024).
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_collect`], or [`MemorySessionError::NoThread`].
    pub fn collect_garbage(&mut self) -> Result<(), MemorySessionError> {
        self.check_can_collect()?;
        let (core, program, news) = (Arc::clone(&self.core), self.program.clone(), self.sender.clone());
        spawn("garbage collection", move || {
            let outcome = if core.tools.is_replaced(&program) {
                Err(MemorySessionError::ProgramEnded.to_string())
            } else {
                (core.tools.collect_garbage)(program.process_id).map_err(|error| error.to_string())
            };
            send(&news, NewsKind::Collected(outcome));
        })?;
        (self.is_collecting, self.request_problem) = (true, None);
        Ok(())
    }

    /// Checks whether the program can be ended.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::ProgramEnded`], [`MemorySessionError::Detached`] or [`MemorySessionError::FromFile`].
    pub const fn check_can_end(&self) -> Result<(), MemorySessionError> {
        match self.connection {
            Connection::Attached => Ok(()),
            Connection::Ended => Err(MemorySessionError::ProgramEnded),
            Connection::Detached => Err(MemorySessionError::Detached),
            Connection::NoProgram => Err(MemorySessionError::FromFile),
        }
    }

    /// Ends the program itself, in the background (MEMPROF-020). Another program that has got its number meanwhile is left alone. That the program is gone is
    /// told by [`Self::end_program`] as always.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::check_can_end`], or [`MemorySessionError::NoThread`].
    pub fn stop_program(&mut self) -> Result<(), MemorySessionError> {
        self.check_can_end()?;
        let (core, program, news) = (Arc::clone(&self.core), self.program.clone(), self.sender.clone());
        spawn("end of a program", move || {
            let outcome = (core.tools.end_program)(program.process_id, &|| core.tools.is_replaced(&program));
            send(&news, NewsKind::EndAsked(outcome.map_err(|error| format!("the program could not be ended: {error}"))));
        })?;
        self.request_problem = None;
        Ok(())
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
            self.recorder.stop();
            if let Some(follower) = &self.follower {
                follower.stop(UnfollowedError::Detached);
            }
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
                if let Some(snapshot) = snapshot {
                    take_snapshot_news(snapshot, news);
                } else {
                    // It was canceled or deleted while its file was finished.
                    if let SnapshotNews::Ended(SnapshotEnd::Stored { file, .. }) = &news {
                        file.delete_when_unused();
                    }
                    drop_in_background(news);
                }
            }
            NewsKind::Collected(outcome) => (self.is_collecting, self.request_problem) = (false, outcome.err()),
            NewsKind::AllocationsChanged => self.recorder.take_news(),
            NewsKind::EndAsked(outcome) => self.request_problem = outcome.err(),
            NewsKind::Compared(number, result) => {
                if let Some(comparison) = self.comparison.as_mut().filter(|comparison| comparison.number == number) {
                    comparison.state = match result {
                        Ok(ComparedSnapshots { types, objects }) => {
                            comparison.objects = Some(objects);
                            MemoryComparisonState::Finished(types)
                        }
                        Err(error) => MemoryComparisonState::Failed(error),
                    };
                }
            }
        }
    }

    /// Returns what follows the objects of the next snapshot, or `None` when that is not wanted or there is no thread for it. Then the snapshot is taken
    /// without.
    fn present_follower(&mut self) -> Option<Arc<ObjectFollower>> {
        if !self.core.follows_objects() {
            if let Some(follower) = &self.follower {
                follower.stop(UnfollowedError::Off);
            }
            return None;
        }
        if self.follower.is_none() {
            let started = ObjectFollower::start(Arc::clone(&self.core), self.program.process_id, self.clock.clone());
            self.follower = started.inspect_err(|error| tracing::warn!(%error, "the objects are not followed")).ok().map(Arc::new);
        }
        self.follower.clone()
    }

    /// Begins work on a snapshot with `stage`, and returns it with what does it on a thread.
    fn begin_work(&mut self, stage: MemorySnapshotStage) -> Result<(Arc<SnapshotWork>, SnapshotTaker), MemorySessionError> {
        let slot: WorkSlot = self.core.budget.begin_work().ok_or(MemorySessionError::Busy)?;
        let work = Arc::new(SnapshotWork::beginning_with(self.next_work, stage));
        self.next_work = self.next_work.saturating_add(1);
        let taker = SnapshotTaker { core: Arc::clone(&self.core), work: Arc::clone(&work), news: self.sender.clone(), slot, description: None };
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
        if let Some(file) = &snapshot.file {
            file.delete_when_unused();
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
            (snapshot.process_bytes, snapshot.standstill) = (process_bytes, standstill);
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
                (SnapshotEnd::Complete(tree), _) => complete(snapshot, tree),
                (SnapshotEnd::Unkept { tree, error }, _) => {
                    snapshot.storage_error = Some(error);
                    complete(snapshot, tree)
                }
                (SnapshotEnd::Stored { heap, file }, _) => {
                    // The user can have changed the name since the work has begun.
                    file.note_name(&snapshot.name);
                    // The one before can have a file among the temporary ones, which is deleted with it.
                    drop_in_background(snapshot.heap.replace(heap));
                    snapshot.file = Some(file);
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

/// Gives `snapshot` the last that was missing, which is `tree`, and returns its state.
fn complete(snapshot: &mut MemorySnapshot, tree: Arc<KeptTree>) -> MemorySnapshotState {
    if let Some(heap) = &mut snapshot.heap {
        heap.add_tree(tree);
    }
    MemorySnapshotState::Complete
}

/// Starts a thread with `name` that does `work`.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), MemorySessionError> {
    let spawned = thread::Builder::new().name(name.to_owned()).spawn(work);
    spawned.map(drop).map_err(|error| MemorySessionError::NoThread { reason: error.to_string() })
}

#[cfg(test)]
#[path = "../tests/unit/memory_session.rs"]
mod tests;
