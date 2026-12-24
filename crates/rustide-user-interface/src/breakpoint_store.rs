//! The [`BreakpointStore`] type.

use std::path::PathBuf;

use futures_channel::oneshot;
use gpui::{App, AppContext as _};
use rustide_workspace::{BreakpointsFile, KeptBreakpoints};

/// Reads and writes the file of the breakpoints on a background thread, one after the other, so that what was written last is what is read next and what stays
/// (BREAKPOINT-017).
#[derive(Debug, Clone)]
pub(crate) struct BreakpointStore {
    /// Takes what is to be done.
    requests: async_channel::Sender<StoreRequest>,
}

/// Something to do with the file.
#[derive(Debug)]
enum StoreRequest {
    /// Reads the breakpoints and groups of a solution.
    Read {
        /// The solution file.
        solution_path: PathBuf,
        /// Gets them, or none when they cannot be read.
        answer: oneshot::Sender<KeptBreakpoints>,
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
        let file = BreakpointsFile::new(folder);
        app.background_spawn(async move {
            while let Ok(request) = requests.recv().await {
                do_request(&file, request);
            }
        })
        .detach();
        Self { requests: sender }
    }

    /// Reads the breakpoints and groups of the solution at `solution_path`. What is returned gets them.
    pub(crate) fn read(&self, solution_path: PathBuf) -> oneshot::Receiver<KeptBreakpoints> {
        let (answer, breakpoints) = oneshot::channel();
        self.ask(StoreRequest::Read { solution_path, answer });
        breakpoints
    }

    /// Writes `kept` as all the breakpoints and groups of the solution at `solution_path`.
    pub(crate) fn write(&self, solution_path: PathBuf, kept: KeptBreakpoints) {
        self.ask(StoreRequest::Write { solution_path, kept });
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

/// Does `request` with `file`. Whoever asked may be gone by then, which is no failure.
fn do_request(file: &BreakpointsFile, request: StoreRequest) {
    match request {
        StoreRequest::Read { solution_path, answer } => {
            let read = file.read(&solution_path).inspect_err(|error| tracing::warn!(%error, "the breakpoints of the solution are not known"));
            drop(answer.send(read.unwrap_or_default()));
        }
        StoreRequest::Write { solution_path, kept } => {
            if let Err(error) = file.write(&solution_path, &kept) {
                tracing::warn!(%error, "the breakpoints of the solution could not be kept");
            }
        }
        StoreRequest::Finish { answer } => drop(answer.send(())),
    }
}
