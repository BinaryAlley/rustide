//! The [`DeletionWork`] type.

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
use rustide_commands::CommandOrigin;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DELETE_FILES, DeletionConsent, DeletionError, DeletionOutcome, FileAccess, FileChangesError, FoundEntry, FoundItem,
    ItemsToDelete, PreparedQuestion, Question, RecycleBinInUse, SolutionService, SystemEncoding, delete_items,
};
use rustide_workspace::{DeletedItem, DeletionPlan, EntryRemoval, ProjectFileChange, SolutionSession};

use crate::{
    SolutionExplorer,
    deletion_question::DeletionQuestion,
    followed_place::FollowedPlace,
    project_file_question::{ItemProblem, ProjectFileQuestion, ask_about_files, check_may_go_on, unsaved_project_file},
    reference_change::{file_name, project_name},
};

/// How often a deletion is worked out again when another program changes a project file in between, before Rustide gives up.
pub(crate) const MOST_FURTHER_PLANS: usize = 3;

/// The deletion of files and folders of projects, from the first look at them to its end (FILEOP-050 to FILEOP-057).
///
/// Everything on the disk is looked at, then somebody is asked, then it goes. When something is different after that, because a project file had to be saved or
/// written by another program, everything is looked at again, and whoever answered is asked again unless the items are the same still.
#[derive(Debug)]
pub(crate) struct DeletionWork {
    /// The Solution Explorer, which shows how far it is.
    pub(crate) explorer: WeakEntity<SolutionExplorer>,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The path of the solution file. When another solution is open, nothing is deleted any more.
    pub(crate) solution_path: PathBuf,
    /// The chosen files and folders, each with whether it is a folder.
    pub(crate) items: Vec<(PathBuf, bool)>,
    /// The files that the tree shows under the chosen ones.
    pub(crate) shown_under: Vec<PathBuf>,
    /// Whether nobody wants it any more.
    pub(crate) stop: Arc<AtomicBool>,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
}

/// How a deletion ended that was agreed to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct DeletionReport {
    /// How many items there were. One that lies in another counts with that one (FILEOP-142).
    pub(crate) item_count: usize,
    /// How many of them are gone.
    pub(crate) deleted_count: usize,
    /// What could not be deleted, each with the reason.
    pub(crate) failed: Vec<(PathBuf, DeletionError)>,
    /// Whether it was stopped before everything was tried.
    pub(crate) is_stopped: bool,
}

/// One round of a deletion: the first one, or the one for what the recycle bin did not take.
#[derive(Debug, Clone)]
struct Round {
    /// The files and folders, each with whether it is a folder.
    items: Vec<(PathBuf, bool)>,
    /// How many items are done already.
    done: usize,
    /// How many items there are with those, once that is known from an earlier round.
    total: Option<usize>,
    /// Why the recycle bin did not take them, so that they can only go for good.
    refusal: Option<String>,
}

/// What a look at the disk has found.
struct Looked {
    /// What is deleted.
    items: ItemsToDelete,
    /// The names of the other projects that lie in the folders.
    projects: Vec<String>,
    /// Whether files that are shown under a deleted one stay.
    has_shown_files: bool,
}

impl DeletionWork {
    /// Asks, and deletes the items. What the recycle bin does not take is asked about once more (FILEOP-053).
    ///
    /// # Errors
    ///
    /// Returns why nothing was deleted.
    pub(crate) async fn run(&self, app: &mut AsyncApp) -> Result<DeletionReport, ItemProblem> {
        let first = Round { items: self.items.clone(), done: 0, total: None, refusal: None };
        let (item_count, outcome, origin) = self.go_through(&first, self.origin, app).await?;
        let mut report = DeletionReport { item_count, deleted_count: outcome.deleted_count, failed: outcome.failed, is_stopped: outcome.is_stopped };
        let not_taken = |(_, error): &(PathBuf, DeletionError)| if let DeletionError::NotTaken { reason } = error { Some(reason.clone()) } else { None };
        let Some(refusal) = report.failed.iter().find_map(not_taken).filter(|_| !report.is_stopped) else { return Ok(report) };
        let (refused, others): (Vec<_>, Vec<_>) = report.failed.iter().cloned().partition(|failed| not_taken(failed).is_some());
        let is_folder = |path: &Path| self.items.iter().any(|(item, is_folder)| *is_folder && item == path);
        let items: Vec<(PathBuf, bool)> = refused.iter().map(|(path, _)| (path.clone(), is_folder(path))).collect();
        let second = Round { done: item_count.saturating_sub(items.len()), total: Some(item_count), refusal: Some(refusal), items };
        match self.go_through(&second, origin, app).await {
            Ok((_, further, _)) => {
                // A file that is tied to one of the items is asked about by itself here, but is no further item.
                report.deleted_count = report.deleted_count.saturating_add(further.deleted_count).min(item_count);
                report.failed = others.into_iter().chain(further.failed).collect();
                report.is_stopped = further.is_stopped;
            }
            Err(ItemProblem::Stopped) => {
                report.failed = others;
                report.is_stopped = true;
            }
            Err(ItemProblem::Refused { message, .. }) => tracing::warn!(message, "what the recycle bin did not take could not be deleted for good"),
        }
        Ok(report)
    }

