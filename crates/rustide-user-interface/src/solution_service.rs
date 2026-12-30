//! The [`SolutionService`] type: the open solution, loaded in the background.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    iter, mem,
    path::{self, Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Global, SharedString, Task, WeakEntity};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{ProjectEvaluationOutcome, ProjectItem};
use rustide_platform::{SaveRecovery, is_same_path, normalize_lexically};
use rustide_workspace::{
    ChangedFiles, EntryRemoval, EvaluationCause, EvaluationClearance, EvaluationRefusal, EvaluationWork, FileNestingChoice, FolderListing, HostLaunchOptions,
    LanguageHostClient, LoadedProject, OutsideChange, PendingEvaluation, ProjectFileChange, ProjectRevision, ProjectState, RecoveredSave, SeenItems,
    SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionSession, SolutionStateFolder, SolutionTree, TransferPlan, WorkspaceError,
};

use crate::{
    AgentFolders, AgentPermissions, CommandDispatcher, DebugService, ErrorListService, Evaluations, ExitWork, FileAccess, FolderPlace, LanguageHost,
    LanguageKnowledge, NavigationService, OPEN_SOLUTIONS, OpenSolutionSaves, OutputService, RecentSolutions, RememberedWindows, SolutionBuilds,
    SolutionDocuments, SolutionState, StatusMessage, TextByReader, UnfinishedSaves, check_no_program_is_debugged,
    disk_showing::{DiskShowing, read_changed_folders},
    drop_in_background,
    language_knowledge::SolutionGap,
    recent_solution_places::RecentSolutionPlaces,
    register_exit_work,
    unloaded_project_memory::UnloadedProjectMemory,
    workspace_load::WorkspaceLoad,
};

/// What an agent reads in place of why a solution that it is not told of cannot be loaded (RECENTSLN-013).
const NOT_LOADED: &str = "The solution could not be loaded.";

/// Why a project cannot be read without a language host.
const NO_HOST: &str = "There is no language host that could read the project.";

/// How many events of a load the UI thread applies before it turns to input and painting, when many arrive at once.
const EVENTS_PER_TURN: usize = 64;

/// How many new source files the language services are told of one by one. With more, reading the whole solution again takes them less time (OUTSIDE-066).
const TOLD_SOURCES_LIMIT: usize = 1_000;

/// How long the changes of a project file can lie apart that make one evaluation (OUTSIDE-070).
const READING_DELAY: Duration = Duration::from_millis(500);

/// How long Rustide waits at its exit until it is remembered which projects are unloaded.
const REMEMBERING_PATIENCE: Duration = Duration::from_secs(2);

/// The application's solution service.
struct MainSolution(Entity<SolutionService>);

impl Global for MainSolution {}

/// What [`SolutionService`] tells those who subscribe to it, besides that something changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolutionEvent {
    /// Rustide itself added a project to the open solution, or has just created the solution with it. The session has it already, and the tree shows it soon if
    /// it does not yet.
    ProjectAdded {
        /// The file of the project.
        path: PathBuf,
    },
    /// Something else, such as a Git operation, changed the solution file. The session has what the file names now, with the new projects as loading
    /// (OUTSIDE-073).
    SolutionFileChanged,
    /// The projects were read again, because something else, such as a Git operation, changed the solution file or files that projects are made from
    /// (OUTSIDE-070).
    ProjectsReadAgain {
        /// The files of the projects that were read, in order.
        projects: Vec<PathBuf>,
    },
}

/// The open solution, its latest tree snapshot and its load. Features observe it.
///
/// Each event of the load changes the [`SolutionSession`] at once, on the UI thread. The tree follows: it is built from a
/// snapshot of the session in the background, one build at a time, and a build that finishes when the session has changed
/// again starts the next one. So the tree may be older than the session while the solution loads, and it is complete once
/// [`Self::is_loading`] returns `false`.
///
/// What Rustide itself does to the solution's files goes in the same way, through [`Self::add_items`], [`Self::change_references`] and
/// [`Self::take_changed_solution`], and what a Git operation does to them through [`Self::follow_files`].
#[derive(Debug)]
pub struct SolutionService {
    /// How to start the language host.
    host_options: HostLaunchOptions,
    /// The open solution, once its file was read.
    session: Option<SolutionSession>,
    /// The latest tree snapshot of the open solution.
    tree: Option<Arc<SolutionTree>>,
    /// Finds out whether a solution can be opened, and whether the agent that wants it may use its file, before anything else happens; dropping it gives up
    /// opening it.
    access_task: Option<Task<()>>,
    /// The load in progress; dropping it stops the language host.
    load: Option<SolutionLoad>,
    /// Whether the language host reads all projects again while the load may still go on, so that what the load finds in them is out of date
    /// (BUILDCONFIG-021).
    is_load_outdated: bool,
    /// What the status bar says about how the load ended, from the load's last event until the tree covers that event.
    outcome: Option<TextByReader>,
    /// The solution that was opened last, by which each reader is told how that ended, if its path is known.
    opened_path: Option<PathBuf>,
    /// Why the solution that was opened last could not be loaded, until it closes.
    load_failure: Option<SharedString>,
    /// The task that applies the load's events.
    load_task: Option<Task<()>>,
    /// The build of the next tree, while one runs; dropping it drops its tree.
    build_task: Option<Task<()>>,
    /// The solution file that the language host is to load for its language services, until the load has read it: before that its text may be one of a save
    /// that was cut off (FILECMD-042).
    unread_workspace: Option<(PathBuf, EvaluationClearance)>,
    /// The language host's load of the solution for its language services.
    workspace_load: Option<WorkspaceLoad>,
    /// The tasks that wait for the projects that the language host reads again, by the path of the project's file; dropping one cancels its request.
    readings: HashMap<PathBuf, Task<()>>,
    /// Whether all projects are to be read again, and by the language services too, once a person goes on (MCPOPTIONS-065).
    is_load_put_off: bool,
    /// The projects that are to be read again once a person goes on.
    put_off_projects: HashSet<PathBuf>,
    /// The files that are still to be compared with the projects, as they were handed over (OUTSIDE-066).
    unfollowed_files: Vec<UnfollowedFiles>,
    /// The comparison of files with the projects, while one runs; dropping it drops what it finds.
    follow_task: Option<Task<()>>,
    /// The projects that are read again as soon as [`Self::reading_delay`] ends, because something else changed what they are made from (OUTSIDE-070).
    changed_projects: BTreeSet<PathBuf>,
    /// What waits for further changes before the changed projects are read.
    reading_delay: Option<Task<()>>,
    /// The projects of which nobody was told yet that they were read again ([`SolutionEvent::ProjectsReadAgain`]), once something else has changed them or the
    /// solution file.
    untold_projects: Option<BTreeSet<PathBuf>>,
    /// The active solution configuration told to the language services.
    configuration: Option<String>,
    /// The active solution platform told to the language services.
    platform: Option<String>,
    /// Who opened the open solution, or the one that loads.
    opener: CommandOrigin,
    /// How often [`Self::close`] has made room for something else, which tells whether the open solution is still the same one.
    closing_count: u64,
    /// How often projects were added, or what they are made from was changed, so far.
    package_change_count: u64,
    /// How the files nest in each solution for which that was chosen since Rustide started, by the solution's file (SENEST-010).
    file_nesting: Vec<(PathBuf, FileNestingChoice)>,
    /// What reads and follows the folders of the projects that show all their files (SETOOL-024).
    pub(crate) disk_showing: DiskShowing,
    /// Writes which projects those are.
    pub(crate) shown_files_saving: Option<Task<()>>,
    /// The projects of the solution that is being opened that are unloaded, from when the load has named them until it has read the solution (SECTX-055).
    unloaded_at_opening: Vec<PathBuf>,
    /// Remembers which projects are unloaded, once a solution was opened.
    unloaded_memory: Option<UnloadedProjectMemory>,
    /// The projects that are being loaded and whose unloaded references are loaded after them, each with whoever wanted that (SECTX-051).
    awaited_dependencies: HashMap<PathBuf, CommandOrigin>,
    /// The projects that an agent has loaded again and that are still being read, each with that agent (SECTX-060).
    loading_for_agents: HashMap<PathBuf, CommandOrigin>,
}

impl EventEmitter<SolutionEvent> for SolutionService {}

/// Paths that wait to be compared with the projects.
#[derive(Debug, Clone)]
struct UnfollowedFiles {
    /// The files.
    files: Arc<[PathBuf]>,
    /// Folders without files.
    folders: Arc<[PathBuf]>,
    /// The files and folders among them that Rustide has given another name, each with the path that it had and the one that it has.
    renames: Arc<[(PathBuf, PathBuf)]>,
    /// What project files have no entry for any more, each project file with the files and folders.
    without_entry: Arc<[(PathBuf, EntryRemoval)]>,
    /// What project files have a new entry for, each project file with the items.
    with_entry: Arc<[(PathBuf, Vec<ProjectItem>)]>,
    /// The project files that Rustide has written with it.
    project_files: Arc<[ProjectFileChange]>,
    /// Who found out about them.
    source: ChangeSource,
}

impl UnfollowedFiles {
    /// Creates the value for `files` alone, which `source` has found out about.
    fn of(files: Arc<[PathBuf]>, source: ChangeSource) -> Self {
        Self {
            files,
            folders: Arc::default(),
            renames: Arc::default(),
            without_entry: Arc::default(),
            with_entry: Arc::default(),
            project_files: Arc::default(),
            source,
        }
    }
}

