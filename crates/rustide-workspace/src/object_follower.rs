//! The [`ObjectFollower`] and [`FollowedSnapshot`] types.

use std::{
    collections::{BTreeMap, VecDeque},
    fmt, io,
    sync::{
        Arc, Weak,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use rustide_heap_snapshot::{AnalysisProgress, CollectionOutcome, FollowedMemory, HeapSnapshotError, HeapStretches, MemoryTrail, MovedStretch, room_for};
use rustide_process_diagnostics::{SessionClock, SurvivalError, SurvivalEvent, SurvivedCollection};

use crate::{MemorySnapshotId, UnfollowedError, memory_profiler::ProfilerCore, memory_tools::RunningWatch};

/// How many stretches of collections can wait to be followed (MEMPROF-124).
const MAXIMUM_WAITING_STRETCHES: usize = 8_000_000;
/// How often whoever waits for the runtime looks whether that is still wanted.
const LOOK_INTERVAL: Duration = Duration::from_millis(50);

/// Follows the objects of the snapshots of one session through the garbage collections of the program (MEMPROF-044), on a thread of its own.
///
/// Dropping it ends the thread and what the runtime tells for it, and waits for neither.
#[derive(Debug)]
pub(crate) struct ObjectFollower {
    /// Where the thread takes its messages from. Everything else that sends some has only a weak reference, so that they end with this.
    messages: Arc<Sender<FollowerMessage>>,
}

/// The part of a snapshot that is being taken in following. Dropping it before [`Self::settle`] says that there is no snapshot.
#[derive(Debug)]
pub(crate) struct FollowedSnapshot {
    /// What follows the objects.
    follower: Arc<ObjectFollower>,
    /// The snapshot.
    id: MemorySnapshotId,
    /// Whether it is known where the objects of the snapshot are.
    is_settled: bool,
}

/// What the thread is told or asked.
enum FollowerMessage {
    /// A snapshot is about to be taken, and `oldest` is the first one that is still there. The answer comes when the runtime tells of its collections, or when
    /// it is known that it does not.
    Begin {
        /// The first snapshot that is still there.
        oldest: MemorySnapshotId,
        /// Where the answer goes.
        reply: Sender<()>,
    },
    /// The snapshot was taken.
    Settle {
        /// The snapshot.
        id: MemorySnapshotId,
        /// The number of its collection.
        collection: u32,
        /// The heap after that.
        stretches: HeapStretches,
    },
    /// There is no snapshot after all.
    GiveUp,
    /// The objects are not followed any more, for this reason.
    Stop(UnfollowedError),
    /// The watch with this number has told something.
    Survival(u64, SurvivalEvent),
    /// Somebody wants to know where the objects of one snapshot were at a later one.
    Trails {
        /// The older snapshot.
        from: MemorySnapshotId,
        /// The newer one.
        to: MemorySnapshotId,
        /// Where the answer goes.
        reply: Sender<TrailAnswer>,
    },
}

/// The trails from one snapshot to another, through all those between them.
type TrailAnswer = Result<Vec<Arc<MemoryTrail>>, UnfollowedError>;

/// The thread's state.
struct Following {
    /// What starts to listen to the runtime.
    core: Arc<ProfilerCore>,
    /// The number of the process.
    process_id: u32,
    /// The clock of the program.
    clock: SessionClock,
    /// What the watches send to.
    messages: Weak<Sender<FollowerMessage>>,
    /// The number of the last watch.
    watch_number: u64,
    /// What listens to the runtime now.
    watch: Option<RunningWatch>,
    /// Whether the runtime tells of its collections, or why it does not.
    listening: Result<bool, UnfollowedError>,
    /// Who waits until that is known.
    waiting_for_runtime: Vec<Sender<()>>,
    /// Whether a snapshot is being taken, so that it is not known which collections come before it.
    is_taking: bool,
    /// The collections that nobody was led through yet, in their order.
    collections: VecDeque<SurvivedCollection>,
    /// How many stretches these have, together with those on their way.
    waiting_stretches: Arc<AtomicUsize>,
    /// The snapshots whose collection was not told yet.
    unsettled: VecDeque<UnsettledSnapshot>,
    /// Where the objects of the last snapshot are.
    present: Option<PresentStep>,
    /// What is known of the way from each snapshot to the next.
    steps: BTreeMap<MemorySnapshotId, FinishedStep>,
    /// Who waits for trails.
    questions: Vec<(MemorySnapshotId, MemorySnapshotId, Sender<TrailAnswer>)>,
}

/// A snapshot that waits until the runtime has told its collection.
struct UnsettledSnapshot {
    /// The snapshot.
    id: MemorySnapshotId,
    /// The number of its collection.
    collection: u32,
    /// The heap after that.
    stretches: HeapStretches,
    /// Until when it waits.
    deadline: Instant,
}

/// The way from a snapshot on that no other one has ended yet.
struct PresentStep {
    /// The snapshot.
    from: MemorySnapshotId,
    /// Where its heap is, or why that is not known.
    memory: Result<FollowedMemory, UnfollowedError>,
}

/// The way from one snapshot to the next.
struct FinishedStep {
    /// The next one.
    to: MemorySnapshotId,
    /// Where everything went, or why that is not known.
    trail: Result<Arc<MemoryTrail>, UnfollowedError>,
}

impl ObjectFollower {
    /// Starts the thread that follows the objects of the process `process_id`. It asks nobody for anything before the first snapshot.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when it gives no thread.
    pub(crate) fn start(core: Arc<ProfilerCore>, process_id: u32, clock: SessionClock) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let messages = Arc::new(sender);
        let following = Following {
            core,
            process_id,
            clock,
            messages: Arc::downgrade(&messages),
            watch_number: 0,
            watch: None,
            listening: Err(UnfollowedError::Off),
            waiting_for_runtime: Vec::new(),
            is_taking: false,
            collections: VecDeque::new(),
            waiting_stretches: Arc::default(),
            unsettled: VecDeque::new(),
            present: None,
            steps: BTreeMap::new(),
            questions: Vec::new(),
        };
        thread::Builder::new().name("following objects".to_owned()).spawn(move || following.run(&receiver))?;
        Ok(Self { messages })
    }

    /// Ends the following for `reason`. What is known of the way between snapshots stays. Never waits.
    pub(crate) fn stop(&self, reason: UnfollowedError) {
        self.send(FollowerMessage::Stop(reason));
    }

    /// Returns where the objects of the snapshot `from` were at each later one up to `to`. Waits for the runtime, so this belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why that is not known.
    pub(crate) fn trails(&self, from: MemorySnapshotId, to: MemorySnapshotId, progress: &AnalysisProgress) -> TrailAnswer {
        let (reply, answer) = mpsc::channel();
        self.send(FollowerMessage::Trails { from, to, reply });
        wait_for(&answer, progress).unwrap_or(Err(UnfollowedError::Analysis { error: HeapSnapshotError::Canceled }))
    }

    /// Sends `message` to the thread, which is there as long as this is.
    fn send(&self, message: FollowerMessage) {
        if self.messages.send(message).is_err() {
            tracing::warn!("the thread that follows objects is gone");
        }
    }
}

impl FollowedSnapshot {
    /// Says that the snapshot `id` is about to be taken, while `oldest` is the first one that is still there, and waits until the runtime tells of its
    /// collections. When it does not, the snapshot is taken all the same.
    pub(crate) fn begin(follower: Arc<ObjectFollower>, id: MemorySnapshotId, oldest: MemorySnapshotId, progress: &AnalysisProgress) -> Self {
        let (reply, answer) = mpsc::channel();
        follower.send(FollowerMessage::Begin { oldest, reply });
        if wait_for(&answer, progress).is_none() {
            tracing::debug!("nobody waits any more until objects are followed");
        }
        Self { follower, id, is_settled: false }
    }

    /// Says that the snapshot has the heap `stretches` after the collection `collection`.
    pub(crate) fn settle(mut self, collection: u32, stretches: HeapStretches) {
        self.is_settled = true;
        self.follower.send(FollowerMessage::Settle { id: self.id, collection, stretches });
    }
}

impl Drop for FollowedSnapshot {
    fn drop(&mut self) {
        if !self.is_settled {
            self.follower.send(FollowerMessage::GiveUp);
        }
    }
}

impl fmt::Debug for FollowerMessage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The stretches can be millions.
        formatter.write_str(match self {
            Self::Begin { .. } => "Begin",
            Self::Settle { .. } => "Settle",
            Self::GiveUp => "GiveUp",
            Self::Stop(_) => "Stop",
            Self::Survival(..) => "Survival",
            Self::Trails { .. } => "Trails",
        })
    }
}

