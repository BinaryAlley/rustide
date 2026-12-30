//! The [`TransferWork`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, Entity, Task, WeakEntity};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, Evaluations, FileAccess, FileChangesError, FilesToTransfer, FoundItem, OPEN_SOLUTIONS, PreparedQuestion,
    RecycleBinInUse, SolutionService, SystemEncoding, TransferConsent, TransferOutcome, WantedTransfer, open_document, transfer_items,
};
use rustide_workspace::{ProjectFileChange, SolutionSession};

use crate::{
    SolutionExplorer,
    deletion_work::MOST_FURTHER_PLANS,
    followed_place::FollowedPlace,
    project_file_question::{ItemProblem, ProjectFileQuestion, ask_about_files, check_may_go_on, unsaved_project_file},
    replace_question::{KEEP_EXISTING, ReplaceQuestion},
};

/// How a command that brings files into a project is told, and what an agent needs for it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TransferWords {
    /// The title of its question about a project file, such as "Paste".
    pub(crate) title: &'static str,
    /// What has happened to a file afterwards, such as "pasted".
    pub(crate) done: &'static str,
    /// What an agent needs in any case.
    pub(crate) needs: &'static [&'static AgentPermission],
}

/// Copying, moving and linking files and folders into a project, from the first look at them to its end (FILEOP-035, FILEOP-036, FILEOP-122 to FILEOP-125).
///
/// Everything on the disk is looked at, then somebody is asked if anything would be replaced, then it is looked at again, and only what is the same still is
/// done.
#[derive(Debug)]
pub(crate) struct TransferWork {
    /// The Solution Explorer, which shows how far it is.
    pub(crate) explorer: WeakEntity<SolutionExplorer>,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The path of the solution file. When another solution is open, nothing is done any more.
    pub(crate) solution_path: PathBuf,
    /// How it is told.
    pub(crate) words: TransferWords,
    /// The name of the folder or project that everything comes into.
    pub(crate) place: String,
    /// What comes.
    pub(crate) wanted: WantedTransfer,
    /// Whether nobody wants it any more.
    pub(crate) stop: Arc<AtomicBool>,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
}

/// How a transfer ended to which nobody said no.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct TransferReport {
    /// What the disk says.
    pub(crate) outcome: TransferOutcome,
    /// The files and folders that are in the project now, with the links.
    pub(crate) arrived: Vec<PathBuf>,
}

/// What somebody has answered about the files that would be replaced.
#[derive(Debug, Clone)]
enum ReplaceAnswer {
    /// They are replaced.
    Replace(TransferConsent),
    /// They stay, and only the others come.
    KeepExisting,
}

/// Whether the build reads any of the files that an agent brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildFiles {
    /// It reads at least one, or one that is replaced.
    Some,
    /// It reads none, or no agent brings them.
    None,
}

impl ReplaceAnswer {
    /// Returns whether the answer holds while the replaced files `unsaved` have unsaved edits: those that go have to be in the question.
    fn covers(&self, unsaved: &[PathBuf]) -> bool {
        match self {
            Self::Replace(consent) => unsaved.iter().all(|path| consent.unsaved.contains(path)),
            Self::KeepExisting => true,
        }
    }
}

impl TransferWork {
    /// Asks, if anything would be replaced, and brings the files.
    ///
    /// # Errors
    ///
    /// Returns why nothing was done.
    pub(crate) async fn run(&self, app: &mut AsyncApp) -> Result<TransferReport, ItemProblem> {
        let mut origin = self.origin;
        let mut agreed: Option<(FilesToTransfer, ReplaceAnswer)> = None;
        let mut further_plan_count = 0;
        loop {
            let (looked, evaluated) = self.look(origin, app).await?;
            self.check_goes_on(app)?;
            app.update(|check_app| self.check_allowed(evaluated, origin, check_app)).map_err(ItemProblem::refused)?;
            let unsaved = app.update(|find_app| unsaved_files(&looked, find_app));
            let holds = |(seen, answer): &&(FilesToTransfer, ReplaceAnswer)| seen.replaces_same(&looked) && answer.covers(&unsaved);
            let known = agreed.as_ref().filter(holds).map(|(_, answer)| answer.clone());
            let (files, consent) = match known {
                _ if looked.replaced().next().is_none() => (looked, TransferConsent::default()),
                Some(ReplaceAnswer::Replace(consent)) => (looked, consent),
                Some(ReplaceAnswer::KeepExisting) => (self.without_replacing(looked, app).await?, TransferConsent::default()),
                None => {
                    let seen = looked.clone();
                    let (answer, answerer) = self.ask(looked, origin, app).await?;
                    agreed = Some((seen, answer));
                    // Whoever answered can have other folders, and time has passed, so everything is looked at again.
                    origin = answerer;
                    continue;
                }
            };
            if files.is_empty() {
                let outcome = TransferOutcome { failed: files.left().to_vec(), ..TransferOutcome::default() };
                return Ok(TransferReport { outcome, arrived: Vec::new() });
            }
            if let Some(document) = app.update(|find_app| unsaved_project_file(files.plan().project_files(), find_app)) {
                let paths = files.paths();
                let question = ProjectFileQuestion { title: self.words.title, paths, needs: self.words.needs, stop: &self.stop };
                origin = question.save_first(document, origin, app).await?;
                continue;
            }
            self.check_goes_on(app)?;
            // The user can have turned a permission off meanwhile. The folders are looked at again by the work itself, right before it.
            let start = |start_app: &mut App| {
                self.check_allowed(evaluated, origin, start_app)?;
                Ok(self.start(files, consent, origin, start_app))
            };
            match app.update(start).map_err(ItemProblem::refused)?.await {
                Err(FileChangesError::Outdated { .. }) if further_plan_count < MOST_FURTHER_PLANS => further_plan_count += 1,
                Err(FileChangesError::GivenUp) => return Err(ItemProblem::Stopped),
                Err(error) => return Err(self.problem_of(&error)),
                Ok(outcome) => return Ok(self.report_of(outcome)),
            }
        }
    }

