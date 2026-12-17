//! The [`SolutionLoad`] type.

use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout},
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_host_protocol::{EvaluateProjectsRequest, RequestId};

use crate::{HostLaunchOptions, SolutionFile, SolutionLoadEvent, WorkspaceError, host_session::run_host_session};

/// A solution being loaded in the background: the solution file is read, then the language host evaluates its
/// projects. Progress arrives as [`SolutionLoadEvent`] values. Dropping the load stops it and ends the host.
#[derive(Debug)]
pub struct SolutionLoad {
    /// Where the load's events arrive.
    events: Receiver<SolutionLoadEvent>,
    /// The language host process, once started, so that dropping the load can end it.
    host: Arc<Mutex<Option<Child>>>,
}

impl SolutionLoad {
    /// Starts loading the solution at `solution_path` on a background thread, with the language host `options`
    /// describe.
    pub fn start(solution_path: PathBuf, options: HostLaunchOptions) -> Self {
        let (sender, events) = async_channel::unbounded();
        let host = Arc::new(Mutex::new(None));
        let thread_host = Arc::clone(&host);
        let spawned = thread::Builder::new().name("solution load".to_owned()).spawn(move || load_solution(&solution_path, &options, &sender, &thread_host));
        if let Err(error) = spawned {
            tracing::error!(%error, "cannot start the solution load thread");
        }
        Self { events, host }
    }

    /// Returns the receiver of the load's events.
    pub const fn events(&self) -> &Receiver<SolutionLoadEvent> {
        &self.events
    }
}

impl Drop for SolutionLoad {
    fn drop(&mut self) {
        if let Some(mut child) = self.host.lock().take()
            && let Err(error) = child.kill()
        {
            tracing::debug!(%error, "the language host had already exited");
        }
    }
}

/// Reads the solution, starts the host and forwards its reports, sending every outcome to `events`.
fn load_solution(solution_path: &Path, options: &HostLaunchOptions, events: &Sender<SolutionLoadEvent>, host: &Mutex<Option<Child>>) {
    let solution = match SolutionFile::read(solution_path) {
        Ok(solution) => solution,
        Err(error) => {
            send(events, SolutionLoadEvent::Failed(error));
            return;
        }
    };
    let project_paths = solution.project_paths();
    let solution_folder = solution.folder().to_string_lossy().into_owned();
    send(events, SolutionLoadEvent::SolutionRead(solution));
    if project_paths.is_empty() {
        send(events, SolutionLoadEvent::Finished);
        return;
    }
    let outcome = start_host(options, host).and_then(|(stdout, stdin)| {
        let request = EvaluateProjectsRequest {
            request_id: RequestId::new(1),
            solution_folder,
            project_paths: project_paths.iter().map(|path| path.to_string_lossy().into_owned()).collect(),
        };
        run_host_session(BufReader::new(stdout), stdin, request, events)
    });
    if let Some(mut child) = host.lock().take()
        && let Err(error) = child.kill()
    {
        tracing::debug!(%error, "the language host had already exited");
    }
    send(events, outcome.map_or_else(SolutionLoadEvent::Failed, |()| SolutionLoadEvent::Finished));
}

/// Starts the host, keeps its process in `host`, forwards its standard error to the log, and returns its standard
/// output and input.
fn start_host(options: &HostLaunchOptions, host: &Mutex<Option<Child>>) -> Result<(ChildStdout, ChildStdin), WorkspaceError> {
    let mut child = options.command().spawn().map_err(|error| WorkspaceError::HostStartFailed {
        reason: format!("{} {}: {error}", options.dotnet_path().display(), options.host_assembly_path().display()),
    })?;
    let streams = (child.stdout.take(), child.stdin.take(), child.stderr.take());
    *host.lock() = Some(child);
    let (Some(stdout), Some(stdin), Some(stderr)) = streams else {
        return Err(WorkspaceError::HostStartFailed { reason: "the host's standard streams are not available".to_owned() });
    };
    let logged = thread::Builder::new().name("language host log".to_owned()).spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            tracing::debug!(target: "language_host", "{line}");
        }
    });
    if let Err(error) = logged {
        tracing::warn!(%error, "cannot read the language host's log");
    }
    Ok((stdout, stdin))
}

/// Sends `event`, logging when nobody listens any more.
fn send(events: &Sender<SolutionLoadEvent>, event: SolutionLoadEvent) {
    if events.send_blocking(event).is_err() {
        tracing::debug!("a solution load event was dropped because nobody listens");
    }
}