impl Following {
    /// Does what `messages` say until nobody can send any more.
    fn run(mut self, messages: &Receiver<FollowerMessage>) {
        loop {
            let message = match self.unsettled.front() {
                Some(unsettled) => messages.recv_timeout(unsettled.deadline.saturating_duration_since(Instant::now())),
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match message {
                Ok(message) => self.take(message),
                Err(RecvTimeoutError::Timeout) => self.break_off(&UnfollowedError::Untold),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.go_on();
        }
    }

    /// Takes in `message`.
    fn take(&mut self, message: FollowerMessage) {
        match message {
            FollowerMessage::Begin { oldest, reply } => {
                self.is_taking = true;
                self.steps.retain(|from, _| *from >= oldest);
                self.waiting_for_runtime.push(reply);
                if self.listening.is_err() {
                    self.listen();
                }
                self.answer_when_known();
            }
            FollowerMessage::Settle { id, collection, stretches } => {
                self.is_taking = false;
                let deadline = Instant::now() + self.core.tools.survival_limit;
                self.unsettled.push_back(UnsettledSnapshot { id, collection, stretches, deadline });
                if let Err(reason) = self.listening.clone() {
                    self.break_off(&reason);
                }
            }
            FollowerMessage::GiveUp => self.is_taking = false,
            FollowerMessage::Stop(reason) => self.break_off(&reason),
            FollowerMessage::Survival(number, event) => {
                if number == self.watch_number && self.listening.is_ok() {
                    self.take_survival(event);
                }
            }
            FollowerMessage::Trails { from, to, reply } => self.questions.push((from, to, reply)),
        }
    }

    /// Starts to listen to the runtime anew.
    fn listen(&mut self) {
        self.watch_number = self.watch_number.saturating_add(1);
        self.waiting_stretches = Arc::default();
        self.listening = Ok(false);
        let (number, messages, waiting) = (self.watch_number, Weak::clone(&self.messages), Arc::clone(&self.waiting_stretches));
        let tell = move |event| {
            let count = if let SurvivalEvent::Collected(collection) = &event { stretch_count(collection) } else { 0 };
            let is_too_much = waiting.fetch_add(count, Ordering::Relaxed).saturating_add(count) > MAXIMUM_WAITING_STRETCHES;
            let event = if is_too_much { SurvivalEvent::Ended(SurvivalError::TooMany { limit: MAXIMUM_WAITING_STRETCHES }) } else { event };
            // Without anybody who follows, the watch is ended at this moment too.
            if messages.upgrade().is_none_or(|messages| messages.send(FollowerMessage::Survival(number, event)).is_err()) {
                tracing::debug!("nobody follows the objects any more");
            }
        };
        self.watch = Some((self.core.tools.start_survival_watch)(self.process_id, &self.clock, Box::new(tell)));
    }

    /// Takes in what the present watch has told.
    fn take_survival(&mut self, event: SurvivalEvent) {
        match event {
            SurvivalEvent::Listening => {
                self.listening = Ok(true);
                self.answer_when_known();
            }
            SurvivalEvent::Collected(collection) => self.collections.push_back(collection),
            SurvivalEvent::Ended(error) => self.break_off(&UnfollowedError::Survival { error }),
        }
    }

    /// Answers whoever waits until the runtime tells of its collections, when it does or it is known that it does not.
    fn answer_when_known(&mut self) {
        if self.listening != Ok(false) {
            for reply in self.waiting_for_runtime.drain(..) {
                // Whoever has canceled the snapshot does not wait any more.
                let _is_heard: bool = reply.send(()).is_ok();
            }
        }
    }

    /// Ends the listening for `reason`, so that the way from the last snapshot to the next is not known.
    fn break_off(&mut self, reason: &UnfollowedError) {
        self.watch = None;
        self.listening = Err(reason.clone());
        self.collections.clear();
        if let Some(present) = self.present.as_mut().filter(|present| present.memory.is_ok()) {
            present.memory = Err(reason.clone());
        }
        while let Some(unsettled) = self.unsettled.pop_front() {
            self.begin_step(unsettled.id, Err(reason.clone()));
        }
        self.answer_when_known();
    }

    /// Settles the snapshots whose collections were told, follows the objects through the others, and answers what can be answered.
    fn go_on(&mut self) {
        while let Some(collection) = self.unsettled.front().map(|unsettled| unsettled.collection) {
            let Some(place) = self.collections.iter().position(|told| told.number == collection) else { return };
            for _ in 0..=place {
                self.follow_next();
            }
            if let Some(UnsettledSnapshot { id, stretches, .. }) = self.unsettled.pop_front() {
                let memory = FollowedMemory::new(&stretches, FollowedMemory::MAXIMUM_PIECES);
                self.begin_step(id, memory.map_err(|error| UnfollowedError::Analysis { error }));
            }
        }
        while !(self.is_taking || self.collections.is_empty()) {
            self.follow_next();
        }
        for (from, to, reply) in self.questions.split_off(0) {
            // Nobody waits any more for the answer to a comparison that was cleared.
            let _is_heard: bool = reply.send(self.trails_between(from, to)).is_ok();
        }
    }

    /// Leads the objects of the last snapshot through the next collection.
    fn follow_next(&mut self) {
        let Some(collection) = self.collections.pop_front() else { return };
        self.waiting_stretches.fetch_sub(stretch_count(&collection), Ordering::Relaxed);
        if let Some(present) = &mut self.present
            && let Ok(memory) = &mut present.memory
            && let Err(error) = follow(memory, &collection)
        {
            present.memory = Err(UnfollowedError::Analysis { error });
        }
    }

    /// Ends the way from the last snapshot at the snapshot `id`, and begins the one from there with `memory`.
    fn begin_step(&mut self, id: MemorySnapshotId, memory: Result<FollowedMemory, UnfollowedError>) {
        if let Some(PresentStep { from, memory }) = self.present.replace(PresentStep { from: id, memory }) {
            let trail = memory.and_then(|memory| memory.into_trail(&AnalysisProgress::default()).map_err(|error| UnfollowedError::Analysis { error }));
            self.steps.insert(from, FinishedStep { to: id, trail: trail.map(Arc::new) });
        }
    }

    /// Returns the trails from the snapshot `from` to the later one `to`.
    fn trails_between(&self, from: MemorySnapshotId, to: MemorySnapshotId) -> TrailAnswer {
        let (mut trails, mut present) = (Vec::new(), from);
        while present < to {
            // A snapshot that was taken while nobody followed the objects is on no way.
            let step = self.steps.get(&present).ok_or(UnfollowedError::Off)?;
            trails.push(step.trail.clone()?);
            present = step.to;
        }
        if present == to { Ok(trails) } else { Err(UnfollowedError::Off) }
    }
}

/// Leads `memory` through `collection`.
fn follow(memory: &mut FollowedMemory, collection: &SurvivedCollection) -> Result<(), HeapSnapshotError> {
    let mut looked_at = room_for(collection.collected.len())?;
    looked_at.extend(collection.collected.iter().map(|told| (told.start.get(), told.length)));
    let mut survivors = room_for(collection.survivors.len())?;
    survivors.extend(collection.survivors.iter().map(|told| MovedStretch { from: told.from.get(), to: told.to.get(), length: told.length }));
    let progress = AnalysisProgress::default();
    memory.follow(&CollectionOutcome::new(&looked_at, survivors, &progress)?, &progress)
}

/// Returns how many stretches `collection` has.
const fn stretch_count(collection: &SurvivedCollection) -> usize {
    collection.collected.len().saturating_add(collection.survivors.len())
}

/// Waits for `answer`, or returns `None` when `progress` is canceled or nobody will answer.
fn wait_for<Answer>(answer: &Receiver<Answer>, progress: &AnalysisProgress) -> Option<Answer> {
    while !progress.is_canceled() {
        match answer.recv_timeout(LOOK_INTERVAL) {
            Ok(answer) => return Some(answer),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}
