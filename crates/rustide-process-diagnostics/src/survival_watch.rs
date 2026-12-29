//! The [`SurvivalWatch`] type.

use std::{
    cell::{Cell, RefCell},
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

use crate::{
    ProcessDiagnosticsError, SessionClock, SurvivalError, SurvivalEvent,
    diagnostics_message::survival_request,
    measured_process::{MeasuredProcess, RunningProcess},
    runtime_access::{RuntimeAccess, TellingRuntime},
    survival_end::SurvivalEnd,
    survival_limits::SurvivalLimits,
    survival_telling::SurvivalTelling,
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// Where the events of a watch go. It is called on the thread of the watch.
type Tell = Arc<dyn Fn(SurvivalEvent) + Send + Sync>;

/// Listens to which objects survive the garbage collections of a running .NET program and where they go (MEMPROF-044).
///
/// This happens on a thread of its own. Dropping the handle ends it: the runtime is told to stop, and no event follows but one that is being told at that
/// moment. Nothing here waits for the thread.
#[must_use = "dropping it ends the watch"]
pub struct SurvivalWatch {
    /// Whether anybody wants to know.
    is_wanted: Arc<AtomicBool>,
    /// The clock that the thread waits on.
    clock: SessionClock,
}

/// What the thread of a watch works with.
struct Watching {
    /// Whether anybody wants to know.
    is_wanted: Arc<AtomicBool>,
    /// The clock of the session.
    clock: SessionClock,
    /// How long to wait for what, and how much there can be.
    limits: SurvivalLimits,
    /// Where the events go.
    tell: Tell,
}

impl SurvivalWatch {
    /// Starts to listen to the process with the number `process_id`, and returns at once. `tell` is called on another thread: with
    /// [`Listening`](SurvivalEvent::Listening) first, then with each collection, and at last with [`Ended`](SurvivalEvent::Ended). It may block for a moment,
    /// but the runtime drops events when nobody takes them for long.
    ///
    /// Whoever controls the program pauses the `clock` when the program pauses, so that a pause does not count against the runtime.
    pub fn start(process_id: u32, clock: &SessionClock, tell: impl Fn(SurvivalEvent) + Send + Sync + 'static) -> Self {
        Self::start_with(clock, SurvivalLimits::default(), tell, move || {
            let process = RunningProcess::find(process_id)?;
            Some(Arc::new(process))
        })
    }

    /// Starts to listen to the process that `find` returns, within `limits`.
    pub(crate) fn start_with(
        clock: &SessionClock,
        limits: SurvivalLimits,
        tell: impl Fn(SurvivalEvent) + Send + Sync + 'static,
        find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>> + Send + 'static,
    ) -> Self {
        let (is_wanted, tell): (_, Tell) = (Arc::new(AtomicBool::new(true)), Arc::new(tell));
        let watching = Watching { is_wanted: Arc::clone(&is_wanted), clock: clock.clone(), limits, tell: Arc::clone(&tell) };
        if let Err(error) = thread::Builder::new().name("surviving objects".to_owned()).spawn(move || watching.run(find)) {
            let error = ProcessDiagnosticsError::NoThread { reason: error.to_string() };
            tell(SurvivalEvent::Ended(SurvivalError::Runtime { error }));
        }
        Self { is_wanted, clock: clock.clone() }
    }
}

impl fmt::Debug for SurvivalWatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("SurvivalWatch").field("is_wanted", &self.is_wanted).finish_non_exhaustive()
    }
}

impl Drop for SurvivalWatch {
    fn drop(&mut self) {
        self.is_wanted.store(false, Ordering::Relaxed);
        self.clock.wake();
    }
}

impl Watching {
    /// Listens until something ends it, and tells what that was if anybody wants to know.
    fn run(self, find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>>) {
        let end = match find() {
            Some(process) => self.listen(process.as_ref()),
            None => Err(TraceEnd::Closed.into()),
        };
        if let Err(error) = end.map_err(SurvivalEnd::into_error)
            && let Some(error) = error
        {
            self.tell(SurvivalEvent::Ended(error));
        }
    }

    /// Asks the runtime of `process` for its collections and reads what it tells.
    fn listen(&self, process: &dyn MeasuredProcess) -> Result<(), SurvivalEnd> {
        let access = RuntimeAccess { process, is_wanted: &self.is_wanted, clock: &self.clock, limits: self.limits.access };
        let deadline = self.clock.session_time().saturating_add(self.limits.begin_limit);
        let mut runtime = match access.ask_until_answered(&survival_request(), deadline, self.limits.begin_limit) {
            Ok(Some(runtime)) => runtime,
            Ok(None) if access.is_wanted() => return Err(TraceEnd::Closed.into()),
            Ok(None) => return Err(TraceEnd::Unwanted.into()),
            Err(error) => return Err(SurvivalError::Runtime { error }.into()),
        };
        self.tell(SurvivalEvent::Listening);
        let result = self.read(&mut runtime);
        access.stop(runtime);
        result
    }

    /// Reads what `runtime` tells until it ends.
    fn read(&self, runtime: &mut TellingRuntime<'_>) -> Result<(), SurvivalEnd> {
        let telling = RefCell::new(SurvivalTelling::new(&self.limits));
        // What is wrong with the events that were there when nothing had come for a while.
        let failure = Cell::new(None);
        let mut reader = TraceObjectReader::new(|buffer: &mut [u8]| {
            let (quiet_since, is_settled) = (Instant::now(), Cell::new(false));
            runtime.stream.read(buffer, || {
                if !is_settled.get() && quiet_since.elapsed() >= self.limits.quiet_time {
                    is_settled.set(true);
                    failure.set(self.settle_all(&telling).err());
                }
                let present = failure.take();
                let has_failed = present.is_some();
                failure.set(present);
                has_failed
            })
        });
        loop {
            let object = match reader.next_object() {
                Ok(object) => object,
                Err(TraceEnd::Late) => return Err(failure.take().unwrap_or(SurvivalEnd::Stream(TraceEnd::Late))),
                Err(TraceEnd::Unwanted) => return Err(TraceEnd::Unwanted.into()),
                Err(end) => {
                    self.settle_all(&telling)?;
                    return Err(end.into());
                }
            };
            let taken = telling.borrow_mut().take(&object);
            self.tell_finished(&telling);
            taken?;
        }
    }

    /// Takes note that everything is there that has happened so far, and tells the collections that this completes.
    fn settle_all(&self, telling: &RefCell<SurvivalTelling>) -> Result<(), SurvivalEnd> {
        let settled = telling.borrow_mut().settle_all();
        self.tell_finished(telling);
        settled
    }

    /// Tells the collections of `telling` that are complete.
    fn tell_finished(&self, telling: &RefCell<SurvivalTelling>) {
        let finished = telling.borrow_mut().take_finished();
        for collection in finished {
            self.tell(SurvivalEvent::Collected(collection));
        }
    }

    /// Tells `event`, if anybody still wants to know.
    fn tell(&self, event: SurvivalEvent) {
        if self.is_wanted.load(Ordering::Relaxed) {
            (self.tell)(event);
        }
    }
}
