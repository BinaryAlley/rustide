//! The [`SolutionLoad`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_host_protocol::{EvaluateProjectsRequest, RequestId};
use rustide_platform::{PathDestination, PathSet, ProcessTree};

use crate::{
    EvaluationClearance, HostConnection, HostLaunchOptions, SolutionFile, SolutionLoadEvent, WorkspaceError,
    host_connection::end_host,
    host_session::run_host_session,
    save_finisher::{SaveFinisher, has_unfinished_save},
};

/// A solution being loaded in the background: the solution file is read, then the language host evaluates its
/// projects. Progress arrives as [`SolutionLoadEvent`] values. Dropping the load stops it and ends the host.
///
/// Saves that a crash has cut off are finished on the way (FILECMD-042): those in the solution's folder for them, and those of the solution file and of missing
/// projects, before anything is read, and those beside other files after the projects. The channel closes when there is nothing more to come, or once
/// everything is loaded and nobody has a receiver any more.
#[derive(Debug)]
pub struct SolutionLoad {
    /// Where the load's events arrive.
    events: Receiver<SolutionLoadEvent>,
    /// The language host process, once started, so that dropping the load can end it.
    host: Arc<Mutex<Option<ProcessTree>>>,
}

impl SolutionLoad {
    /// Starts loading the solution at `solution_path` on a background thread, with the language host `options`
    /// describe. `clearance` allows evaluating its projects; when it does not hold any more at that moment, the load fails.
    pub fn start(solution_path: PathBuf, options: HostLaunchOptions, clearance: EvaluationClearance) -> Self {
        // Nobody sends anything, so nothing is unloaded.
        let (_, unloaded) = async_channel::bounded(1);
        Self::start_without(unloaded, solution_path, options, clearance)
    }

    /// Does what [`Self::start`] does without evaluating the projects that `unloaded` gives, which the load waits for (SECTX-055). When nothing comes any more,
    /// there are none.
    pub fn start_without(unloaded: Receiver<Vec<PathBuf>>, solution_path: PathBuf, options: HostLaunchOptions, clearance: EvaluationClearance) -> Self {
        let (sender, events) = async_channel::unbounded();
        let host = Arc::new(Mutex::new(None));
        let thread_host = Arc::clone(&host);
        let spawned = thread::Builder::new().name("solution load".to_owned()).spawn(move || {
            let left_out = unloaded.recv_blocking().unwrap_or_default().into_iter().collect();
            load_solution(&solution_path, &left_out, (&options, &clearance), &sender, &thread_host);
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "cannot start the solution load thread");
        }
        Self { events, host }
    }

    /// Finds out whether the solution at `solution_path` can be opened, without opening it or changing anything: its file is there and makes sense, or a save
    /// of it was cut off, which opening it finishes first (FILECMD-042). Projects are not looked at. This blocks, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why its file cannot be read, as [`SolutionFile::read`] does.
    pub fn check(solution_path: &Path) -> Result<(), WorkspaceError> {
        match SolutionFile::read(solution_path) {
            Err(error) if !has_unfinished_save(solution_path) => Err(error),
            Ok(_) | Err(_) => Ok(()),
        }
    }

    /// Creates a load that hands on `events`, which something other than a language host process reports. Dropping the load
    /// stops nothing but the listening.
    pub fn with_events(events: Receiver<SolutionLoadEvent>) -> Self {
        Self { events, host: Arc::default() }
    }

    /// Returns the receiver of the load's events.
    pub const fn events(&self) -> &Receiver<SolutionLoadEvent> {
        &self.events
    }
}

impl Drop for SolutionLoad {
    fn drop(&mut self) {
        end_host(self.host.lock().take().as_ref());
    }
}

/// Finishes the saves that were cut off in the solution, reads it and has the host evaluate its projects except those of `unloaded`, sending every outcome to
/// `events`. The other folders are looked through for such saves in the end, so that this holds up nothing.
fn load_solution(
    solution_path: &Path,
    unloaded: &PathSet,
    way: (&HostLaunchOptions, &EvaluationClearance),
    events: &Sender<SolutionLoadEvent>,
    host: &Mutex<Option<ProcessTree>>,
) {
    // Before anything is read, so that what an agent writes from here on stays noted.
    way.1.settle();
    let mut finisher = SaveFinisher::new(events);
    finisher.finish_before_reading(solution_path);
    let solution = match SolutionFile::read(solution_path) {
        Ok(solution) => solution,
        Err(error) => {
            send(events, SolutionLoadEvent::Failed(error));
            return;
        }
    };
    let project_paths = solution.project_paths();
    finisher.finish_missing(&project_paths);
    let folders = folders_of(solution.folder(), &project_paths);
    let (left_out, wanted): (Vec<PathBuf>, Vec<PathBuf>) = project_paths.into_iter().partition(|path| unloaded.contains(path));
    // The pair is named from the start, so that this reading and every later one agree on it (BUILDCONFIG-025).
    let (configuration, platform) = solution.configurations().default_pair();
    let request = EvaluateProjectsRequest {
        request_id: RequestId::new(1),
        solution_path: solution_path.to_string_lossy().into_owned(),
        project_paths: wanted.iter().map(|path| path.to_string_lossy().into_owned()).collect(),
        configuration: Some(configuration),
        platform: Some(platform),
    };
    if !left_out.is_empty() {
        send(events, SolutionLoadEvent::ProjectsUnloaded(left_out));
    }
    send(events, SolutionLoadEvent::SolutionRead(solution));
    let outcome = if wanted.is_empty() { Ok(()) } else { evaluate_projects(request, way, events, host) };
    send(events, outcome.map_or_else(SolutionLoadEvent::Failed, |()| SolutionLoadEvent::Finished));
    finisher.finish_the_rest(folders);
}

/// Returns `solution_folder` and those folders of the projects at `project_paths` that are not below it.
fn folders_of(solution_folder: &Path, project_paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut folders = vec![solution_folder.to_path_buf()];
    for folder in project_paths.iter().filter_map(|path| path.parent()) {
        if !folders.iter().any(|known| PathDestination::by_name(folder).lies_in(known)) {
            folders.push(folder.to_path_buf());
        }
    }
    folders
}

/// Has a new host evaluate the projects that `request` names, which it reports to `events`, and ends it.
///
/// # Errors
///
/// Returns why the host could not be started or stopped early, or why the projects may not be evaluated.
fn evaluate_projects(
    request: EvaluateProjectsRequest,
    (options, clearance): (&HostLaunchOptions, &EvaluationClearance),
    events: &Sender<SolutionLoadEvent>,
    host: &Mutex<Option<ProcessTree>>,
) -> Result<(), WorkspaceError> {
    let outcome = start_host(options, host).and_then(|connection| {
        clearance.still_holds()?;
        run_host_session(connection.reader, connection.writer, request, events)
    });
    end_host(host.lock().take().as_ref());
    outcome
}

/// Starts the host and keeps its process in `host`.
fn start_host(options: &HostLaunchOptions, host: &Mutex<Option<ProcessTree>>) -> Result<HostConnection, WorkspaceError> {
    let mut connection = options.spawn()?;
    *host.lock() = connection.process.take();
    Ok(connection)
}

/// Sends `event`, logging when nobody listens any more.
fn send(events: &Sender<SolutionLoadEvent>, event: SolutionLoadEvent) {
    if events.send_blocking(event).is_err() {
        tracing::debug!("a solution load event was dropped because nobody listens");
    }
}
