//! The [`AllocationRecorder`], [`RecordedAllocations`], [`AllocationStatus`], [`AllocationStretch`] and [`RecordedShare`] types.

use std::{sync::Arc, time::Duration};

use async_channel::Sender;
use parking_lot::Mutex;
use rustide_heap_snapshot::{AllocationLimit, AllocationRecord, AllocationSelection, AnalysisProgress, CompiledMethod, HeapSnapshotError, SampledAllocation};
use rustide_process_diagnostics::{AllocationEvent, SessionClock, ToldAllocations, ToldMethods};

use crate::{
    HeapTypeName, MemorySessionNews, MemorySnapshotId,
    background_drop::drop_in_background,
    memory_session_news::NewsKind,
    memory_tools::{MemoryTools, RunningWatch},
    shown_program_name,
    snapshot_taker::send,
};

/// For which time somebody asks what was allocated (MEMPROF-090).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocationStretch {
    /// From one session time on and before another one, whichever is named first.
    Between(Duration, Duration),
    /// Until this snapshot was taken.
    UntilSnapshot(MemorySnapshotId),
    /// Between two snapshots, whichever is named first.
    BetweenSnapshots(MemorySnapshotId, MemorySnapshotId),
}

/// How much of a stretch was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordedShare {
    /// All of it.
    All,
    /// Only a part of it, so that the numbers are too low.
    Part,
    /// Nothing.
    Nothing,
}

/// How the recording of the allocations of a session goes (MEMPROF-097).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllocationStatus {
    /// Whether the runtime was asked for its allocations, and nothing has ended that.
    pub is_recording: bool,
    /// The stretches of session time in which they were recorded. The last one has no end while the runtime tells of them.
    pub stretches: Vec<(Duration, Option<Duration>)>,
    /// How many samples there are.
    pub sample_count: usize,
    /// How many events are missing that the runtime could not send, at least. The estimates are too low when there are any.
    pub lost_count: u64,
    /// The limit that was reached, after which nothing more is recorded.
    pub limit: Option<AllocationLimit>,
    /// Why the recording has ended by itself.
    pub problem: Option<String>,
    /// Why no more methods are named.
    pub names_problem: Option<String>,
}

impl AllocationStatus {
    /// Returns how much was recorded of the time from `start` on and before `end`, when it is `now`.
    pub fn share(&self, start: Duration, end: Duration, now: Duration) -> RecordedShare {
        // The future is not missing.
        let end = end.min(now);
        let recorded = self.stretches.iter().map(|(from, to)| {
            let (from, to) = ((*from).max(start), to.unwrap_or(now).min(end));
            to.saturating_sub(from)
        });
        let recorded: Duration = recorded.sum();
        if recorded.is_zero() {
            RecordedShare::Nothing
        } else if recorded < end.saturating_sub(start) {
            RecordedShare::Part
        } else {
            RecordedShare::All
        }
    }

    /// Ends the present stretch at `now`.
    fn end_stretch(&mut self, now: Duration) {
        self.is_recording = false;
        if let Some((_, end @ None)) = self.stretches.last_mut() {
            *end = Some(now);
        }
    }
}

/// The recorded allocations of a session, for questions on a background thread. Clones are the same ones.
#[derive(Debug, Clone)]
pub struct RecordedAllocations {
    /// What the recorder shares.
    shared: Arc<SharedRecord>,
}

impl RecordedAllocations {
    /// Returns what was allocated from the session time `start` on and before `end`. It answers all further questions by itself, and does not change any more.
    /// This works through all samples, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when there is too little memory or `progress` is canceled.
    pub fn select(&self, start: Duration, end: Duration, progress: &AnalysisProgress) -> Result<AllocationSelection, HeapSnapshotError> {
        self.shared.record.lock().select(start, end, progress)
    }
}

/// What the threads of the watches and the session share.
#[derive(Debug)]
struct SharedRecord {
    /// Everything that was recorded. A question or a batch of events can hold it for a while, so the session itself never waits for it.
    record: Mutex<AllocationRecord>,
    /// How it goes, with the number of the present recording. It is only held for a moment.
    status: Mutex<(AllocationStatus, u64)>,
    /// The clock of the session.
    clock: SessionClock,
    /// Where it is told that something else than the number of samples has changed.
    news: Sender<MemorySessionNews>,
}

/// Records the allocations of the program of one session (MEMPROF-097). It never waits.
#[derive(Debug)]
pub(crate) struct AllocationRecorder {
    /// What the threads share.
    shared: Arc<SharedRecord>,
    /// What listens to the runtime now.
    watch: Option<RunningWatch>,
}

impl AllocationRecorder {
    /// Creates one that has recorded nothing, for a session with the clock `clock` that takes `news`.
    pub(crate) fn new(clock: SessionClock, news: Sender<MemorySessionNews>) -> Self {
        Self { shared: Arc::new(SharedRecord { record: Mutex::default(), status: Mutex::default(), clock, news }), watch: None }
    }