/// Who found out that files have changed, which decides what they can mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeSource {
    /// Rustide has changed them, or a Git operation: projects can also be made from them (OUTSIDE-070).
    Operation,
    /// They were seen in the folder of a project that shows all files. They can only join and leave projects.
    Seen,
}

/// What comparing files with the projects gave.
#[derive(Debug)]
struct Compared {
    /// What the files mean for the solution.
    change: OutsideChange,
    /// What the folders hold now that show everything in them.
    listed: Vec<(PathBuf, FolderListing)>,
    /// The session that the files were compared with.
    session: SolutionSession,
    /// The files.
    files: Vec<UnfollowedFiles>,
}

impl SolutionService {
    /// Creates a service with no solution open, that starts the language host with `host_options`.
    pub fn new(host_options: HostLaunchOptions) -> Self {
        Self {
            host_options,
            session: None,
            tree: None,
            access_task: None,
            load: None,
            is_load_outdated: false,
            outcome: None,
            opened_path: None,
            load_failure: None,
            load_task: None,
            build_task: None,
            unread_workspace: None,
            workspace_load: None,
            readings: HashMap::new(),
            is_load_put_off: false,
            put_off_projects: HashSet::new(),
            unfollowed_files: Vec::new(),
            follow_task: None,
            changed_projects: BTreeSet::new(),
            reading_delay: None,
            untold_projects: None,
            configuration: None,
            platform: None,
            opener: CommandOrigin::Rustide,
            closing_count: 0,
            package_change_count: 0,
            file_nesting: Vec::new(),
            disk_showing: DiskShowing::default(),
            shown_files_saving: None,
            unloaded_at_opening: Vec::new(),
            unloaded_memory: None,
            awaited_dependencies: HashMap::new(),
            loading_for_agents: HashMap::new(),
        }
    }

    /// Makes `solution` the service that [`Self::main`] returns. When Rustide exits, it waits until it is remembered which projects are unloaded.
    pub(crate) fn set_main(app: &mut App, solution: &Entity<Self>) {
        app.set_global(MainSolution(solution.clone()));
        let finishing = solution.clone();
        let finish = Rc::new(move |finish_app: &mut App| finishing.update(finish_app, |this, context| this.finish_remembering(context)));
        if let Err(error) = register_exit_work(app, ExitWork { name: "Unloaded projects", limit: REMEMBERING_PATIENCE, finish }) {
            tracing::error!(%error, "Rustide does not wait for the unloaded projects to be remembered when it exits");
        }
    }

    /// Returns what ends when everything about unloaded projects is remembered.
    fn finish_remembering(&self, context: &Context<'_, Self>) -> Task<Result<(), String>> {
        let Some(memory) = &self.unloaded_memory else { return Task::ready(Ok(())) };
        let finished = memory.finish();
        context.background_spawn(async move { finished.recv().await.map_err(|_| "the unloaded projects are not remembered any more".to_owned()) })
    }

    /// Remembers which projects are unloaded, unless an agent has opened the solution (SECTX-055, SOLSTATE-014).
    fn remember_unloaded(&mut self, context: &Context<'_, Self>) {
        let Some((session, folder)) = self.session.as_ref().zip(SolutionState::folder(context)).filter(|_| !self.is_opened_by_agent()) else { return };
        let projects = session.unloaded_projects();
        self.unloaded_memory.get_or_insert_with(|| UnloadedProjectMemory::new(context)).write(folder, projects);
    }

    /// Unloads those of `projects` that are not unloaded yet, whose documents are closed already (SECTX-056). No other project is read again; the language
    /// services load the solution without them in the background (SECTX-059). When whoever is behind it may not have that done, it is put off until a person
    /// goes on (MCPOPTIONS-065). Returns whether there was one.
    pub fn unload_projects(&mut self, projects: &[PathBuf], context: &mut Context<'_, Self>) -> bool {
        let Some(session) = &mut self.session else { return false };
        let known: Vec<ProjectState> = projects.iter().filter_map(|project| session.unload(project)).collect();
        if known.is_empty() {
            return false;
        }
        drop_in_background(known, context);
        for project in projects {
            // An answer that is still to come is about nothing any more.
            self.readings.remove(project);
            self.awaited_dependencies.remove(project);
            self.loading_for_agents.remove(project);
            self.put_off_projects.remove(project);
            self.changed_projects.remove(project);
            if let Some(untold) = &mut self.untold_projects {
                untold.remove(project);
            }
        }
        self.follow_unloaded(context);
        self.tell_of_read_projects(context);
        true
    }

    /// Loads those of `projects` that are unloaded or could not be loaded (SECTX-050). They are loading at once. The language host reads them, and no others,
    /// and the language services load the solution again in the background (SECTX-059). When whoever is behind it may not have that done, it is put off until a
    /// person goes on (MCPOPTIONS-065). Returns whether there was one.
    pub fn load_projects(&mut self, projects: &[PathBuf], context: &mut Context<'_, Self>) -> bool {
        let Some(session) = &mut self.session else { return false };
        let begun: Vec<&PathBuf> = projects.iter().filter(|project| session.begin_loading(project)).collect();
        if begun.is_empty() {
            return false;
        }
        let client = LanguageHost::client(context);
        let origin = CommandDispatcher::origin(context);
        for project in begun {
            if matches!(origin, CommandOrigin::Agent(_)) {
                self.loading_for_agents.insert(project.clone(), origin);
            } else {
                self.loading_for_agents.remove(project);
            }
            match &client {
                Some(client) => self.read_again(project, client, context),
                None => self.fail_loading(project, NO_HOST),
            }
        }
        self.follow_unloaded(context);
        true
    }

    /// Loads `projects` as [`Self::load_projects`] does, and the projects that they reference and that are not loaded, and so on (SECTX-051). What a project
    /// references is known once it is loaded, so the rest follows then, on behalf of whoever this happens for. What lies outside of an agent's folders stays as
    /// it is (SECTX-060). Returns whether anything is loaded now.
    pub fn load_projects_with_dependencies(&mut self, projects: &[PathBuf], context: &mut Context<'_, Self>) -> bool {
        let Some(session) = &self.session else { return false };
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let access = FileAccess::now(context);
        let (mut waiting, mut missing, mut awaited) = (projects.to_vec(), Vec::new(), Vec::new());
        while let Some(project) = waiting.pop() {
            if access.check(&project, None).is_err() {
                continue;
            }
            let Some(state) = session.project_state(&project) else { continue };
            if !seen.insert(project.clone()) {
                continue;
            }
            if state.is_not_loaded() {
                missing.push(project.clone());
                awaited.push(project);
            } else if let Some(loaded) = state.last_evaluated() {
                waiting.extend(referenced_projects(loaded));
            } else {
                awaited.push(project);
            }
        }
        let is_begun = self.load_projects(&missing, context);
        let origin = CommandDispatcher::origin(context);
        for project in awaited {
            if matches!(self.session.as_ref().and_then(|open| open.project_state(&project)), Some(ProjectState::Loading)) {
                self.awaited_dependencies.insert(project, origin);
            }
        }
        is_begun
    }

    /// Returns the projects that the loaded project at `project` references itself and that the user has unloaded or that could not be loaded (SECTX-051).
    pub fn missing_dependencies(&self, project: &Path) -> Vec<PathBuf> {
        let Some(session) = &self.session else { return Vec::new() };
        let Some(loaded) = session.project_state(project).and_then(ProjectState::last_evaluated) else { return Vec::new() };
        referenced_projects(loaded).filter(|referenced| session.project_state(referenced).is_some_and(ProjectState::is_not_loaded)).collect()
    }

