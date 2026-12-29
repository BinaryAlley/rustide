//! The [`AllocationWatch`] type.

use std::{
    cell::RefCell,
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    AllocationEvent, ProcessDiagnosticsError, SessionClock,
    allocation_limits::AllocationLimits,
    allocation_telling::AllocationTelling,
    diagnostics_message::{allocations_request, methods_request},
    measured_process::{MeasuredProcess, RunningProcess},
    method_telling::MethodTelling,
    runtime_access::{RuntimeAccess, TellingRuntime},
    runtime_stream::RuntimeStream,
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// Where the events of a watch go. It returns whether samples have calls whose methods are not known.
type Tell = Arc<dyn Fn(AllocationEvent) -> bool + Send + Sync>;

/// Listens to what a running .NET program allocates, and to the names of its methods (MEMPROF-097, MEMPROF-098).
///
/// This happens on two threads of its own. Dropping the handle ends it: the runtime is told to stop, and no event follows but those that are being told at that
/// moment. Nothing here waits for the threads.
#[must_use = "dropping it ends the watch"]
pub struct AllocationWatch {
    /// Whether anybody wants to know.
    is_wanted: Arc<AtomicBool>,
    /// The clock that the threads wait on.
    clock: SessionClock,
}

/// What the threads of a watch work with.
#[derive(Clone)]
struct Watching {
    /// Whether anybody wants to know.
    is_wanted: Arc<AtomicBool>,
    /// Whether samples have calls whose methods are not known.
    has_unknown_methods: Arc<AtomicBool>,
    /// The clock of the session.
    clock: SessionClock,
    /// How long to wait for what.
    limits: AllocationLimits,
    /// Where the events go.
    tell: Tell,
}

/// A stream that the runtime was asked to stop.
struct Stopping<'watch> {
    /// When that was.
    since: Instant,
    /// The connection over which it was asked, which stays open until the runtime has done it.
    _request: Option<RuntimeStream<'watch>>,
}

impl AllocationWatch {
    /// Starts to listen to the process with the number `process_id`, and returns at once. `tell` is called on other threads, also on two at the same time: with
    /// [`Listening`](AllocationEvent::Listening) first and with [`Ended`](AllocationEvent::Ended) when it cannot go on. It returns whether samples have calls
    /// whose methods are not known, so that the runtime is asked for all of its methods again after a while.
    pub fn start(process_id: u32, clock: &SessionClock, tell: impl Fn(AllocationEvent) -> bool + Send + Sync + 'static) -> Self {
        Self::start_with(clock, AllocationLimits::default(), tell, move || {
            let process = RunningProcess::find(process_id)?;
            Some(Arc::new(process))
        })
    }

    /// Starts to listen to the process that `find` returns, within `limits`.
    pub(crate) fn start_with(
        clock: &SessionClock,
        limits: AllocationLimits,
        tell: impl Fn(AllocationEvent) -> bool + Send + Sync + 'static,
        find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>> + Send + 'static,
    ) -> Self {
        let watching =
            Watching { is_wanted: Arc::new(AtomicBool::new(true)), has_unknown_methods: Arc::default(), clock: clock.clone(), limits, tell: Arc::new(tell) };
        let (watch, reserve) = (Self { is_wanted: Arc::clone(&watching.is_wanted), clock: clock.clone() }, watching.clone());
        if let Err(error) = thread::Builder::new().name("allocations".to_owned()).spawn(move || watching.run(find)) {
            reserve.tell(AllocationEvent::Ended(ProcessDiagnosticsError::NoThread { reason: error.to_string() }));
        }
        watch
    }
}

impl fmt::Debug for AllocationWatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("AllocationWatch").field("is_wanted", &self.is_wanted).finish_non_exhaustive()
    }
}

impl Drop for AllocationWatch {
    fn drop(&mut self) {
        self.is_wanted.store(false, Ordering::Relaxed);
        self.clock.wake();
    }
}

impl Watching {
    /// Listens until something ends it, and tells what that was if anybody wants to know.
    fn run(self, find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>>) {
        let end = find().map_or(Err(ProcessDiagnosticsError::RuntimeStopped), |process| self.listen(&process));
        if let Err(error) = end {
            self.tell(AllocationEvent::Ended(error));
        }
        // The names are of no use without the allocations.
        self.is_wanted.store(false, Ordering::Relaxed);
        self.clock.wake();
    }

    /// Asks the runtime of `process` for its allocations and reads what it tells, until nobody wants to know any more.
    fn listen(&self, process: &Arc<dyn MeasuredProcess>) -> Result<(), ProcessDiagnosticsError> {
        let access = self.access(process.as_ref());
        let Some(mut runtime) = self.ask(access, &allocations_request())? else {
            return if access.is_wanted() { Err(ProcessDiagnosticsError::RuntimeStopped) } else { Ok(()) };
        };
        self.tell(AllocationEvent::Listening);
        let (naming, named) = (self.clone(), Arc::clone(process));
        if let Err(error) = thread::Builder::new().name("method names".to_owned()).spawn(move || naming.name_methods(named.as_ref())) {
            self.tell(AllocationEvent::MethodsEnded(ProcessDiagnosticsError::NoThread { reason: error.to_string() }));
        }
        let end = self.read_allocations(&mut runtime);
        access.stop(runtime);
        match end {
            TraceEnd::Unwanted => Ok(()),
            TraceEnd::Finished | TraceEnd::Closed | TraceEnd::Late => Err(ProcessDiagnosticsError::RuntimeStopped),
            TraceEnd::Unreadable(problem) => Err(ProcessDiagnosticsError::Unreadable { problem }),
        }
    }

