//! The [`ResultFiles`] type (COVERAGE-080 to COVERAGE-082).

use std::{
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_user_interface::{CommandDispatcher, DocumentWell, FileAccess, StatusMessage, agent_refusal, open_source};
use rustide_workspace::SourcePosition;

use crate::{
    coverage_rows::FileMarks,
    coverage_service::{CoverageService, RunCoverage},
    risk_hotspots::{HotspotChoices, HotspotCount, HotspotLimits, HotspotRows},
    run_folder::{HOTSPOTS_FILE, RESULTS_FILE, RunFolder},
    written_results::{write_hotspots, write_results},
};

/// What is said when there is nothing to write.
const NO_RESULTS: &str = "There are no coverage results.";

/// One of the files with what a run gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultFile {
    /// All results, for other tools.
    Results,
    /// The methods over these limits.
    Hotspots(HotspotLimits),
}

impl ResultFile {
    /// Returns the name of the file.
    const fn name(self) -> &'static str {
        match self {
            Self::Results => RESULTS_FILE,
            Self::Hotspots(_) => HOTSPOTS_FILE,
        }
    }
}

/// The files with the results of the last run. Each is written when somebody asks for it, and all go with the results.
pub(crate) struct ResultFiles {
    /// Who has the results.
    service: Entity<CoverageService>,
    /// Where the files are opened.
    documents: Entity<DocumentWell>,
    /// The folder of Rustide's own in which there is one for each run.
    runs_folder: PathBuf,
    /// The run whose files these are.
    run: Option<Arc<RunCoverage>>,
    /// Their folder, once one of them was written.
    folder: Option<Arc<RunFolder>>,
    /// The writing that goes on. Another one waits for it.
    writing: Task<()>,
    /// The subscription to the results.
    _subscription: Subscription,
}

impl ResultFiles {
    /// Creates the files of `service`, which open in `documents`. Their folders are made in `runs_folder`.
    pub(crate) fn new(service: &Entity<CoverageService>, documents: &Entity<DocumentWell>, runs_folder: PathBuf, context: &mut Context<'_, Self>) -> Self {
        Self {
            service: service.clone(),
            documents: documents.clone(),
            runs_folder,
            run: None,
            folder: None,
            writing: Task::ready(()),
            _subscription: context.observe(service, |this, _, observer_context| this.follow_results(observer_context)),
        }
    }

    /// Deletes the files in the background when the results that they have are gone (COVERAGE-082).
    fn follow_results(&mut self, context: &mut Context<'_, Self>) {
        let run = self.service.read(context).coverage();
        if self.run.as_ref().map(Arc::as_ptr) == run.map(Arc::as_ptr) {
            return;
        }
        self.run = run.cloned();
        if let Some(folder) = self.folder.take() {
            context.background_spawn(async move { delete(folder) }).detach();
        }
    }

    /// Writes `file` in the background and opens it then. When that fails, the status bar says why.
    ///
    /// # Errors
    ///
    /// Returns that there are no results, or why an agent may not have them.
    pub(crate) fn open(&mut self, file: ResultFile, context: &mut Context<'_, Self>) -> Result<(), String> {
        let run = self.run.clone().ok_or_else(|| NO_RESULTS.to_owned())?;
        self.check_access(&run, context)?;
        let (origin, runs_folder) = (CommandDispatcher::origin(context), self.runs_folder.clone());
        let earlier = mem::replace(&mut self.writing, Task::ready(()));
        self.writing = context.spawn(async move |this, task_context| {
            earlier.await;
            let Ok(known) = this.read_with(task_context, |files, _| files.folder.clone()) else { return };
            let written_run = Arc::clone(&run);
            let writing = task_context.background_spawn(async move { write(file, &written_run, known, &runs_folder) });
            let written = writing.await;
            let told = this.update(task_context, |files, files_context| {
                let opened = written.and_then(|(folder, path)| files.take_written(&run, folder).map(|()| (files.documents.clone(), path)));
                // It opens after this update, since documents tell others that they are there.
                files_context.defer(move |app| {
                    let start = SourcePosition { line: 1, column: Some(1) };
                    let open = |(documents, path): (Entity<DocumentWell>, PathBuf)| {
                        CommandDispatcher::run_for(app, origin, |open_app| open_source(&documents, &path, start, open_app))
                    };
                    if let Err(reason) = opened.and_then(open) {
                        StatusMessage::set(app, reason);
                    }
                });
            });
            if told.is_err() {
                tracing::debug!("Rustide ended while results were written");
            }
        });
        Ok(())
    }

    /// Checks that whoever asks now may have the files of `run`: they are outside of a solution's folder, and name every class.
    ///
    /// # Errors
    ///
    /// Returns the sentence that an agent gets.
    fn check_access(&self, run: &RunCoverage, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return Ok(());
        }
        access.check(&self.runs_folder, None)?;
        let is_closed = run.results.files().iter().any(|file| access.check_named_text(app, &file.path, &file.destination).is_err());
        if is_closed { Err(agent_refusal("The results tell of files in a folder that is closed to AI agents.")) } else { Ok(()) }
    }

    /// Keeps `folder`, in which the files of `run` were written.
    ///
    /// # Errors
    ///
    /// Returns that the results are gone, and lets go of the folder.
    fn take_written(&mut self, run: &Arc<RunCoverage>, folder: Arc<RunFolder>) -> Result<(), String> {
        // The run after it deletes a folder that nobody holds.
        if !self.run.as_ref().is_some_and(|known| Arc::ptr_eq(known, run)) {
            return Err(NO_RESULTS.to_owned());
        }
        self.folder = Some(folder);
        Ok(())
    }
}

/// Writes `file` for `run` into `known`, or into a new folder in `runs_folder`, and returns the folder and the path of the file.
///
/// # Errors
///
/// Returns a sentence that says why there is no file.
fn write(file: ResultFile, run: &RunCoverage, known: Option<Arc<RunFolder>>, runs_folder: &Path) -> Result<(Arc<RunFolder>, PathBuf), String> {
    let folder = known.map_or_else(|| RunFolder::create(runs_folder).map(Arc::new), Ok)?;
    let path = folder.results().join(file.name());
    let written = match file {
        ResultFile::Results if path.is_file() => Ok(()),
        ResultFile::Results => write_results(&path, &run.results, run.ended_at),
        ResultFile::Hotspots(limits) => {
            let choices = HotspotChoices { limits, count: HotspotCount::All, ..HotspotChoices::default() };
            write_hotspots(&path, &HotspotRows::new(&run.results, &choices, &FileMarks::default()))
        }
    };
    written.map_err(|error| format!("The file {} cannot be written: {error}", file.name()))?;
    Ok((folder, path))
}

/// Deletes `folder`, unless a file is being written into it. The next run of tests deletes it then.
fn delete(folder: Arc<RunFolder>) {
    if let Some(unused) = Arc::into_inner(folder) {
        unused.delete();
    }
}