    /// Loads what the project at `project`, which was read now, references and is not loaded, when somebody waits for that (SECTX-051).
    fn load_awaited_dependencies(&mut self, project: &Path, context: &mut Context<'_, Self>) {
        let Some(origin) = self.awaited_dependencies.remove(project) else { return };
        let (service, project) = (context.entity(), project.to_path_buf());
        context.defer(move |app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                service.update(origin_app, |this, update_context| this.load_projects_with_dependencies(&[project], update_context));
            });
        });
    }

    /// Takes in that other projects are unloaded than before: that is remembered, the tree follows, and the language services load the solution again.
    fn follow_unloaded(&mut self, context: &mut Context<'_, Self>) {
        self.remember_unloaded(context);
        self.follow_shown_folders(context);
        let Some(session) = &self.session else { return };
        let path = session.solution().path().to_path_buf();
        if let Some(client) = LanguageHost::client(context) {
            client.set_unloaded_projects(&session.unloaded_projects());
            self.load_changed_workspace(&path, &client, context);
        }
        self.catch_up(context);
        context.notify();
    }

    /// Returns the service of `app`, or `None` when no shell has been set up.
    pub fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainSolution>().map(|main| main.0.clone())
    }

    /// Returns the open solution, if any.
    pub const fn session(&self) -> Option<&SolutionSession> {
        self.session.as_ref()
    }

    /// Returns the open solution, if any, to change it. Whoever does so has the tree follow with [`Self::catch_up`].
    pub(crate) const fn session_mut(&mut self) -> Option<&mut SolutionSession> {
        self.session.as_mut()
    }

    /// Returns the latest tree snapshot of the open solution, if any. While the solution loads it may be older than
    /// [`Self::session`].
    pub fn tree(&self) -> Option<Arc<SolutionTree>> {
        self.tree.clone()
    }

    /// Returns how the files nest in the open solution, if any. The tree may still nest them as before.
    pub fn file_nesting(&self) -> Option<FileNestingChoice> {
        self.session.as_ref().map(SolutionSession::file_nesting)
    }

    /// Makes the files nest as `file_nesting` says in the open solution, for as long as Rustide runs (SENEST-005, SENEST-010). The tree follows. Returns
    /// whether a solution is open.
    pub fn set_file_nesting(&mut self, file_nesting: FileNestingChoice, context: &mut Context<'_, Self>) -> bool {
        let Some(session) = &mut self.session else { return false };
        session.set_file_nesting(file_nesting);
        let path = session.solution().path().to_path_buf();
        self.file_nesting.retain(|(known, _)| !is_same_path(known, &path));
        self.file_nesting.push((path, file_nesting));
        self.catch_up(context);
        context.notify();
        true
    }

    /// Returns whether a solution is still loading, which it is until the tree shows everything the load reported.
    pub const fn is_loading(&self) -> bool {
        self.load.is_some() || self.access_task.is_some()
    }

    /// Returns the sentence that says why the solution that was opened last could not be loaded, if that is so, until it closes. A solution whose file was read
    /// is open all the same (NEWPROJ-101).
    pub fn load_failure(&self) -> Option<&str> {
        self.load_failure.as_deref()
    }

    /// Returns whether the language host is still reading projects again, or is about to, such as for another configuration and platform (BUILDCONFIG-021).
    pub fn is_reading_projects(&self) -> bool {
        !self.readings.is_empty() || self.reading_delay.is_some()
    }

    /// Returns the active solution configuration and platform, once the solution file was read or a pair was chosen.
    pub fn configuration_pair(&self) -> Option<(&str, &str)> {
        self.configuration.as_deref().zip(self.platform.as_deref())
    }

    /// Returns whether an agent opened the open solution, or the one that loads. What a person's opening of a solution allows by itself, such as looking for
    /// its tests in the files that were built (TESTEXP-114), a feature leaves alone then.
    pub const fn is_opened_by_agent(&self) -> bool {
        matches!(self.opener, CommandOrigin::Agent(_))
    }

    /// Makes `configuration` and `platform` active for the language services: the projects are evaluated again in the new pair and the code coloring follows
    /// its symbols (BUILDCONFIG-021). Choosing another pair while one is under way drops that one. When whoever is behind it may not have the projects
    /// evaluated, the pair is active, and the projects are read once a person goes on (MCPOPTIONS-065).
    pub fn set_configuration_pair(&mut self, configuration: &str, platform: &str, context: &mut Context<'_, Self>) {
        if self.configuration.as_deref() == Some(configuration) && self.platform.as_deref() == Some(platform) {
            return;
        }
        self.configuration = Some(configuration.to_owned());
        self.platform = Some(platform.to_owned());
        let Some(client) = LanguageHost::client(context) else {
            context.notify();
            return;
        };
        client.set_configuration(configuration, platform);
        if self.session.is_some() {
            match Evaluations::clear(context, EvaluationWork::Load) {
                Ok(clearance) => self.load_again(&client, &clearance, context),
                Err(refusal) => {
                    self.readings.clear();
                    self.put_off_load(context);
                    StatusMessage::set(context, refusal);
                }
            }
        }
        context.notify();
    }

    /// Has the language host behind `client` load the open solution for its language services and read all its projects again except the unloaded ones, as
    /// `clearance` allows.
    fn load_again(&mut self, client: &LanguageHostClient, clearance: &EvaluationClearance, context: &mut Context<'_, Self>) {
        let Some(session) = &self.session else { return };
        let path = session.solution().path().to_path_buf();
        let mut project_paths = session.solution().project_paths();
        project_paths.retain(|project| !session.is_unloaded(project));
        self.is_load_put_off = false;
        self.is_load_outdated = true;
        self.put_off_projects.clear();
        self.forget_changed_projects();
        self.load_workspace(&path, client, clearance.clone(), context);
        self.readings.clear();
        for project in &project_paths {
            self.evaluate(project, client, clearance.clone(), context);
        }
    }

    /// Gives up reading the changed projects, because all are read.
    fn forget_changed_projects(&mut self) {
        self.changed_projects.clear();
        self.reading_delay = None;
    }

    /// Takes in that the language services go without the solution, or that its projects were not read, until a person goes on (MCPOPTIONS-065).
    pub(crate) fn put_off_load(&mut self, context: &mut Context<'_, Self>) {
        if self.session.is_none() {
            return;
        }
        self.is_load_put_off = true;
        LanguageKnowledge::set_loading(context, false);
        LanguageKnowledge::note_gap(context, SolutionGap::Waiting);
        StatusMessage::set(context, Evaluations::refusal_text(EvaluationRefusal::Waits));
    }

    /// Reads what was put off, because a person has just done something for which projects are evaluated (MCPOPTIONS-065). Only [`Evaluations::clear`] calls
    /// this, for a person.
    pub(crate) fn go_on(&mut self, context: &mut Context<'_, Self>) {
        let is_load_put_off = mem::take(&mut self.is_load_put_off);
        let projects = mem::take(&mut self.put_off_projects);
        let Some(client) = LanguageHost::client(context) else { return };
        if !is_load_put_off && projects.is_empty() {
            return;
        }
        StatusMessage::take_back(context, &Evaluations::refusal_text(EvaluationRefusal::Waits));
        let gate = Evaluations::gate(context);
        let clear = |work| gate.decide(EvaluationCause::Person, work).ok();
        if let Some(clearance) = is_load_put_off.then(|| clear(EvaluationWork::Load)).flatten() {
            self.load_again(&client, &clearance, context);
        } else {
            for project in projects {
                if let Some(clearance) = clear(EvaluationWork::Project(project.clone())) {
                    self.evaluate(&project, &client, clearance, context);
                }
            }
        }
        context.notify();
    }

    /// Closes the open solution, if any, and starts opening the solution at `path` in the background.
    ///
    /// For an agent it first looks in the background whether it may use the file (GITBASE-098, MCPOPTIONS-054, MCPOPTIONS-059). When it may not, the solution
    /// that is open stays, and the status bar says why. So it does when the projects may not be evaluated for whoever is behind it (MCPOPTIONS-066), also
    /// because of what an agent has written in an earlier session, which is looked up in the background too (MCPOPTIONS-067).
    pub fn open(&mut self, path: PathBuf, context: &mut Context<'_, Self>) {
        let clearance = Evaluations::clear_opening(context, &path);
        self.open_if_cleared(path, clearance, context);
    }

    /// Does what [`Self::open`] does with the solution that the command line of a session without a window names. Nobody has asked for it just then, so it
    /// waits for a person when an agent has written what the projects are built from, unless the agent of the session could open it itself (MCPOPTIONS-067).
    /// That is known once the settings have been read.
    pub fn open_for_session(&mut self, path: PathBuf, context: &mut Context<'_, Self>) {
        let settings = AgentPermissions::follow_settings_file(context);
        show_opening(&path, context);
        self.access_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            settings.await;
            let opened = service.update(task_context, |this, update_context| {
                this.access_task = None;
                let clearance = Evaluations::clear_opening_for_session(update_context, &path);
                this.open_if_cleared(path, clearance, update_context);
                update_context.notify();
            });
            if opened.is_err() {
                tracing::debug!("the solution of a session was to be opened after its service was gone");
            }
        }));
        context.notify();
    }

    /// Opens the solution at `path` as [`Self::open`] says, with `cleared` as the answer whether its projects may be evaluated.
    fn open_if_cleared(&mut self, path: PathBuf, cleared: Result<EvaluationClearance, String>, context: &mut Context<'_, Self>) {
        let clearance = match cleared {
            Ok(clearance) => clearance,
            Err(refusal) => {
                StatusMessage::set(context, refusal);
                return;
            }
        };
        let (access, origin) = (FileAccess::now(context), CommandDispatcher::origin(context));
        if access.is_unrestricted() && !clearance.has_to_look() {
            self.start(path, clearance, origin, context);
            return;
        }
        show_opening(&path, context);
        let (checked_path, looking) = (path.clone(), clearance.clone());
        let check = context.background_spawn(async move {
            access.check_on_disk(&checked_path)?;
            looking.still_holds().map_err(Evaluations::refusal_text)
        });
        self.access_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let checked = check.await;
            let opened = service.update(task_context, |this, update_context| {
                this.access_task = None;
                // A debugging session can have begun while the disk was asked (DEBUGRUN-080).
                match checked.and_then(|()| check_no_program_is_debugged(update_context)) {
                    Ok(()) => this.start(path, clearance, origin, update_context),
                    Err(refusal) => StatusMessage::set(update_context, refusal),
                }
                update_context.notify();
            });
            if opened.is_err() {
                tracing::debug!("a solution was to be opened after its service was gone");
            }
        }));
        context.notify();
    }

    /// Finds out in the background whether the solution at `path` can be opened for whoever wants it now, and leaves the open one alone (RECENTSLN-010). When
    /// it can, `go_on` runs on behalf of the same one; otherwise the status bar says why not. Until then [`Self::is_loading`] returns `true`, and closing the
    /// solution, or another opening, gives it up.
    pub(crate) fn look_before_opening(&mut self, path: PathBuf, go_on: impl FnOnce(&mut App) + 'static, context: &mut Context<'_, Self>) {
        let (access, origin) = (FileAccess::now(context), CommandDispatcher::origin(context));
        let message = show_opening(&path, context);
        let looked_at = path.clone();
        let look = context.background_spawn(async move {
            access.check_on_disk(&looked_at).map_err(NotOpened::Refused)?;
            SolutionLoad::check(&looked_at).map_err(|error| NotOpened::NotLoaded(not_loaded_message(&error)))
        });
        self.access_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let found = look.await;
            // One update, so that nobody who observes the service sees the old solution as the one that was wanted.
            task_context.update(|app| {
                let ended = service.update(app, |this, update_context| {
                    this.access_task = None;
                    update_context.notify();
                });
                match found {
                    _ if ended.is_err() => tracing::debug!("a solution was to be opened after its service was gone"),
                    Ok(()) => {
                        StatusMessage::take_back(app, &message);
                        CommandDispatcher::run_for(app, origin, go_on);
                    }
                    Err(NotOpened::Refused(refusal)) => StatusMessage::set(app, refusal),
                    Err(NotOpened::NotLoaded(reason)) => {
                        let told = RecentSolutionPlaces::text_about(app, &path, reason, NOT_LOADED);
                        StatusMessage::set_by_reader(app, told);
                    }
                }
            });
        }));
        context.notify();
    }

    /// Closes the open solution, if any, and starts opening the solution at `path`, for whoever wants it now and was just found to be allowed to use it, as
    /// [`Self::look_before_opening`] finds out. `clearance` allows evaluating its projects.
    pub(crate) fn open_checked(&mut self, path: PathBuf, clearance: EvaluationClearance, context: &mut Context<'_, Self>) {
        self.start(path, clearance, CommandDispatcher::origin(context), context);
    }

    /// Returns a number that differs once the solution that is open or loads now is closed, or another one was opened where there was none.
    pub const fn closing_count(&self) -> u64 {
        self.closing_count
    }

    /// Returns a number that differs once Rustide itself has added a project or changed references, or something else has changed the solution file or what
    /// projects are made from, all of which is on the disk by then. What restores packages compares it to find out whether it knew the solution as it is now
    /// (RESTORE-054).
    pub const fn package_change_count(&self) -> u64 {
        self.package_change_count
    }

    /// Returns when the language host was last asked to load the open solution for its language services, or `None` when it never was. They can lack what was
    /// written since (RESTORE-054).
    pub fn language_load_start(&self) -> Option<SystemTime> {
        self.workspace_load.as_ref().map(WorkspaceLoad::start_time)
    }

    /// Closes the open solution, if any, and starts opening the solution at `path`, which `opener` may use, on behalf of `opener` and as `clearance` allows.
    fn start(&mut self, path: PathBuf, clearance: EvaluationClearance, opener: CommandOrigin, context: &mut Context<'_, Self>) {
        // The language host refuses a path that is not absolute (BUILDCONFIG-025), and Rustide can be started with one.
        let path = if path.is_absolute() { path } else { path::absolute(&path).unwrap_or(path) };
        self.close(context);
        self.opener = opener;
        self.opened_path = Some(path.clone());
        show_opening(&path, context);
        self.unread_workspace = Some((path.clone(), clearance.clone()));
        let is_loading = LanguageHost::client(context).is_some();
        LanguageKnowledge::set_loading(context, is_loading);
        let options = self.host_options.clone();
        let load = match SolutionState::key_folder(context) {
            Some(key_folder) => {
                let memory = self.unloaded_memory.get_or_insert_with(|| UnloadedProjectMemory::new(context));
                SolutionLoad::start_without(memory.read(SolutionStateFolder::new(&path, &key_folder)), path, options, clearance)
            }
            None => SolutionLoad::start(path, options, clearance),
        };
        self.follow(load, context);
    }

    /// Has the language host load the solution that was just read for its language services, unless that is not wanted.
    fn open_workspace(&mut self, context: &mut Context<'_, Self>) {
        let Some(((path, clearance), client)) = self.unread_workspace.take().zip(LanguageHost::client(context)) else { return };
        if let (Some(configuration), Some(platform)) = (&self.configuration, &self.platform) {
            client.set_configuration(configuration, platform);
        }
        self.load_workspace(&path, &client, clearance, context);
    }

    /// Has the language host behind `client` load the solution at `path` for its language services, in the place of what it has loaded, as `clearance` allows.
    fn load_workspace(&mut self, path: &Path, client: &LanguageHostClient, clearance: EvaluationClearance, context: &mut Context<'_, Self>) {
        // The host is told of the end of the load before it is asked for the next one, so that two never run at once (RESTORE-012).
        self.workspace_load = None;
        self.workspace_load = Some(WorkspaceLoad::start(client, path, clearance, context));
        LanguageKnowledge::forget_gap(context, SolutionGap::Waiting);
        LanguageKnowledge::note_gap(context, SolutionGap::Loading);
    }

    /// Has the language host load the open solution again, because its packages have changed (RESTORE-012). What it knew before stays in use until then. A load
    /// that is still going on is cancelled first, so that two never run at once. The projects are read again as well, because packages bring properties and
    /// items of their own. Nobody asks for this just then, so it waits for a person when an agent has changed what the projects are made from
    /// (MCPOPTIONS-065).
    pub fn load_language_services_again(&mut self, context: &mut Context<'_, Self>) {
        let Some(client) = LanguageHost::client(context).filter(|_| self.session.is_some()) else { return };
        match Evaluations::clear_for_rustide(context, EvaluationWork::Load) {
            Ok(clearance) => self.load_again(&client, &clearance, context),
            Err(refusal) => {
                tracing::debug!(refusal, "the packages have changed, and the language services go without them for now");
                self.put_off_load(context);
            }
        }
        context.notify();
    }

    /// Closes the open solution, if any, and follows `load`, which is under way already. The language host does not open the
    /// solution for its language services, as it does for [`Self::open`]. Whoever runs this has opened the solution: a person or an agent. `load` has got its
    /// clearance already.
    pub fn open_load(&mut self, load: SolutionLoad, context: &mut Context<'_, Self>) {
        if let Err(refusal) = Evaluations::clear(context, EvaluationWork::Load) {
            tracing::debug!(refusal, "a load goes on that was cleared before");
        }
        self.close(context);
        self.opener = CommandDispatcher::origin(context);
        StatusMessage::set(context, "Opening a solution...");
        self.follow(load, context);
    }

    /// Closes the open solution, if any, stopping its load, and empties the navigation history (NAVHIST-037), the outputs
    /// (OUTPUT-013) and the Error List (ERRORLIST-036). A debugging session ends with the solution that its program belongs to, as by Stop Debugging,
    /// and so does a debugger that is still being started (DEBUGRUN-028).
    pub fn close(&mut self, context: &mut Context<'_, Self>) {
        self.closing_count += 1;
        if let Some(debugging) = DebugService::existing(context) {
            debugging.update(context, DebugService::end_everything);
        }
        NavigationService::clear(context);
        OutputService::clear(context);
        UnfinishedSaves::clear(context);
        ErrorListService::clear(context);
        SolutionBuilds::forget_running(context);
        if self.session.is_some() || self.load.is_some() {
            if let Some(client) = LanguageHost::client(context) {
                client.close_workspace();
            }
            // Given up behind that, so that the host does not say of a load that it was cancelled while the solution still counts as open.
            self.workspace_load = None;
        }
        self.access_task = None;
        self.load_task = None;
        self.build_task = None;
        self.readings.clear();
        self.is_load_put_off = false;
        self.put_off_projects.clear();
        self.unfollowed_files.clear();
        self.follow_task = None;
        self.disk_showing = DiskShowing::default();
        self.forget_changed_projects();
        self.untold_projects = None;
        self.load = None;
        self.is_load_outdated = false;
        self.outcome = None;
        self.opened_path = None;
        self.load_failure = None;
        self.unread_workspace = None;
        self.unloaded_at_opening.clear();
        self.awaited_dependencies.clear();
        self.loading_for_agents.clear();
        self.configuration = None;
        self.platform = None;
        self.opener = CommandOrigin::Rustide;
        LanguageKnowledge::set_loading(context, false);
        for gap in [SolutionGap::Loading, SolutionGap::NewHost, SolutionGap::Waiting] {
            LanguageKnowledge::forget_gap(context, gap);
        }
        AgentFolders::set_solution(context, None);
        OpenSolutionSaves::set_solution(context, None);
        SolutionDocuments::solution_closes(context);
        RememberedWindows::solution_closes(context);
        SolutionState::set_solution(context, None, CommandOrigin::Rustide);
        let closed = self.session.take().map(|session| (session, self.tree.take()));
        StatusMessage::set(context, StatusMessage::READY);
        RecentSolutions::follow_places(context);
        context.notify();
        if let Some(closed) = closed {
            drop_in_background(closed, context);
        }
    }

    /// Takes in that `files` and the empty `folders`, all given as absolute paths, were just made on the disk. The projects whose patterns take them have them
    /// at once, and the tree follows (FILEOP-012). The language services hear of the source files among them before this returns, so a document opened next is
    /// in its project from the start (FILEOP-192). Then the language host reads the projects that changed, and no others, again, and what it finds replaces
    /// what was expected. Without a language host the expected change is all there is.
    pub fn add_items(&mut self, files: &[PathBuf], folders: &[PathBuf], context: &mut Context<'_, Self>) {
        self.follow_seen_files(files.iter().chain(folders).cloned().collect(), context);
        let Some(session) = &mut self.session else { return };
        let changed = session.add_items(files, folders);
        if changed.is_empty() {
            return;
        }
        if let Some(client) = LanguageHost::client(context) {
            for project in &changed {
                let sources = self.new_sources(project);
                if !sources.is_empty() {
                    client.add_source_files(project, &sources);
                }
                self.read_again(project, &client, context);
            }
        }
        self.catch_up(context);
        context.notify();
    }

    /// Takes in that the file of the project at `project` was just changed to reference the projects `added` too and those of `removed` no more, all given as
    /// absolute paths. The project has the change at once, and the tree follows (REFS-006). Then the language host reads that project, and no other one, again,
    /// and loads the solution again for its language services, so that they know the names of the referenced projects (REFS-011). When
    /// whoever is behind it may not have that done, it is put off until a person goes on (MCPOPTIONS-065). Nothing happens when the open solution does not have
    /// the project, because it was opened meanwhile (REFS-057). Returns whether it has it.
    pub fn change_references(&mut self, project: &Path, added: &[PathBuf], removed: &[PathBuf], context: &mut Context<'_, Self>) -> bool {
        let Some(session) = self.session.as_mut().filter(|session| session.project_state(project).is_some()) else { return false };
        session.change_references(project, added, removed);
        self.package_change_count += 1;
        let path = session.solution().path().to_path_buf();
        if let Some(client) = LanguageHost::client(context) {
            self.read_again(project, &client, context);
            self.load_changed_workspace(&path, &client, context);
        }
        self.catch_up(context);
        context.notify();
        true
    }

    /// Takes in that the file of the project at `project` was just changed to reference other packages (NUGET-037). The language host reads that project, and
    /// no other one, again. The language services load the solution again once the packages are restored (RESTORE-012). Nothing happens when the open solution
    /// does not have the project, because it was opened meanwhile. Returns whether it has it.
    pub fn change_packages(&mut self, project: &Path, context: &mut Context<'_, Self>) -> bool {
        if self.session.as_ref().is_none_or(|session| session.project_state(project).is_none()) {
            return false;
        }
        self.package_change_count += 1;
        if let Some(client) = LanguageHost::client(context) {
            self.read_again(project, &client, context);
        }
        context.notify();
        true
    }

    /// Has the language host behind `client` load the solution at `path` again for its language services, because Rustide has just changed what it is made
    /// from. When whoever is behind it may not have that done, it is put off until a person goes on (MCPOPTIONS-065).
    fn load_changed_workspace(&mut self, path: &Path, client: &LanguageHostClient, context: &mut Context<'_, Self>) {
        match Evaluations::clear(context, EvaluationWork::Load) {
            Ok(clearance) => self.load_workspace(path, client, clearance, context),
            Err(_) => self.put_off_load(context),
        }
    }

    /// Takes in `solution`, which is the solution file of the open solution as Rustide itself has just changed it. What is known of its projects stays. Those
    /// that are new are there at once, as loading, and the tree follows (NEWPROJ-067); whoever subscribed hears of each ([`SolutionEvent::ProjectAdded`]).
    /// The language host reads the new ones, and no others, and loads the solution again for its language services. When whoever is behind it may not have
    /// that done, it is put off until a person goes on, and the new ones are loading until then (MCPOPTIONS-065). A project that cannot be read, or that no
    /// language host is there to read, stays as one that failed.
    pub fn take_changed_solution(&mut self, solution: SolutionFile, context: &mut Context<'_, Self>) {
        let path = solution.path().to_path_buf();
        let Some(added) = self.replace_solution(solution, context) else { return };
        if let Some(client) = LanguageHost::client(context) {
            for project in &added {
                self.read_again(project, &client, context);
            }
            self.load_changed_workspace(&path, &client, context);
        } else {
            for project in &added {
                self.fail_loading(project, NO_HOST);
            }
        }
        self.catch_up(context);
        context.notify();
        for project in added {
            context.emit(SolutionEvent::ProjectAdded { path: project });
        }
    }

    /// Puts `solution` in the place of the solution file as it was, and returns the projects that are new; `None` when no solution is open.
    fn replace_solution(&mut self, solution: SolutionFile, context: &mut Context<'_, Self>) -> Option<Vec<PathBuf>> {
        let session = self.session.as_mut()?;
        let unloaded_before = session.unloaded_projects();
        let added = session.replace_solution(solution);
        if unloaded_before != session.unloaded_projects() {
            // One that comes back into the solution later is loaded.
            self.remember_unloaded(context);
        }
        self.package_change_count += 1;
        let gate = Evaluations::gate(context);
        for project in &added {
            // Nobody knows yet what is read for it, so every file that an agent writes counts for it (MCPOPTIONS-061).
            gate.set_inputs(project, None);
        }
        Some(added)
    }

    /// Tells whoever subscribed that the project at `project`, which the open solution has, was created together with the solution, as
    /// [`Self::take_changed_solution`] tells it of one that was added (NEWPROJ-043).
    pub fn tell_created(&self, project: PathBuf, context: &mut Context<'_, Self>) {
        if self.session.as_ref().is_some_and(|session| session.project_state(&project).is_some()) {
            context.emit(SolutionEvent::ProjectAdded { path: project });
        }
    }

    /// Records that the project at `project` could not be read because of `reason`, if it is still loading. One that was read before stays as it was then.
    fn fail_loading(&mut self, project: &Path, reason: &str) {
        let Some(session) = &mut self.session else { return };
        if matches!(session.project_state(project), Some(ProjectState::Loading)) {
            session.apply_project_outcome(project, ProjectEvaluationOutcome::Failed { message: reason.to_owned() });
        }
    }

    /// Takes in that something else than a file operation of the Solution Explorer has made, changed or removed the files at `paths`, all absolute, such as a
    /// Git operation (OUTSIDE-066). They are looked at and compared with the projects in the background, once the solution is loaded. Then the projects whose
    /// patterns take them get those that are there and lose those that are gone, the tree follows, and only what changed is read again, as Rustide's own doing
    /// (MCPOPTIONS-065). Half a second later so are the projects that are made from one of the files, and the language services load the solution again then
    /// (OUTSIDE-070). When the solution file is among them, its projects come and go with it, and what is known of the others stays (OUTSIDE-073). Tell the
    /// language host of changed files by [`LanguageHost::tell_of_changed_files`]; this does not.
    pub fn follow_files(&mut self, paths: Arc<[PathBuf]>, context: &mut Context<'_, Self>) {
        self.follow_renamed_files((paths, Arc::default()), Arc::default(), Arc::default(), context);
    }

    /// Does what [`Self::follow_files`] does, for the empty folders at `folders` too, which the projects show by themselves (FILEOP-012). Those of `renames`,
    /// each given with the path that it had and the one that it has, stay in the projects that name them in entries, which have been changed as `project_files`
    /// says (FILEOP-091).
    pub(crate) fn follow_renamed_files(
        &mut self,
        (files, folders): (Arc<[PathBuf]>, Arc<[PathBuf]>),
        renames: Arc<[(PathBuf, PathBuf)]>,
        project_files: Arc<[ProjectFileChange]>,
        context: &mut Context<'_, Self>,
    ) {
        self.follow_unfollowed(UnfollowedFiles { folders, renames, project_files, ..UnfollowedFiles::of(files, ChangeSource::Operation) }, context);
    }

    /// Does what [`Self::follow_files`] does, for the empty folders at `folders` too. Each project file of `without_entry` does not name the files and folders
    /// given with it any more, so that its project loses them, whether or not they are still there (FILEOP-091).
    pub fn follow_removed_files(
        &mut self,
        files: Arc<[PathBuf]>,
        folders: Arc<[PathBuf]>,
        without_entry: Arc<[(PathBuf, EntryRemoval)]>,
        context: &mut Context<'_, Self>,
    ) {
        self.follow_unfollowed(UnfollowedFiles { folders, without_entry, ..UnfollowedFiles::of(files, ChangeSource::Operation) }, context);
    }

    /// Does what [`Self::follow_renamed_files`] does for files that came into a project, were moved or are linked to, whose project files were changed as
    /// `plan` says (FILEOP-091, FILEOP-122).
    pub(crate) fn follow_transfer(
        &mut self,
        (files, folders): (Arc<[PathBuf]>, Arc<[PathBuf]>),
        renames: Arc<[(PathBuf, PathBuf)]>,
        plan: &TransferPlan,
        context: &mut Context<'_, Self>,
    ) {
        let (without_entry, with_entry, project_files) = (plan.without_entry().into(), plan.with_entry().into(), plan.project_files().into());
        let unfollowed = UnfollowedFiles { folders, renames, without_entry, with_entry, project_files, ..UnfollowedFiles::of(files, ChangeSource::Operation) };
        self.follow_unfollowed(unfollowed, context);
    }

    /// Takes in that something has changed at `paths` in the folder of a project that shows all files, if there is one. The projects follow as far as their
    /// patterns take the files.
    pub(crate) fn follow_seen_files(&mut self, paths: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        if self.session.as_ref().is_none_or(|session| session.shown_disk().projects().next().is_none()) {
            return;
        }
        self.follow_unfollowed(UnfollowedFiles::of(paths.into(), ChangeSource::Seen), context);
    }

    /// Lets the projects follow `unfollowed`, unless there is nothing in it or no solution.
    fn follow_unfollowed(&mut self, unfollowed: UnfollowedFiles, context: &mut Context<'_, Self>) {
        if (unfollowed.files.is_empty() && unfollowed.folders.is_empty()) || (self.session.is_none() && self.load.is_none()) {
            return;
        }
        self.unfollowed_files.push(unfollowed);
        self.compare_files(context);
    }

    /// Compares the files that wait for it with the projects, unless the solution is still loading or another comparison runs: the end of both comes back here.
    fn compare_files(&mut self, context: &mut Context<'_, Self>) {
        if self.load.is_some() || self.follow_task.is_some() || self.unfollowed_files.is_empty() {
            return;
        }
        let waiting = mem::take(&mut self.unfollowed_files);
        let is_any_changed_by_operation = waiting.iter().any(|unfollowed| unfollowed.source == ChangeSource::Operation);
        let source = if is_any_changed_by_operation { ChangeSource::Operation } else { ChangeSource::Seen };
        // What was only seen means less, so it is compared by itself afterwards.
        let (files, later): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|unfollowed| unfollowed.source == source);
        self.unfollowed_files = later;
        let Some(session) = self.session.clone() else { return };
        let compared = context.background_spawn(async move {
            let named: Vec<PathBuf> = files.iter().flat_map(|unfollowed| unfollowed.files.iter().cloned()).collect();
            let seen = match source {
                ChangeSource::Operation => SeenItems { files: named, folders: Vec::new() },
                // Another program can have moved a whole folder, of which only its own path is known.
                ChangeSource::Seen => SeenItems::at(&session, &named),
            };
            let changed = ChangedFiles::on_disk(seen.files.iter().map(PathBuf::as_path));
            let folders = files.iter().flat_map(|unfollowed| unfollowed.folders.iter()).chain(&seen.folders);
            let changed = changed.with_folders_on_disk(folders.map(PathBuf::as_path));
            let changed = changed.with_renames_on_disk(files.iter().flat_map(|unfollowed| unfollowed.renames.iter()));
            let without_entry = files.iter().flat_map(|unfollowed| unfollowed.without_entry.iter().cloned());
            let changed = without_entry.fold(changed, |known, (project, removal)| known.with_removed_entries(project, removal));
            let with_entry = files.iter().flat_map(|unfollowed| unfollowed.with_entry.iter().cloned());
            let changed = with_entry.fold(changed, |known, (project, items)| known.with_added_entries(project, items));
            let changed = changed.with_project_files(files.iter().flat_map(|unfollowed| unfollowed.project_files.iter().cloned()));
            let change = match source {
                ChangeSource::Operation => OutsideChange::find(&session, &changed),
                ChangeSource::Seen => OutsideChange { revisions: session.compare(&changed), remade_projects: Vec::new(), solution: None },
            };
            let listed = read_changed_folders(session.shown_disk(), &changed_paths(&files));
            Compared { change, listed, session, files }
        });
        self.follow_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let finished = compared.await;
            if service.update(task_context, |this, update_context| this.take_over(finished, update_context)).is_err() {
                tracing::debug!("files were compared with the projects after their service was gone");
            }
        }));
    }

    /// Takes over what `compared` says, which comparing files with the session as it was then gave, and has those projects read again that changed. When
    /// one of them was read again meanwhile, or Rustide itself changed the solution file, the files are compared once more, which finds nothing new for the
    /// others.
    fn take_over(&mut self, compared: Compared, context: &mut Context<'_, Self>) {
        self.follow_task = None;
        let Compared { change, listed, session: compared, files } = compared;
        let OutsideChange { revisions, remade_projects, solution } = change;
        let is_same_solution = self.session.as_ref().is_some_and(|session| session.has_solution_of(&compared));
        if solution.is_some() && !is_same_solution {
            self.unfollowed_files.extend(files.iter().cloned());
        }
        self.follow_projects(remade_projects, solution.filter(|_| is_same_solution), context);
        // Together with what the projects lose and get, so that no file shows for a moment as one that is not in its project.
        let Some(session) = &mut self.session else { return };
        let is_disk_changed = session.set_folder_listings(listed);
        let (taken, outdated): (Vec<_>, Vec<_>) = revisions.into_iter().partition(|revision| session.revise(revision));
        if !outdated.is_empty() {
            self.unfollowed_files.extend(files);
        }
        if !taken.is_empty() {
            self.read_revised(&taken, context);
        }
        if !taken.is_empty() || is_disk_changed {
            self.catch_up(context);
            context.notify();
        }
        self.compare_files(context);
        // The projects as they were before can be large.
        drop_in_background((taken, outdated, compared), context);
    }

    /// Takes in that something else changed what the projects `remade` are made from, and that the solution file is `solution` now, when that changed too. The
    /// projects are read again soon, and so are those that are new in the solution (OUTSIDE-070, OUTSIDE-073).
    fn follow_projects(&mut self, remade: Vec<PathBuf>, solution: Option<Result<SolutionFile, WorkspaceError>>, context: &mut Context<'_, Self>) {
        let pairs_before = if matches!(solution, Some(Ok(_))) { self.project_pairs() } else { HashMap::new() };
        let added = match solution {
            Some(Ok(changed)) => self.replace_solution(changed, context),
            Some(Err(error)) => {
                let path = self.session.as_ref().map(|session| session.solution().path().to_path_buf());
                let text = format!("The solution stays as it was, because its file could not be read again: {error}");
                StatusMessage::set_naming_files(
                    context,
                    text,
                    path.into_iter().collect(),
                    "The solution stays as it was, because its file could not be read again.",
                );
                None
            }
            None => None,
        };
        if added.is_none() && remade.is_empty() {
            return;
        }
        let Some(session) = &self.session else { return };
        self.package_change_count += 1;
        let is_known = |project: &Path| session.project_state(project).is_some();
        self.readings.retain(|project, _| is_known(project));
        self.put_off_projects.retain(|project| is_known(project));
        let is_solution_changed = added.is_some();
        // What a project is read in comes from the solution file too (BUILDCONFIG-024).
        let pairs_now = if is_solution_changed { self.project_pairs() } else { HashMap::new() };
        let has_other_pair = |project: &PathBuf| pairs_before.get(project).zip(pairs_now.get(project)).is_some_and(|(before, now)| before != now);
        let given_other_pairs: Vec<PathBuf> = pairs_now.keys().filter(|project| has_other_pair(project)).cloned().collect();
        let projects: BTreeSet<PathBuf> =
            remade.into_iter().chain(added.into_iter().flatten()).chain(given_other_pairs).filter(|project| is_known(project)).collect();
        self.untold_projects.get_or_insert_default().extend(projects.iter().cloned());
        if is_solution_changed {
            context.emit(SolutionEvent::SolutionFileChanged);
        }
        self.read_soon(projects.into_iter().collect(), context);
        self.catch_up(context);
        context.notify();
    }

    /// Returns the configuration and platform, in lower case, that the solution file gives each project in the active pair (BUILDCONFIG-023).
    fn project_pairs(&self) -> HashMap<PathBuf, (String, String)> {
        let Some((session, (configuration, platform))) = self.session.as_ref().zip(self.configuration_pair()) else { return HashMap::new() };
        let configurations = session.solution().configurations();
        let pair_of = |project: &Path| {
            let selection = configurations.selection_for(project, configuration, platform);
            (selection.configuration.to_lowercase(), selection.platform.to_lowercase())
        };
        session.solution().project_paths().into_iter().map(|project| (project.clone(), pair_of(&project))).collect()
    }

    /// Has `projects` read again, and the solution loaded again for the language services, once no further change is to be expected (OUTSIDE-070).
    fn read_soon(&mut self, projects: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        if LanguageHost::client(context).is_none() {
            for project in &projects {
                self.fail_loading(project, NO_HOST);
            }
            self.tell_of_read_projects(context);
            return;
        }
        for project in &projects {
            // An answer that is still to come is about the project as it was before.
            self.readings.remove(project);
        }
        self.changed_projects.extend(projects);
        if self.reading_delay.is_none() {
            let delay = context.background_executor().timer(READING_DELAY);
            self.reading_delay = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                delay.await;
                if service.update(task_context, Self::read_changed_projects).is_err() {
                    tracing::debug!("changed projects were to be read after their service was gone");
                }
            }));
        }
    }

    /// Reads the projects that something else has changed, and has the solution loaded again for the language services.
    fn read_changed_projects(&mut self, context: &mut Context<'_, Self>) {
        self.reading_delay = None;
        let projects = mem::take(&mut self.changed_projects);
        let path = self.session.as_ref().map(|session| session.solution().path().to_path_buf());
        if let Some((path, client)) = path.zip(LanguageHost::client(context)) {
            for project in &projects {
                self.read_again(project, &client, context);
            }
            self.load_changed_workspace(&path, &client, context);
        }
        self.tell_of_read_projects(context);
        context.notify();
    }

    /// Tells that the projects that something else has changed were read again, once all were.
    fn tell_of_read_projects(&mut self, context: &mut Context<'_, Self>) {
        let is_put_off = self.is_load_put_off || !self.put_off_projects.is_empty();
        if is_put_off || self.is_reading_projects() {
            return;
        }
        if let Some(projects) = self.untold_projects.take() {
            context.emit(SolutionEvent::ProjectsReadAgain { projects: projects.into_iter().collect() });
        }
    }

    /// Tells the language services of the new source files in `revisions` and has their projects read again, or the whole solution when there are too many.
    fn read_revised(&mut self, revisions: &[ProjectRevision], context: &mut Context<'_, Self>) {
        let Some(client) = LanguageHost::client(context) else { return };
        let source_count: usize = revisions.iter().map(|revision| revision.new_sources().len()).sum();
        if source_count > TOLD_SOURCES_LIMIT {
            if let Ok(clearance) = Evaluations::clear(context, EvaluationWork::Load) {
                self.load_again(&client, &clearance, context);
            } else {
                // What the projects are read for now lacks the new files.
                self.readings.clear();
                self.forget_changed_projects();
                self.put_off_load(context);
            }
            return;
        }
        for revision in revisions {
            if !revision.new_sources().is_empty() {
                client.add_source_files(revision.project_path(), revision.new_sources());
            }
            if !self.changed_projects.contains(revision.project_path()) {
                self.read_again(revision.project_path(), &client, context);
            }
        }
    }

    /// Returns the files that were just added to the project at `project` and that it compiles. The items that it had before are not looked at.
    fn new_sources(&self, project: &Path) -> Vec<PathBuf> {
        let Some(ProjectState::Loaded(loaded)) = self.session.as_ref().and_then(|session| session.project_state(project)) else { return Vec::new() };
        loaded.items.latest().iter().filter(|item| item.item_type == LoadedProject::COMPILED_ITEM).map(|item| PathBuf::from(&item.path)).collect()
    }

    /// Has the language host behind `client` read the project at `project` again. While it does so already, that request is cancelled, because its answer may
    /// lack the latest change. When whoever is behind it may not have the project evaluated, that is put off until a person goes on (MCPOPTIONS-065). An
    /// unloaded project is not read (SECTX-058).
    fn read_again(&mut self, project: &Path, client: &LanguageHostClient, context: &mut Context<'_, Self>) {
        if self.session.as_ref().is_some_and(|session| session.is_unloaded(project)) {
            return;
        }
        match Evaluations::clear(context, EvaluationWork::Project(project.to_path_buf())) {
            Ok(clearance) => self.evaluate(project, client, clearance, context),
            Err(_) => self.put_off_reading(project, context),
        }
    }

    /// Reads the project at `project` again only once a person goes on, and says so.
    fn put_off_reading(&mut self, project: &Path, context: &mut Context<'_, Self>) {
        // An answer that is still to come is about the project as it was before.
        self.readings.remove(project);
        self.put_off_projects.insert(project.to_path_buf());
        StatusMessage::set(context, Evaluations::refusal_text(EvaluationRefusal::Waits));
        context.notify();
    }

    /// Drops what was read of the project at `project`, which an agent loads that may not do so any more, and says `refusal`. What it references is not loaded
    /// either. It is read again once a person goes on (SECTX-060, MCPOPTIONS-066).
    fn drop_loading(&mut self, project: &Path, refusal: String, context: &mut Context<'_, Self>) {
        self.awaited_dependencies.remove(project);
        self.put_off_reading(project, context);
        StatusMessage::set(context, refusal);
    }

    /// Has the language host behind `client` read the project at `project` again, as `clearance` allows. What an agent has written in another Rustide is looked
    /// up in the background first, so that no host is started for it (MCPOPTIONS-067).
    fn evaluate(&mut self, project: &Path, client: &LanguageHostClient, clearance: EvaluationClearance, context: &mut Context<'_, Self>) {
        if !clearance.has_to_look() {
            self.start_reading(project, client, clearance, context);
            return;
        }
        let looking = clearance.clone();
        let look = context.background_spawn(async move { looking.still_holds() });
        let (read_project, client) = (project.to_path_buf(), client.clone());
        let task = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let looked = look.await;
            let is_taken = service.update(task_context, |this, update_context| match looked {
                Ok(()) => this.start_reading(&read_project, &client, clearance, update_context),
                Err(_) => this.put_off_reading(&read_project, update_context),
            });
            if is_taken.is_err() {
                tracing::debug!("a project was to be read again after its service was gone");
            }
        });
        self.readings.insert(project.to_path_buf(), task);
    }

    /// Asks the language host behind `client` for the project at `project`, which `clearance` allows.
    fn start_reading(&mut self, project: &Path, client: &LanguageHostClient, clearance: EvaluationClearance, context: &mut Context<'_, Self>) {
        let Some(session) = &self.session else { return };
        let evaluation = client.evaluate_project(session.solution().path(), project, clearance.clone());
        let task = Self::follow_reading(project.to_path_buf(), evaluation, clearance, context);
        self.readings.insert(project.to_path_buf(), task);
    }

    /// Returns the task that takes in what `evaluation` finds in the project at `project`. When `clearance` does not hold any more by then, because an agent
    /// has written meanwhile what the project is made from, it is dropped unread (MCPOPTIONS-066).
    fn follow_reading(project: PathBuf, evaluation: PendingEvaluation, clearance: EvaluationClearance, context: &mut Context<'_, Self>) -> Task<()> {
        context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let mut outcome = evaluation.await;
            if outcome.is_ok()
                && let Err(refusal) = task_context.background_spawn(async move { clearance.still_holds() }).await
            {
                outcome = Err(refusal.into());
            }
            let is_taken = service.update(task_context, |this, update_context| {
                let loader = this.loading_for_agents.remove(&project);
                match loader.map_or(Ok(()), |origin| AgentPermissions::check_going_on_for(update_context, origin, &[&OPEN_SOLUTIONS])) {
                    Ok(()) => this.finish_reading(&project, outcome, update_context),
                    Err(refusal) => this.drop_loading(&project, refusal, update_context),
                }
            });
            if is_taken.is_err() {
                tracing::debug!("a project was read again after its service was gone");
            }
        })
    }

    /// Takes in the `outcome` of reading the project at `project` again. A project that cannot be evaluated any more keeps what was expected of it, but counts
    /// as failed (OUTSIDE-072). Without an answer it is left as it was, and a project of which nothing was known yet has failed then.
    fn finish_reading(&mut self, project: &Path, outcome: Result<ProjectEvaluationOutcome, WorkspaceError>, context: &mut Context<'_, Self>) {
        self.readings.remove(project);
        note_inputs(project, outcome.as_ref().ok(), context);
        match outcome {
            Ok(evaluated @ ProjectEvaluationOutcome::Evaluated { .. }) => {
                if let Some(session) = &mut self.session {
                    if let Some(ProjectState::Outdated { message, .. }) = session.project_state(project) {
                        StatusMessage::take_back(context, &not_read_again_message(project, message));
                    }
                    let replaced = session.project_state(project).cloned();
                    session.apply_project_outcome(project, evaluated);
                    drop_in_background(replaced, context);
                    self.catch_up(context);
                    context.notify();
                }
                self.load_awaited_dependencies(project, context);
            }
            Ok(ProjectEvaluationOutcome::Failed { message }) => self.mark_unreadable(project, message, context),
            Err(WorkspaceError::NotCleared(_)) => self.put_off_reading(project, context),
            Err(error) => self.keep_expected(project, &error.to_string(), context),
        }
        self.tell_of_read_projects(context);
    }

    /// Takes in that the project at `project` cannot be evaluated because of `message`, and says so in the status bar when it could be before, or something
    /// else has changed it (OUTSIDE-072).
    fn mark_unreadable(&mut self, project: &Path, message: String, context: &mut Context<'_, Self>) {
        tracing::warn!(?project, message, "a changed project cannot be evaluated");
        let Some(session) = &mut self.session else { return };
        let was_evaluated = session.project_state(project).is_some_and(|state| state.last_evaluated().is_some());
        let is_changed_outside = self.untold_projects.as_ref().is_some_and(|projects| projects.contains(project));
        if was_evaluated || is_changed_outside {
            let text = not_read_again_message(project, &message);
            StatusMessage::set_naming_files(context, text, vec![project.to_path_buf()], "A changed project could not be read again.");
        }
        session.mark_unreadable(project, message);
        self.catch_up(context);
        context.notify();
    }

    /// Leaves what was expected of the project at `project`, which could not be read because of `reason`.
    fn keep_expected(&mut self, project: &Path, reason: &str, context: &mut Context<'_, Self>) {
        tracing::warn!(?project, reason, "a changed project could not be read again");
        self.fail_loading(project, reason);
        self.catch_up(context);
        context.notify();
    }

    /// Applies the events of `load` as they arrive.
    fn follow(&mut self, load: SolutionLoad, context: &mut Context<'_, Self>) {
        let events = load.events().clone();
        self.load = Some(load);
        self.load_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            while let Ok(event) = events.recv().await {
                let arrived = iter::once(event).chain(iter::from_fn(|| events.try_recv().ok())).take(EVENTS_PER_TURN);
                let Ok(applied_count) = service.update(task_context, |this, update_context| this.apply(arrived, update_context)) else { break };
                if applied_count == EVENTS_PER_TURN {
                    // Waiting for a task that does nothing lets the UI thread do what came in meanwhile.
                    task_context.spawn(async |_| ()).await;
                }
            }
        }));
        context.notify();
    }

    /// Begins with `solution`, whose file was read and whose projects are still to come: tells everyone who follows the open solution, and leaves out the
    /// projects that are unloaded.
    fn begin_with(&mut self, solution: SolutionFile, context: &mut Context<'_, Self>) {
        let loading = format!("Loading the projects of {}...", solution.name());
        StatusMessage::set_naming_files(context, loading, vec![solution.path().to_path_buf()], "Loading the projects of a solution...");
        let folder = FolderPlace::with_followed_path(solution.folder(), solution.followed_folder().map(Path::to_path_buf));
        AgentFolders::set_solution(context, Some(folder));
        Evaluations::gate(context).set_projects(solution.project_paths());
        OpenSolutionSaves::set_solution(context, Some(solution.path()));
        SolutionState::set_solution(context, Some(solution.path()), self.opener);
        SolutionDocuments::solution_opened(context, self.opener);
        RememberedWindows::solution_opened(context, self.opener);
        RecentSolutions::note_opened(context, solution.path());
        let (configuration, platform) = solution.configurations().default_pair();
        self.configuration = Some(configuration);
        self.platform = Some(platform);
        let unloaded = mem::take(&mut self.unloaded_at_opening);
        if let Some(client) = LanguageHost::client(context) {
            client.set_unloaded_projects(&unloaded);
        }
        self.open_workspace(context);
        let chosen = self.file_nesting.iter().find(|(path, _)| is_same_path(path, solution.path())).map(|(_, choice)| *choice);
        let mut session = SolutionSession::new(solution);
        session.set_file_nesting(chosen.unwrap_or_default());
        for project in &unloaded {
            session.unload(project);
        }
        self.session = Some(session);
        self.recall_shown_files(context);
    }

    /// Applies `events` of the load, in order, and returns how many there were.
    fn apply(&mut self, events: impl Iterator<Item = SolutionLoadEvent>, context: &mut Context<'_, Self>) -> usize {
        let mut applied_count = 0;
        for event in events {
            applied_count += 1;
            match event {
                SolutionLoadEvent::ProjectsUnloaded(projects) => self.unloaded_at_opening = projects,
                SolutionLoadEvent::SolutionRead(solution) => self.begin_with(solution, context),
                // The answers to the later reading count, whichever come first.
                SolutionLoadEvent::ProjectEvaluated { .. } if self.is_load_outdated => {}
                SolutionLoadEvent::ProjectEvaluated { project_path, outcome } => {
                    note_inputs(&project_path, Some(&outcome), context);
                    if let Some(session) = &mut self.session {
                        session.apply_project_outcome(&project_path, outcome);
                    }
                }
                SolutionLoadEvent::SaveRecovered { target, temporary_path, recovery } => {
                    self.take_in(RecoveredSave { target, temporary_path, recovery }, context);
                }
                SolutionLoadEvent::Finished => self.outcome = Some(TextByReader::new(StatusMessage::READY)),
                SolutionLoadEvent::Failed(error) if self.is_load_outdated => {
                    tracing::warn!(%error, "the first reading of the projects failed after a later one had replaced it");
                    self.outcome = Some(TextByReader::new(StatusMessage::READY));
                }
                SolutionLoadEvent::Failed(error) => {
                    if self.unread_workspace.take().is_some() {
                        LanguageKnowledge::set_loading(context, false);
                    }
                    if let Some(session) = &mut self.session {
                        session.fail_loading_projects(&error.to_string());
                    }
                    let message = not_loaded_message(&error);
                    self.load_failure = Some(message.clone().into());
                    self.outcome = Some(match &self.opened_path {
                        Some(path) => RecentSolutionPlaces::text_about(context, path, message, NOT_LOADED),
                        None => TextByReader::new(message),
                    });
                }
            }
        }
        self.catch_up(context);
        context.notify();
        applied_count
    }

    /// Tells what became of `save`, which was cut off in the solution, and reads its project again when that was read before with the old text. The language
    /// host hears of the file, and the file joins its projects when it was missing, unless nothing of the solution can have been read yet (DIAG-016).
    fn take_in(&mut self, save: RecoveredSave, context: &mut Context<'_, Self>) {
        if save.recovery == SaveRecovery::Finished && self.session.is_some() {
            LanguageHost::tell_of_changed_files(context, vec![save.target.clone()]);
        }
        let state = self.session.as_ref().and_then(|session| session.project_state(&save.target));
        let is_read_project = matches!(state, Some(ProjectState::Loaded(_) | ProjectState::Failed { .. } | ProjectState::Outdated { .. }));
        if save.recovery == SaveRecovery::Finished && !is_read_project {
            self.follow_files(Arc::from([save.target.clone()]), context);
        }
        if save.recovery == SaveRecovery::Finished
            && is_read_project
            && let Some(client) = LanguageHost::client(context)
        {
            self.read_again(&save.target, &client, context);
        }
        UnfinishedSaves::report(context, save);
    }

    /// Starts building the session's tree when the latest one is older, and ends the load when nothing is left to build after
    /// its last event. While a build runs it does neither: the end of that build comes back here.
    pub(crate) fn catch_up(&mut self, context: &mut Context<'_, Self>) {
        if self.build_task.is_some() {
            return;
        }
        let shown_version = self.tree.as_ref().map(|tree| tree.version());
        if let Some(session) = self.session.as_ref().filter(|session| Some(session.version()) != shown_version) {
            let snapshot = session.clone();
            let build = context.background_spawn(async move { Arc::new(snapshot.build_tree()) });
            self.build_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let tree = build.await;
                if service.update(task_context, |this, update_context| this.show_tree(tree, update_context)).is_err() {
                    tracing::debug!("a solution tree was built after its service was gone");
                }
            }));
        } else if let Some(outcome) = self.outcome.take() {
            self.load = None;
            StatusMessage::set_by_reader(context, outcome);
            RecentSolutions::follow_places(context);
            self.compare_files(context);
        }
    }

    /// Makes `tree`, whose build just ended, the latest one.
    fn show_tree(&mut self, tree: Arc<SolutionTree>, context: &mut Context<'_, Self>) {
        self.build_task = None;
        let replaced = self.tree.replace(tree);
        self.catch_up(context);
        if self.build_task.is_none() {
            // While projects still arrive, the disk is not asked beside the builds. The last build comes back here.
            self.find_project_places(context);
        }
        context.notify();
        if let Some(replaced) = replaced {
            drop_in_background(replaced, context);
        }
    }
}