    /// Starts to bring `files` for `origin`, who has agreed to what `consent` says.
    fn start(&self, files: FilesToTransfer, consent: TransferConsent, origin: CommandOrigin, app: &mut App) -> Task<Result<TransferOutcome, FileChangesError>> {
        let link_count = self.wanted.links.len();
        let count = files.items().len().saturating_add(link_count);
        self.explorer.update(app, |explorer, context| explorer.begin_changing(count, context)).unwrap_or_else(|_| closed());
        let explorer = self.explorer.clone();
        let progress = Rc::new(move |done: usize, total: usize, tell_app: &mut App| {
            let total = total.saturating_add(link_count);
            explorer.update(tell_app, |shown, context| shown.count_transferred(done, total, context)).unwrap_or_else(|_| closed());
        });
        CommandDispatcher::run_for(app, origin, |origin_app| transfer_items(origin_app, files, consent, (Arc::clone(&self.stop), progress)))
    }

    /// Looks at everything on the disk for `origin`, in the solution as it is now. Returns it, and whether the build reads any of it, which only matters for
    /// an agent. Nothing of this is done on the UI thread, since there can be any number of files.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn look(&self, origin: CommandOrigin, app: &mut AsyncApp) -> Result<(FilesToTransfer, BuildFiles), ItemProblem> {
        let (known, detection, access, bin) = app.update(|read_app| {
            let session = self.solution.read(read_app).session().cloned();
            (session, SystemEncoding::detection(read_app), FileAccess::of(read_app, origin), RecycleBinInUse::of(read_app))
        });
        let session = known.ok_or(ItemProblem::Stopped)?;
        let gate = matches!(origin, CommandOrigin::Agent(_)).then(|| app.update(Evaluations::gate));
        let (wanted, stop) = (self.wanted.clone(), Arc::clone(&self.stop));
        let looking = async move {
            let project = wanted.project.clone();
            FilesToTransfer::look((&session, detection), wanted, (&access, &bin), &stop).map(|looked| {
                looked.map(|files| {
                    let is_read = gate.is_some_and(|known_gate| files.brought_paths().any(|path| known_gate.is_read_by(&project, &path)));
                    (files, if is_read { BuildFiles::Some } else { BuildFiles::None })
                })
            })
        };
        match app.background_spawn(looking).await {
            Ok(planned) => planned.map_err(|error| ItemProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) }),
            Err(FileChangesError::GivenUp) => Err(ItemProblem::Stopped),
            Err(error) => Err(self.problem_of(&error)),
        }
    }

    /// Returns `files` without those that would replace others.
    ///
    /// # Errors
    ///
    /// Returns why the project files cannot follow.
    async fn without_replacing(&self, files: FilesToTransfer, app: &mut AsyncApp) -> Result<FilesToTransfer, ItemProblem> {
        let detection = app.update(|read_app| SystemEncoding::detection(read_app));
        let keeping = app.background_spawn(async move { files.without_replacing(detection) });
        keeping.await.map_err(|error| ItemProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) })
    }

    /// Checks that `origin` may still do this now, and that it may bring `evaluated`, since the project is evaluated afterwards (MCPOPTIONS-061).
    ///
    /// # Errors
    ///
    /// Returns what an agent is told.
    fn check_allowed(&self, evaluated: BuildFiles, origin: CommandOrigin, app: &App) -> Result<(), String> {
        let further: &[&'static AgentPermission] = match evaluated {
            BuildFiles::Some => &[&OPEN_SOLUTIONS],
            BuildFiles::None => &[],
        };
        let needs: Vec<&'static AgentPermission> = self.words.needs.iter().chain(further).copied().collect();
        AgentPermissions::check_going_on_for(app, origin, &needs)
    }

    /// Asks `origin` whether `files` replace those that are there. Returns the answer, and who gave it.
    ///
    /// # Errors
    ///
    /// Returns that somebody has cancelled it, or why nobody could be asked.
    async fn ask(&self, files: FilesToTransfer, origin: CommandOrigin, app: &mut AsyncApp) -> Result<(ReplaceAnswer, CommandOrigin), ItemProblem> {
        let unsaved = app.update(|find_app| unsaved_files(&files, find_app));
        let consent = TransferConsent { replaces: true, unsaved: unsaved.clone(), is_for_good: !files.replaced().all(FoundItem::has_bin) };
        let solution_folder = self.solution_path.parent().map_or_default(Path::to_path_buf);
        let question = ReplaceQuestion { files, place: self.place.clone(), solution_folder, unsaved };
        let building = app.background_spawn(async move {
            let written = question.files.plan().project_files().iter().map(ProjectFileChange::path).map(Path::to_path_buf);
            let places = FollowedPlace::follow_all(question.files.paths().into_iter().chain(written));
            let chosen: Vec<PathBuf> = question.files.items().iter().flat_map(|(from, to)| [from.clone(), to.clone()]).collect();
            (question.build(origin), places, chosen)
        });
        let (built, places, chosen) = building.await;
        let (sender, reply) = oneshot::channel();
        let needs = self.words.needs;
        let ask = |ask_app: &mut App| {
            let tell = move |answer: &'static str, answer_app: &mut App| {
                if sender.send((answer, CommandDispatcher::origin(answer_app))).is_err() {
                    tracing::debug!("nobody waited for the answer about files that would be replaced");
                }
            };
            // To keep what is there is harmless. Whether the others come then is checked for whoever has answered, before the first one does (FILEOP-215).
            let needs_of = move |answer: &str| if answer == KEEP_EXISTING.id { &[] } else { needs };
            let check = move |answer: &'static str, check_app: &mut App| check_may_go_on(&places, needs_of(answer), check_app);
            ask_about_files(PreparedQuestion::new(built, tell).with_check(check), chosen, ask_app)
        };
        app.update(|ask_app| CommandDispatcher::run_for(ask_app, origin, ask)).map_err(ItemProblem::refused)?;
        let Ok((answer, answerer)) = reply.await else { return Err(ItemProblem::Stopped) };
        if ReplaceQuestion::is_yes(answer) {
            Ok((ReplaceAnswer::Replace(consent), answerer))
        } else if answer == KEEP_EXISTING.id {
            Ok((ReplaceAnswer::KeepExisting, answerer))
        } else {
            Err(ItemProblem::Stopped)
        }
    }

    /// Checks that somebody still wants the files and the same solution is open.
    ///
    /// # Errors
    ///
    /// Returns that it was stopped.
    fn check_goes_on(&self, app: &AsyncApp) -> Result<(), ItemProblem> {
        let is_open = |session: &SolutionSession| session.solution().path() == self.solution_path;
        let is_same = app.read_entity(&self.solution, |service, _| service.session().is_some_and(is_open));
        if is_same && !self.stop.load(Ordering::Relaxed) { Ok(()) } else { Err(ItemProblem::Stopped) }
    }

    /// Returns the report of `outcome`. The links are in the project unless something failed or was stopped.
    fn report_of(&self, outcome: TransferOutcome) -> TransferReport {
        let has_links = outcome.failed.is_empty() && !outcome.is_stopped;
        let links = self.wanted.links.iter().filter(|_| has_links).map(|link| link.path.clone());
        TransferReport { arrived: outcome.arrived.iter().cloned().chain(links).collect(), outcome }
    }

    /// Returns `error`, for which nothing was done, as it is told.
    fn problem_of(&self, error: &FileChangesError) -> ItemProblem {
        let message = if let FileChangesError::Refused { refusal } = error { refusal.clone() } else { format!("Nothing was {}: {error}.", self.words.done) };
        ItemProblem::of(error, message)
    }
}

/// Returns the files that `files` replaces and that are open with unsaved edits.
fn unsaved_files(files: &FilesToTransfer, app: &App) -> Vec<PathBuf> {
    let is_unsaved = |path: &&Path| open_document(app, path).is_some_and(|document| document.is_dirty(app));
    files.replaced().map(FoundItem::path).filter(is_unsaved).map(Path::to_path_buf).collect()
}

/// Notes that nobody shows how far a transfer is.
fn closed() {
    tracing::debug!("the Solution Explorer was gone while files were copied or moved");
}
