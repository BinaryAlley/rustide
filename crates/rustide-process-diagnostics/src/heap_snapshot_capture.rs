//! The [`HeapSnapshotCapture`] type.

use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use rustide_platform::free_space;

use crate::{
    HeapSnapshotError, HeapSnapshotEvents, ProcessDiagnosticsError, SessionClock,
    drive_space::DriveSpace,
    heap_snapshot_limits::HeapSnapshotLimits,
    heap_snapshot_reporter::{HeapSnapshotReporter, SharedHeapSnapshot},
    heap_snapshot_taker::HeapSnapshotTaker,
    measured_process::{MeasuredProcess, RunningProcess},
};

/// A snapshot that is taken of the heap of a running .NET program, by asking the program's own runtime for it (MEMPROF-110).
///
/// The runtime collects what nobody holds any more and then tells its objects, for which the program stands still. This happens on a thread of its own, and
/// what is told goes into a file, so that it takes little memory however large the heap is. Dropping the handle cancels a snapshot that is not finished: the
/// runtime is told to stop, no event follows, and no file stays. Nothing here waits for the thread.
#[derive(Debug)]
#[must_use = "dropping it cancels the snapshot"]
pub struct HeapSnapshotCapture {
    /// What tells the thread whether the snapshot is wanted.
    shared: Arc<SharedHeapSnapshot>,
    /// Ends the events. It does not keep them from ending by themselves.
    signal: async_channel::WeakSender<()>,
    /// The clock that the thread waits on.
    clock: SessionClock,
}

impl HeapSnapshotCapture {
    /// After how many written bytes the drive is asked again how much is free.
    pub const FREE_SPACE_INTERVAL: u64 = 64 * 1024 * 1024;
    /// How many bytes have to be free on the drive of the file, before a snapshot and all the time while it is taken (MEMPROF-107).
    pub const MINIMUM_FREE_SPACE: u64 = 1024 * 1024 * 1024;

    /// Starts to take a snapshot of the process with the number `process_id` into a file at `path`, and returns the events that tell how it goes on. Returns
    /// at once.
    ///
    /// There must be no file at `path` yet, while its folder must be there. Whoever controls the program pauses the `clock` when the program pauses, so that a
    /// pause does not count against the runtime (MEMPROF-039). While another
    /// snapshot of the same process is being taken, the runtime names no type a second time.
    ///
    /// Everything that does not work is told as [`Failed`](crate::HeapSnapshotEvent::Failed).
    pub fn start(process_id: u32, clock: &SessionClock, path: PathBuf) -> (Self, HeapSnapshotEvents) {
        Self::start_with(clock, HeapSnapshotLimits::default(), path, free_space, move || {
            let process = RunningProcess::find(process_id)?;
            Some(Arc::new(process))
        })
    }

    /// Starts to take a snapshot of the process that `find` returns, within `limits`. The drive has as many bytes free as `free_space` says, which is called
    /// with the folder of `path`. Both are called on the thread of the snapshot.
    pub(crate) fn start_with(
        clock: &SessionClock,
        limits: HeapSnapshotLimits,
        path: PathBuf,
        free_space: impl FnMut(&Path) -> io::Result<u64> + Send + 'static,
        find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>> + Send + 'static,
    ) -> (Self, HeapSnapshotEvents) {
        let shared = Arc::new(SharedHeapSnapshot::new());
        let (signal, receiver) = async_channel::bounded(1);
        let capture = Self { shared: Arc::clone(&shared), signal: signal.downgrade(), clock: clock.clone() };
        let (presence, gone) = async_channel::bounded(1);
        let events = HeapSnapshotEvents::new(Arc::clone(&shared), receiver, gone);
        let reporter = HeapSnapshotReporter::new(shared, signal);
        let space = DriveSpace::new(&path, &limits, Box::new(free_space));
        let taker = HeapSnapshotTaker { reporter: reporter.clone(), clock: clock.clone(), limits };
        let work = move || {
            taker.run(path, space, find);
            drop(presence);
        };
        if let Err(error) = thread::Builder::new().name("heap snapshot".to_owned()).spawn(work) {
            let error = ProcessDiagnosticsError::NoThread { reason: error.to_string() };
            reporter.report_outcome(Err(HeapSnapshotError::Runtime { error }));
        }
        (capture, events)
    }
}

impl HeapSnapshotCapture {
    /// Cancels the snapshot if it is not finished, as dropping this does, and returns at once.
    ///
    /// Only an outcome that nobody has read stays until this is dropped. With it goes a file, and deleting that waits for the drive. So a thread that may not
    /// wait cancels, and leaves the dropping to another.
    pub fn cancel(&self) {
        self.shared.stop();
        self.wake_all();
    }

    /// Wakes whoever waits for something that a canceled snapshot does not bring any more.
    fn wake_all(&self) {
        if let Some(signal) = self.signal.upgrade() {
            signal.close();
        }
        self.clock.wake();
    }
}

impl Drop for HeapSnapshotCapture {
    fn drop(&mut self) {
        self.shared.cancel();
        self.wake_all();
    }
}