/// Returns every path that `files` name, also those that something had before.
fn changed_paths(files: &[UnfollowedFiles]) -> Vec<PathBuf> {
    let named = files.iter().flat_map(|unfollowed| unfollowed.files.iter().chain(unfollowed.folders.iter()));
    let renamed = files.iter().flat_map(|unfollowed| unfollowed.renames.iter()).flat_map(|(old, new)| [old, new]);
    named.chain(renamed).cloned().collect()
}

/// Returns the files of the projects that `project` references.
fn referenced_projects(project: &LoadedProject) -> impl Iterator<Item = PathBuf> {
    project.project_references.iter().map(|reference| normalize_lexically(Path::new(reference)))
}

/// Returns what the status bar says when the project at `project`, which has changed, cannot be evaluated because of `message` (OUTSIDE-072).
fn not_read_again_message(project: &Path, message: &str) -> String {
    let name = project.file_name().unwrap_or_default().to_string_lossy();
    format!("{name} could not be read again: {message}")
}

/// Checks on the disk that whoever has `access` may open the solution at `path`, and that it can be opened (RECENTSLN-010, RECENTSLN-012). This blocks, so it
/// belongs on a background thread.
///
/// # Errors
///
/// Returns why not. An agent learns of a file that it may not use only that it may not use it.
pub(crate) fn check_can_open(path: &Path, access: &FileAccess) -> Result<(), String> {
    access.check_on_disk(path)?;
    SolutionLoad::check(path).map_err(|error| not_loaded_message(&error))
}