    /// Goes through `round` for `origin`: looks, asks and deletes. Returns how many items it had, how it ended, and who is behind it by then, which is whoever
    /// answered last.
    ///
    /// # Errors
    ///
    /// Returns why nothing was deleted.
    async fn go_through(&self, round: &Round, origin: CommandOrigin, app: &mut AsyncApp) -> Result<(usize, DeletionOutcome, CommandOrigin), ItemProblem> {
        let mut origin = origin;
        let mut agreed: Option<(ItemsToDelete, DeletionConsent)> = None;
        let mut further_plan_count = 0;
        loop {
            let looked = self.look(round, origin, app).await?;
            self.check_goes_on(app)?;
            // The user can have turned the permission off meanwhile. Then nobody is asked (FILEOP-211).
            app.update(|check_app| AgentPermissions::check_going_on_for(check_app, origin, &[&DELETE_FILES])).map_err(ItemProblem::refused)?;
            let unsaved = app.update(|find_app| unsaved_files(&looked.items, find_app));
            // Edits that the question did not name are asked about as well (FILEOP-057).
            let holds =
                |(seen, consent): &&(ItemsToDelete, DeletionConsent)| seen.has_same(&looked.items) && unsaved.iter().all(|path| consent.unsaved.contains(path));
            let known = agreed.as_ref().filter(holds).map(|(_, consent)| consent.clone());
            let Some(consent) = known else {
                let seen = looked.items.clone();
                let (consent, answerer) = self.ask(looked, round, origin, app).await?;
                agreed = Some((seen, consent));
                // Whoever answered can have other folders, and time has passed, so everything is looked at again.
                origin = answerer;
                continue;
            };
            if let Some(document) = app.update(|find_app| unsaved_project_file(looked.items.plan().project_files(), find_app)) {
                let paths = round.items.iter().map(|(path, _)| path.clone()).collect();
                let question = ProjectFileQuestion { title: "Delete", paths, needs: &[&DELETE_FILES], stop: &self.stop };
                origin = question.save_first(document, origin, app).await?;
                continue;
            }
            let item_count = looked.items.plan().items().len();
            let deleting = app.update(|delete_app| self.start(looked.items, consent, round, origin, delete_app));
            match deleting.await {
                Err(FileChangesError::Outdated { .. }) if further_plan_count < MOST_FURTHER_PLANS => further_plan_count += 1,
                Err(FileChangesError::GivenUp) => return Err(ItemProblem::Stopped),
                Err(error) => return Err(self.problem_of(&error)),
                Ok(outcome) => return Ok((item_count, outcome, origin)),
            }
        }
    }

    /// Starts to delete `items` of `round`, to which `origin` has agreed as `consent` says.
    fn start(
        &self,
        items: ItemsToDelete,
        consent: DeletionConsent,
        round: &Round,
        origin: CommandOrigin,
        app: &mut App,
    ) -> Task<Result<DeletionOutcome, FileChangesError>> {
        let total = round.total.unwrap_or_else(|| items.plan().items().len());
        self.explorer.update(app, |explorer, context| explorer.begin_changing(total, context)).unwrap_or_else(|_| closed());
        let (explorer, done) = (self.explorer.clone(), round.done);
        let progress = Rc::new(move |count: usize, tell_app: &mut App| {
            explorer.update(tell_app, |shown, context| shown.count_made(done.saturating_add(count), context)).unwrap_or_else(|_| closed());
        });
        CommandDispatcher::run_for(app, origin, |origin_app| delete_items(origin_app, items, consent, (Arc::clone(&self.stop), progress)))
    }