    /// Starts to record what the process `process_id` allocates. What was recorded before stays.
    pub(crate) fn start(&mut self, tools: &MemoryTools, process_id: u32) {
        self.stop();
        let number = {
            let (status, number) = &mut *self.shared.status.lock();
            *number = number.saturating_add(1);
            (status.is_recording, status.problem, status.names_problem) = (true, None, None);
            *number
        };
        let shared = Arc::clone(&self.shared);
        self.watch = Some((tools.start_allocation_watch)(process_id, &self.shared.clock, Box::new(move |event| shared.take(number, event))));
    }

    /// Ends the recording. What was recorded stays.
    pub(crate) fn stop(&mut self) {
        self.watch = None;
        let (status, number) = &mut *self.shared.status.lock();
        // What is on its way counts no more.
        *number = number.saturating_add(1);
        status.end_stretch(self.shared.clock.session_time());
    }

    /// Lets go of the runtime when the recording has ended by itself.
    pub(crate) fn take_news(&mut self) {
        if !self.shared.status.lock().0.is_recording {
            self.watch = None;
        }
    }

    /// Returns how it goes.
    pub(crate) fn status(&self) -> AllocationStatus {
        self.shared.status.lock().0.clone()
    }

    /// Returns what was recorded.
    pub(crate) fn recorded(&self) -> RecordedAllocations {
        RecordedAllocations { shared: Arc::clone(&self.shared) }
    }
}

impl Drop for AllocationRecorder {
    fn drop(&mut self) {
        self.watch = None;
        // The record can have some hundred megabytes.
        drop_in_background(Arc::clone(&self.shared));
    }
}

impl SharedRecord {
    /// Takes in `event` of the recording `number`, and returns whether samples have calls whose methods are not known.
    fn take(&self, number: u64, event: AllocationEvent) -> bool {
        let mut record = self.record.lock();
        if self.status.lock().1 != number {
            return false;
        }
        let mut lost_count = 0;
        match event {
            AllocationEvent::Listening => {
                record.begin_recording();
                self.change(number, |status, now| status.stretches.push((now, None)));
            }
            AllocationEvent::ChosenAtRandom => record.take_back(),
            AllocationEvent::Allocated(told) => {
                lost_count = told.lost_count;
                take_allocations(&mut record, &told);
            }
            AllocationEvent::MethodsTold(told) => take_methods(&mut record, &told),
            AllocationEvent::MethodsComplete => record.finish_methods(),
            AllocationEvent::MethodsEnded(error) => self.change(number, |status, _| status.names_problem = Some(error.to_string())),
            AllocationEvent::Ended(error) => self.change(number, |status, now| {
                status.end_stretch(now);
                status.problem = Some(error.to_string());
            }),
        }
        let (sample_count, limit, has_unknown_methods) = (record.sample_count(), record.limit(), record.has_unknown_methods());
        drop(record);
        let is_new_limit = {
            let (status, _) = &mut *self.status.lock();
            status.sample_count = sample_count;
            status.lost_count = status.lost_count.saturating_add(lost_count);
            limit.is_some() && status.is_recording
        };
        if is_new_limit {
            self.change(number, |status, now| {
                status.end_stretch(now);
                status.limit = limit;
            });
        }
        has_unknown_methods
    }

    /// Lets `change` change the status at the present session time if the recording `number` still goes on, and tells the session.
    fn change(&self, number: u64, change: impl FnOnce(&mut AllocationStatus, Duration)) {
        let now = self.clock.session_time();
        {
            let (status, present) = &mut *self.status.lock();
            if *present != number {
                return;
            }
            change(status, now);
        }
        send(&self.news, NewsKind::AllocationsChanged);
    }
}

/// Takes `told` into `record`.
fn take_allocations(record: &mut AllocationRecord, told: &ToldAllocations) {
    for allocated in &told.types {
        let name = HeapTypeName::from_told(&shown_program_name(&allocated.name));
        record.take_type(allocated.id.get(), name.full_name());
    }
    for sample in &told.samples {
        let calls = sample.stack.and_then(|stack| told.stacks.get(stack)).map_or(&[][..], Vec::as_slice);
        let (time, type_key, thread_id, bytes) = (sample.time, sample.type_id.get(), sample.thread_id, sample.bytes);
        record.take_sample(&SampledAllocation { time, type_key, thread_id, calls, bytes });
    }
}

/// Takes `told` into `record`.
fn take_methods(record: &mut AllocationRecord, told: &ToldMethods) {
    for module in &told.modules {
        record.take_module(module.id.get(), &shown_program_name(&module.name));
    }
    for method in &told.methods {
        let type_name = HeapTypeName::from_told(&shown_program_name(&method.type_name));
        record.take_method(&CompiledMethod {
            key: method.id.get(),
            module_key: method.module_id.get(),
            start: method.start,
            length: method.length,
            type_name: type_name.full_name(),
            namespace: type_name.namespace(),
            name: &shown_program_name(&method.name),
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/allocation_recorder.rs"]
mod tests;