/// Returns what the status bar says when a solution cannot be loaded because of `error`.
fn not_loaded_message(error: &WorkspaceError) -> String {
    format!("The solution could not be loaded: {error}")
}

/// Tells the gate which files the evaluation of the project at `project` with `outcome` read. Without a result nobody knows them (MCPOPTIONS-061). When it is
/// known by that that no project reads what an agent has written, the note about it goes (MCPOPTIONS-067).
fn note_inputs(project: &Path, outcome: Option<&ProjectEvaluationOutcome>, app: &mut App) {
    let inputs = match outcome {
        Some(ProjectEvaluationOutcome::Evaluated { project: evaluated }) => evaluated.input_files.as_ref(),
        Some(ProjectEvaluationOutcome::Failed { .. }) | None => None,
    };
    Evaluations::gate(app).set_inputs(project, inputs.map(|files| files.iter().map(PathBuf::from).collect()));
    Evaluations::settle_notes(app);
}

/// Why a solution that was looked at is not opened.
enum NotOpened {
    /// Whoever wants it may not use it. The sentence tells nothing of the file.
    Refused(String),
    /// It cannot be loaded, for this reason, which names it.
    NotLoaded(String),
}

/// Says in the status bar that the solution at `path` is opened, and returns what a person reads there. An agent reads the path only of a solution that it is
/// told of (RECENTSLN-013).
fn show_opening(path: &Path, app: &mut App) -> String {
    let message = opening_message(path);
    let told = RecentSolutionPlaces::text_about(app, path, message.clone(), "Opening a solution...");
    StatusMessage::set_by_reader(app, told);
    message
}

/// Returns what the status bar says while the solution at `path` is opened.
fn opening_message(path: &Path) -> String {
    format!("Opening {}...", path.display())
}
