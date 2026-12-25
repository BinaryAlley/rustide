//! The [`BreakpointStore`] type.

use std::path::{Path, PathBuf};

use futures_channel::oneshot;
use gpui::{App, AppContext as _};
use rustide_workspace::{BreakpointsFile, BreakpointsFileError, KeptBreakpoints};

/// Reads and writes the file of the breakpoints on a background thread, one after the other, so that what was written last is what is read next and what stays
/// (BREAKPOINT-017).
#[derive(Debug, Clone)]
pub(crate) struct BreakpointStore {
    /// Takes what is to be done.
    requests: async_channel::Sender<StoreRequest>,
}

/// The breakpoints and groups of a solution, or why they are not known.
pub(crate) type ReadBreakpoints = Result<KeptBreakpoints, BreakpointsFileError>;

/// The file, with what waits until it can be used.
#[derive(Debug)]
struct WaitingFile {
    /// The file.
    file: BreakpointsFile,
    /// What could not be added yet, in order.
    waiting: Vec<WaitingBreakpoints>,
}

/// Breakpoints that could not be added to those of their solution yet.
#[derive(Debug)]
struct WaitingBreakpoints {
    /// The solution file.
    solution_path: PathBuf,
    /// What is to be added.
    set: KeptBreakpoints,
    /// Why it could not be.
    failure: BreakpointsFileError,
}

/// Something to do with the file.
#[derive(Debug)]
enum StoreRequest {
    /// Reads the breakpoints and groups of a solution.
    Read {
        /// The solution file.
        solution_path: PathBuf,
        /// Gets them, or why they are not known.
        answer: oneshot::Sender<ReadBreakpoints>,
    },
    /// Adds breakpoints and groups to those of a solution, which nobody knows here.
    Add {
        /// The solution file.
        solution_path: PathBuf,
        /// What is added.
        set: KeptBreakpoints,
    },
    /// Writes the breakpoints and groups of a solution.
    Write {
        /// The solution file.
        solution_path: PathBuf,
        /// All of them.
        kept: KeptBreakpoints,
    },
    /// Tells when everything before it is done.
    Finish {
        /// Is told.
        answer: oneshot::Sender<()>,
    },
}

impl BreakpointStore {
    /// Creates the store with its file in `folder`.
    pub(crate) fn new(folder: PathBuf, app: &App) -> Self {
        let (sender, requests) = async_channel::unbounded();
        let mut file = WaitingFile { file: BreakpointsFile::new(folder), waiting: Vec::new() };
        app.background_spawn(async move {
            while let Ok(request) = requests.recv().await {
                file.do_request(request);
            }
        })
        .detach();
        Self { requests: sender }
    }

    /// Reads the breakpoints and groups of the solution at `solution_path`. What is returned gets them.
    pub(crate) fn read(&self, solution_path: PathBuf) -> oneshot::Receiver<ReadBreakpoints> {
        let (answer, breakpoints) = oneshot::channel();
        self.ask(StoreRequest::Read { solution_path, answer });
        breakpoints
    }

    /// Writes `kept` as all the breakpoints and groups of the solution at `solution_path`.
    pub(crate) fn write(&self, solution_path: PathBuf, kept: KeptBreakpoints) {
        self.ask(StoreRequest::Write { solution_path, kept });
    }

    /// Adds `set` to the breakpoints and groups that the file has for the solution at `solution_path`. While that fails it is tried again before everything
    /// that is asked later.
    pub(crate) fn add(&self, solution_path: PathBuf, set: KeptBreakpoints) {
        self.ask(StoreRequest::Add { solution_path, set });
    }

    /// Returns what is told when everything asked so far is done.
    pub(crate) fn finish(&self) -> oneshot::Receiver<()> {
        let (answer, finished) = oneshot::channel();
        self.ask(StoreRequest::Finish { answer });
        finished
    }

    /// Lines `request` up behind the others.
    fn ask(&self, request: StoreRequest) {
        if self.requests.try_send(request).is_err() {
            tracing::warn!("the breakpoints cannot be read or kept, because Rustide is ending");
        }
    }
}

impl WaitingFile {
    /// Adds what waits, and then does `request`. Whoever asked may be gone by then, which is no failure.
    fn do_request(&mut self, request: StoreRequest) {
        self.waiting.retain_mut(|waiting| match self.file.add(&waiting.solution_path, &waiting.set) {
            Ok(()) => false,
            Err(failure) => {
                waiting.failure = failure;
                true
            }
        });
        match request {
            StoreRequest::Read { solution_path, answer } => drop(answer.send(self.read(&solution_path))),
            StoreRequest::Add { solution_path, set } => {
                if let Err(failure) = self.file.add(&solution_path, &set) {
                    tracing::warn!(error = %failure, "the breakpoints of the solution could not be kept yet");
                    self.waiting.push(WaitingBreakpoints { solution_path, set, failure });
                }
            }
            StoreRequest::Write { solution_path, kept } => {
                if let Err(error) = self.file.write(&solution_path, &kept) {
                    tracing::warn!(%error, "the breakpoints of the solution could not be kept");
                }
            }
            StoreRequest::Finish { answer } => drop(answer.send(())),
        }
    }

    /// Reads the breakpoints and groups of the solution at `solution_path`. They are not known while some of them wait.
    fn read(&self, solution_path: &Path) -> ReadBreakpoints {
        match self.waiting.iter().find(|waiting| waiting.solution_path == solution_path) {
            Some(waiting) => Err(waiting.failure.clone()),
            None => self.file.read(solution_path),
        }
    }
}