    /// Works out what goes in the solution as it is now, and looks at all of it on the disk for `origin`.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    async fn look(&self, round: &Round, origin: CommandOrigin, app: &mut AsyncApp) -> Result<Looked, ItemProblem> {
        let (known, detection, access, bin) = app.update(|read_app| {
            let session = self.solution.read(read_app).session().cloned();
            (session, SystemEncoding::detection(read_app), FileAccess::of(read_app, origin), RecycleBinInUse::of(read_app))
        });
        let session = known.ok_or(ItemProblem::Stopped)?;
        let (items, is_refused, shown_under, stop) = (round.items.clone(), round.refusal.is_some(), self.shown_under.clone(), Arc::clone(&self.stop));
        let looking = async move {
            // Whoever may not use an item hears nothing of what a project file says about it.
            items.iter().try_for_each(|(path, _)| access.check_itself_on_disk(path)).map_err(|refusal| FileChangesError::Refused { refusal })?;
            let plan = match DeletionPlan::new(&session, &items, detection) {
                Ok(plan) => plan,
                Err(error) => return Ok(Err(error)),
            };
            let going = EntryRemoval::new(plan.items().iter().flat_map(DeletedItem::paths).map(Path::to_path_buf));
            let has_shown_files = shown_under.iter().any(|path| !going.covers(path));
            let projects = plan.projects_inside(&session).into_iter().map(project_name).collect();
            let found = ItemsToDelete::look(plan, &access, &bin, &stop)?;
            Ok::<_, FileChangesError>(Ok(Looked { items: if is_refused { found.without_bin() } else { found }, projects, has_shown_files }))
        };
        match app.background_spawn(looking).await {
            Ok(planned) => planned.map_err(|error| ItemProblem::Refused { message: error.to_string(), file: Some(error.path().to_path_buf()) }),
            Err(FileChangesError::GivenUp) => Err(ItemProblem::Stopped),
            Err(error) => Err(self.problem_of(&error)),
        }
    }

    /// Asks `origin` whether what was `looked` at in `round` is deleted. Returns what was agreed to, and by whom.
    ///
    /// # Errors
    ///
    /// Returns that somebody has cancelled it, or why nobody could be asked.
    async fn ask(&self, looked: Looked, round: &Round, origin: CommandOrigin, app: &mut AsyncApp) -> Result<(DeletionConsent, CommandOrigin), ItemProblem> {
        let unsaved = app.update(|find_app| unsaved_files(&looked.items, find_app));
        let consent = DeletionConsent { unsaved: unsaved.clone(), is_for_good: !looked.items.has_bin_for_all() };
        let question = DeletionQuestion {
            solution_folder: self.solution_path.parent().map_or_default(Path::to_path_buf),
            unsaved,
            projects: looked.projects,
            has_shown_files: looked.has_shown_files,
            refusal: round.refusal.clone(),
            items: looked.items,
        };
        let building = app.background_spawn(async move {
            let entries = question.items.found().flat_map(FoundItem::entries).map(FoundEntry::path);
            let written = question.items.plan().project_files().iter().map(ProjectFileChange::path);
            let places = FollowedPlace::follow_all(entries.chain(written).map(Path::to_path_buf));
            let chosen: Vec<PathBuf> = question.items.found().map(|item| item.path().to_path_buf()).collect();
            (question.build(origin), (places, chosen))
        });
        let (built, about) = building.await;
        let (sender, reply) = oneshot::channel();
        let asked = app.update(|ask_app| CommandDispatcher::run_for(ask_app, origin, |origin_app| ask_whether(built, about, sender, origin_app)));
        asked.map_err(ItemProblem::refused)?;
        let Ok((answer, answerer)) = reply.await else { return Err(ItemProblem::Stopped) };
        if DeletionQuestion::is_yes(answer) { Ok((consent, answerer)) } else { Err(ItemProblem::Stopped) }
    }

    /// Checks that somebody still wants the deletion and the same solution is open.
    ///
    /// # Errors
    ///
    /// Returns that it was stopped.
    fn check_goes_on(&self, app: &AsyncApp) -> Result<(), ItemProblem> {
        let is_open = |session: &SolutionSession| session.solution().path() == self.solution_path;
        let is_same = app.read_entity(&self.solution, |service, _| service.session().is_some_and(is_open));
        if is_same && !self.stop.load(Ordering::Relaxed) { Ok(()) } else { Err(ItemProblem::Stopped) }
    }

    /// Returns `error`, for which nothing was deleted, as it is told.
    fn problem_of(&self, error: &FileChangesError) -> ItemProblem {
        let name = if let [(path, _)] = self.items.as_slice() { file_name(path) } else { format!("The {} items", self.items.len()) };
        ItemProblem::of(error, message_of(&name, error))
    }
}

/// Returns the files among `items` that are open with unsaved edits.
fn unsaved_files(items: &ItemsToDelete, app: &App) -> Vec<PathBuf> {
    let documents = items.documents(app).into_iter().filter(|document| document.is_dirty(app));
    documents.map(|document| document.path().to_path_buf()).collect()
}

/// Asks whoever is responsible now `question` about everything at `places`, of which `chosen` can be named, and tells `sender` the answer and who gave it.
///
/// # Errors
///
/// Returns why nobody was asked.
fn ask_whether(
    question: Question,
    (places, chosen): (Vec<FollowedPlace>, Vec<PathBuf>),
    sender: oneshot::Sender<(&'static str, CommandOrigin)>,
    app: &mut App,
) -> Result<(), String> {
    let tell = move |answer: &'static str, answer_app: &mut App| {
        if sender.send((answer, CommandDispatcher::origin(answer_app))).is_err() {
            tracing::debug!("nobody waited for the answer about a deletion");
        }
    };
    let check = move |_: &'static str, check_app: &mut App| check_may_go_on(&places, &[&DELETE_FILES], check_app);
    ask_about_files(PreparedQuestion::new(question, tell).with_check(check), chosen, app)
}

/// Returns what is said when nothing was done with `name`, one item or several, because of `error` (FILEOP-180).
pub(crate) fn message_of(name: &str, error: &FileChangesError) -> String {
    if let FileChangesError::Refused { refusal } = error { refusal.clone() } else { format!("{name} could not be deleted: {error}.") }
}

/// Notes that nobody shows how far a deletion is.
fn closed() {
    tracing::debug!("the Solution Explorer was gone while files were deleted");
}

#[cfg(test)]
#[path = "../tests/unit/deletion_work.rs"]
mod tests;