    /// Reads and tells the allocations of `runtime`, and returns why there are no more.
    fn read_allocations(&self, runtime: &mut TellingRuntime<'_>) -> TraceEnd {
        let (mut telling, begin) = (AllocationTelling::default(), runtime.begin);
        let mut reader = TraceObjectReader::new(|buffer: &mut [u8]| runtime.stream.read(buffer, || false));
        loop {
            let taken = reader.next_object().and_then(|object| telling.take(&object));
            if telling.take_change() {
                self.tell(AllocationEvent::ChosenAtRandom);
            }
            let now = Instant::now();
            let told = telling.take_told(|since_start| {
                let instant = begin.checked_add(since_start).map_or(now, |instant| instant.min(now));
                self.clock.moment_at(instant).session_time
            });
            if !told.is_empty() {
                self.tell(AllocationEvent::Allocated(told));
            }
            if let Err(end) = taken {
                return end;
            }
        }
    }

    /// Tells the names of the methods of `process`, until nobody wants to know any more or the process ends.
    fn name_methods(&self, process: &dyn MeasuredProcess) {
        let access = self.access(process);
        // The first stream is stopped at once, which names everything that was compiled before.
        let mut pause = Duration::ZERO;
        loop {
            match self.ask(access, &methods_request()).and_then(|runtime| runtime.map_or(Ok(false), |runtime| self.read_methods(access, runtime, pause))) {
                Ok(true) => self.tell(AllocationEvent::MethodsComplete),
                Ok(false) => return,
                Err(error) => return self.tell(AllocationEvent::MethodsEnded(error)),
            }
            pause = if pause.is_zero() { self.limits.first_pause } else { pause.saturating_mul(2).min(self.limits.longest_pause) };
        }
    }

    /// Reads and tells the methods of `runtime`. After `pause`, as soon as there are calls whose methods are not known, it is stopped, so that it tells all
    /// methods that it has. Returns whether it did, and `false` when the process has ended or nobody wants to know any more.
    fn read_methods<'watch>(
        &self,
        access: RuntimeAccess<'watch>,
        mut runtime: TellingRuntime<'watch>,
        pause: Duration,
    ) -> Result<bool, ProcessDiagnosticsError> {
        let (session, stopping) = (runtime.session, RefCell::new(None::<Stopping<'watch>>));
        let mut telling = MethodTelling::default();
        let mut reader = TraceObjectReader::new(|buffer: &mut [u8]| {
            runtime.stream.read(buffer, || {
                let mut stopping = stopping.borrow_mut();
                if let Some(stopping) = stopping.as_ref() {
                    return stopping.since.elapsed() > self.limits.methods_limit;
                }
                if pause.is_zero() || (runtime.begin.elapsed() >= pause && self.has_unknown_methods.load(Ordering::Relaxed)) {
                    *stopping = Some(Stopping { since: Instant::now(), _request: access.ask_to_stop(session) });
                }
                false
            })
        });
        let end = loop {
            let taken = reader.next_object().and_then(|object| telling.take(&object));
            let told = telling.take_told();
            if !told.is_empty() {
                self.tell(AllocationEvent::MethodsTold(told));
            }
            if let Err(end) = taken {
                break end;
            }
        };
        drop(reader);
        let was_stopped = stopping.borrow().is_some();
        if !was_stopped {
            access.stop(runtime);
        }
        match end {
            TraceEnd::Finished => Ok(was_stopped),
            // The stream with the allocations says why, if anybody has to know.
            TraceEnd::Closed | TraceEnd::Unwanted => Ok(false),
            TraceEnd::Late => Err(ProcessDiagnosticsError::NoAnswer { limit: self.limits.methods_limit }),
            TraceEnd::Unreadable(problem) => Err(ProcessDiagnosticsError::Unreadable { problem }),
        }
    }

    /// Sends `request` until the runtime answers, or returns `None` when the process has ended or nobody wants to know any more.
    fn ask<'watch>(&self, access: RuntimeAccess<'watch>, request: &[u8]) -> Result<Option<TellingRuntime<'watch>>, ProcessDiagnosticsError> {
        let deadline = self.clock.session_time().saturating_add(self.limits.begin_limit);
        access.ask_until_answered(request, deadline, self.limits.begin_limit)
    }

    /// Returns the way to the runtime of `process`.
    fn access<'watch>(&'watch self, process: &'watch dyn MeasuredProcess) -> RuntimeAccess<'watch> {
        RuntimeAccess { process, is_wanted: &self.is_wanted, clock: &self.clock, limits: self.limits.access }
    }

    /// Tells `event`, if anybody still wants to know.
    fn tell(&self, event: AllocationEvent) {
        if self.is_wanted.load(Ordering::Relaxed) {
            self.has_unknown_methods.store((self.tell)(event), Ordering::Relaxed);
        }
    }
}
