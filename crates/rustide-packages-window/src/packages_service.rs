//! The [`PackagesService`] type and the registration of the feature (specs/packages/nuget-window.md).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription};
use rustide_commands::{CommandArguments, CommandOrigin, Guarded, MenuItem};
use rustide_host_protocol::PackageChange;
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, DocumentWell, DocumentWellEvent, Evaluations, ExitWork, FileAccess, GroupPlace, MANAGE_SOLUTION_PACKAGES, MenuGroup,
    QuestionService, RegistrationError, SolutionService, StatusMessage, package_turns, register_exit_work, register_menu_group,
};
use rustide_workspace::{EvaluationWork, ProjectState};

use crate::{
    central_versions::CentralVersions,
    change_report::ChangeReport,
    license_question::ACCEPT_LICENSES,
    package_change_run::PackageChangeRun,
    package_change_work::PackageChangeWork,
    package_host::PackageHost,
    packages_commands::register_commands,
    packages_document::PackagesDocument,
    packages_options::PackagesOptions,
    packages_permission::{ASK_PACKAGE_SOURCES, register_packages_permission},
    packages_states::register_states,
    packages_window::{PackagesSubject, PackagesWindow},
    planned_change::{ChangeKind, NOT_KNOWN, PlannedChange},
    planned_changes::PlannedChanges,
    preview_question::PREVIEW_CHANGES,
    project_file_writer::check_saved,
    solution_change::{ProjectChanges, solution_changes},
    source_commands::register_source_changes,
    source_pages::register_source_pages,
    source_settings::SourceSettings,
};

/// How long Rustide waits for what was chosen to be written when it exits.
const EXIT_PATIENCE: Duration = Duration::from_secs(2);

/// Why a command cannot act on anything.
pub(crate) const NOT_OPEN: &str = "No NuGet window is open.";

/// Why no window can be opened.
const NO_SOLUTION: &str = "No solution is open.";

/// Why the packages of a project cannot be changed.
const NOTHING_RESTORED: &str = "The project has no package references that Rustide can restore.";

/// What a command changes, before it is planned.
enum WantedChanges {
    /// In the project of the window.
    Project(Vec<PackageChange>),
    /// In each project that is checked in the window of the solution.
    Solution(Vec<ProjectChanges>),
}

impl WantedChanges {
    /// Returns what a command of `kind` with `arguments` changes in `window`.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be changed, as a sentence.
    fn of(window: &PackagesWindow, kind: ChangeKind, arguments: &CommandArguments) -> Result<Self, String> {
        if window.is_solution() { solution_changes(window, kind, arguments).map(Self::Solution) } else { kind.changes_in(window, arguments).map(Self::Project) }
    }
}

/// The open NuGet windows, and the one among them that the commands act on: the one that was in front last.
#[derive(Debug)]
pub struct PackagesService {
    /// The host that all windows ask.
    host: Entity<PackageHost>,
    /// The solution with the projects.
    solution: Entity<SolutionService>,
    /// The documents of the main window.
    documents: Entity<DocumentWell>,
    /// The open windows, the one that was in front last at the end.
    windows: Vec<Entity<PackagesWindow>>,
    /// Where changes of packages say what they do.
    report: Rc<ChangeReport>,
    /// The number of the window opened last.
    last_number: u64,
    /// Differs once the solution of the windows is closed.
    closing_count: u64,
    /// What is uninstalled once the windows know their packages (NUGET-092).
    waiting: Vec<WaitingUninstall>,
}

/// A package that is uninstalled as soon as its window knows which packages are installed.
#[derive(Debug)]
struct WaitingUninstall {
    /// The window of the project.
    window: Entity<PackagesWindow>,
    /// What the command was given.
    arguments: CommandArguments,
    /// Who wants it.
    origin: CommandOrigin,
    /// Follows the window.
    _following: Subscription,
}

/// The service of this application, for the commands that ask whether a window is open.
struct MainPackagesService(Entity<PackagesService>);

impl Global for MainPackagesService {}

/// Adds the NuGet windows to `app`: their commands, their states and the permission for agents. They open in `documents` for the projects of `solution`, and
/// ask a host that is started as `options` say.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_packages_window(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    options: &PackagesOptions,
) -> Result<Entity<PackagesService>, RegistrationError> {
    register_packages_permission(app)?;
    QuestionService::register(app, ACCEPT_LICENSES)?;
    QuestionService::register(app, PREVIEW_CHANGES)?;
    let report = ChangeReport::register(app)?;
    let host = app.new(|context| PackageHost::new(Arc::clone(&options.connect), context));
    let service = app.new(|context| PackagesService::new((host, report), solution.clone(), documents.clone(), context));
    app.set_global(MainPackagesService(service.clone()));
    register_commands(app, &service)?;
    register_states(app, &service)?;
    SourceSettings::register(app, Arc::clone(&options.connect), solution.clone(), service.read(app).host.clone())?;
    register_source_pages(app)?;
    register_source_changes(app)?;
    register_packages_menus(app)?;
    let ending = service.clone();
    let finish = Rc::new(move |exiting_app: &mut App| {
        let ending_host = ending.read(exiting_app).host.clone();
        let written = ending_host.update(exiting_app, PackageHost::finish);
        exiting_app.background_spawn(async move {
            written.await;
            Ok(())
        })
    });
    register_exit_work(app, ExitWork { name: "NuGet windows", limit: EXIT_PATIENCE, finish })?;
    Ok(service)
}

/// Adds the row of the solution to the menus Project and Tools (NUGET-093).
fn register_packages_menus(app: &mut App) -> Result<(), RegistrationError> {
    let groups: [(&str, &[&str]); 2] = [("packages.project-menu", &["Project"]), ("packages.tools-menu", &["Tools", "NuGet Package Manager"])];
    for (id, menu) in groups {
        let items = vec![MenuItem::Command(MANAGE_SOLUTION_PACKAGES)];
        register_menu_group(app, MenuGroup { id, menu, place: GroupPlace::new(100), items })?;
    }
    Ok(())
}

impl PackagesService {
    /// Creates the service without a window.
    fn new(
        (host, report): (Entity<PackageHost>, ChangeReport),
        solution: Entity<SolutionService>,
        documents: Entity<DocumentWell>,
        context: &mut Context<'_, Self>,
    ) -> Self {
        context.subscribe(&documents, |this, _, event: &DocumentWellEvent, event_context| this.follow(event, event_context)).detach();
        context.observe(&solution, |this, _, solution_context| this.follow_solution(solution_context)).detach();
        let closing_count = solution.read(context).closing_count();
        Self { host, solution, documents, windows: Vec::new(), report: Rc::new(report), last_number: 0, closing_count, waiting: Vec::new() }
    }

    /// Checks that there is a window in `app` that the commands act on.
    ///
    /// # Errors
    ///
    /// Returns that none is open.
    pub(crate) fn check_open(app: &App) -> Result<&PackagesWindow, String> {
        let window = app.try_global::<MainPackagesService>().and_then(|main| main.0.read(app).current());
        window.map(|current| current.read(app)).ok_or_else(|| NOT_OPEN.to_owned())
    }

    /// Checks that there is such a window, and that it takes input: it takes none while its packages are being changed (NUGET-030).
    ///
    /// # Errors
    ///
    /// Returns what is not so.
    pub(crate) fn check_usable(app: &App) -> Result<(), String> {
        if Self::check_open(app)?.is_changing() {
            return Err("The packages of this project are being changed. This window can be used again when that has ended.".to_owned());
        }
        Ok(())
    }

    /// Returns the window that the commands act on, if one is open.
    pub(crate) fn current(&self) -> Option<&Entity<PackagesWindow>> {
        self.windows.last()
    }

    /// Opens the window of the project at `named`, or of the only project, or puts it in front when it is open already (NUGET-001).
    ///
    /// # Errors
    ///
    /// Returns that there is no such project, or that an agent may not use it.
    pub(crate) fn open(&mut self, named: Option<PathBuf>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (project, folder) = self.project_of(named, context)?;
        self.show(PackagesSubject::Project(project), &folder, context)
    }

    /// Opens the window of the solution, or puts it in front when it is open already (NUGET-093).
    ///
    /// # Errors
    ///
    /// Returns that no solution is open, or that an agent may not use it.
    pub(crate) fn open_solution(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let solution = self.solution.read(context).session().ok_or(NO_SOLUTION)?.solution();
        let (file, folder) = (solution.path().to_path_buf(), solution.folder().to_path_buf());
        self.show(PackagesSubject::Solution(file), &folder, context)
    }

    /// Opens the window of `subject` in the solution of `folder`, or puts it in front.
    fn show(&mut self, subject: PackagesSubject, folder: &Path, context: &mut Context<'_, Self>) -> Result<(), String> {
        FileAccess::now(context).check(subject.file(), None)?;
        if let Some(place) = self.windows.iter().position(|window| *window.read(context).subject() == subject) {
            // The next command acts on it, also before the document well has told that its tab is in front.
            let open = self.windows.remove(place);
            self.windows.push(open.clone());
            let path = open.read(context).path().to_path_buf();
            let origin = CommandDispatcher::origin(context);
            open.update(context, |window, window_context| window.used_by(origin, window_context));
            return self.documents.update(context, |well, well_context| well.activate(&path, well_context)).map_err(|error| error.to_string());
        }
        self.host.update(context, |host, host_context| host.begin(folder.to_string_lossy().into_owned(), host_context));
        self.last_number = self.last_number.saturating_add(1);
        let path = PathBuf::from(format!("nuget:{}", self.last_number));
        let origin = CommandDispatcher::origin(context);
        let (host, solution) = (self.host.clone(), self.solution.clone());
        let window = context.new(|window_context| PackagesWindow::new(path, subject, (&host, &solution), origin, window_context));
        self.windows.push(window.clone());
        let view = context.new(|view_context| PackagesDocument::new(&window, view_context));
        let entry = DocumentEntry::new(&view, context);
        self.documents.update(context, |well, well_context| well.open(entry, well_context));
        context.notify();
        Ok(())
    }

    /// Begins the change `kind` in the window that was in front last, on behalf of whoever is behind this now (NUGET-030). It goes on in the background. A
    /// named package that is to be uninstalled waits until the window knows which packages are installed (NUGET-092).
    ///
    /// # Errors
    ///
    /// Returns why nothing begins, as a sentence.
    pub(crate) fn change(&mut self, kind: ChangeKind, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let window = self.current().cloned().ok_or(NOT_OPEN)?;
        let is_known = window.read(context).is_solution() || window.read(context).installed().is_some();
        if kind == ChangeKind::Uninstall && arguments.get("package").is_some() && !is_known {
            self.uninstall_later(window, arguments, context);
            return Ok(());
        }
        self.change_in(&window, kind, arguments, context)
    }

    /// Uninstalls what `arguments` name in `window` once that knows its packages, for whoever is behind this now.
    fn uninstall_later(&mut self, window: Entity<PackagesWindow>, arguments: &CommandArguments, context: &mut Context<'_, Self>) {
        let following = context.observe(&window, |this, known, window_context| {
            if known.read(window_context).installed().is_none() {
                return;
            }
            let (ready, waiting): (Vec<_>, Vec<_>) = this.waiting.drain(..).partition(|uninstall| uninstall.window == known);
            this.waiting = waiting;
            for uninstall in ready {
                Self::uninstall_now(&uninstall, window_context);
            }
        });
        let origin = CommandDispatcher::origin(context);
        self.waiting.push(WaitingUninstall { window, arguments: arguments.clone(), origin, _following: following });
    }

    /// Uninstalls what has waited, or says why not. The command has ended long ago, so that the status bar is the place for that.
    fn uninstall_now(uninstall: &WaitingUninstall, context: &mut Context<'_, Self>) {
        let service = context.entity();
        let (window, arguments, origin) = (uninstall.window.clone(), uninstall.arguments.clone(), uninstall.origin);
        context.defer(move |app| {
            CommandDispatcher::run_for(app, origin, |origin_app| {
                let begun = service.update(origin_app, |this, service_context| {
                    if window.read(service_context).is_changing() {
                        return Err("The packages of this project are being changed.".to_owned());
                    }
                    this.change_in(&window, ChangeKind::Uninstall, &arguments, service_context)
                });
                if let Err(reason) = begun {
                    StatusMessage::set_guarded(origin_app, Guarded::new(reason, Some(&ASK_PACKAGE_SOURCES)));
                }
            });
        });
    }

    /// Begins the change `kind` in `window`, on behalf of whoever is behind this now.
    ///
    /// # Errors
    ///
    /// Returns why nothing begins, as a sentence.
    fn change_in(
        &self,
        window: &Entity<PackagesWindow>,
        kind: ChangeKind,
        arguments: &CommandArguments,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let origin = CommandDispatcher::origin(context);
        if kind != ChangeKind::UpdateChecked {
            // An agent learns nothing about the packages of a project outside its folders, not even by a refusal (NUGET-100).
            for project in window.read(context).checked_project_files() {
                FileAccess::now(context).check(project, None)?;
            }
        }
        // Whoever asks for something that cannot be done is told that before anything else.
        let wanted = WantedChanges::of(window.read(context), kind, arguments)?;
        let turns = package_turns(context).ok_or("Packages cannot be restored here, so they cannot be changed either.")?;
        turns.check(context)?;
        let plan = self.plan_of(window.read(context), wanted, origin, context)?;
        for file in plan.files() {
            FileAccess::now(context).check(file, None)?;
            check_saved(file, context)?;
        }
        // A person who changes packages accepts by that what agents have written for the build, as when they build or restore.
        Evaluations::clear(context, EvaluationWork::Build)?;
        let (run, cancelled) = PackageChangeRun::new(Rc::clone(&turns));
        let run = context.new(|_| run);
        window.update(context, |this, window_context| {
            this.used_by(origin, window_context);
            this.follow_change(run.clone(), origin, window_context);
        });
        let (host, solution, report) = (self.host.clone(), self.solution.clone(), Rc::clone(&self.report));
        let work = PackageChangeWork { plan, run, cancelled, host, solution, turns, report };
        let app: &mut App = context;
        app.spawn(async move |task_app| work.carry_out(task_app).await).detach();
        Ok(())
    }

    /// Returns the plan of `wanted` in the window `window`, which `origin` wants.
    fn plan_of(&self, window: &PackagesWindow, wanted: WantedChanges, origin: CommandOrigin, app: &App) -> Result<PlannedChanges, String> {
        let session = self.solution.read(app).session().ok_or(NO_SOLUTION)?;
        let projects: Vec<(PathBuf, String, Vec<PackageChange>)> = match wanted {
            WantedChanges::Project(changes) => {
                let project = window.project().ok_or(NOT_OPEN)?.to_path_buf();
                vec![(project, window.project_name().unwrap_or_default(), changes)]
            }
            WantedChanges::Solution(changes) => {
                let packages = window.solution_packages().ok_or(NOT_KNOWN)?;
                let named =
                    |(place, changes): ProjectChanges| packages.projects().get(place).map(|project| (project.path.clone(), project.name.clone(), changes));
                changes.into_iter().filter_map(named).collect()
            }
        };
        let mut evaluations = Vec::new();
        for (project, name, _) in &projects {
            let evaluated = session.project_state(project).and_then(ProjectState::last_evaluated);
            let evaluated = evaluated.and_then(|evaluated| evaluated.restore.as_ref().map(|restore| (evaluated.as_ref(), restore)));
            evaluations.push(evaluated.ok_or_else(
                || {
                    if window.is_solution() { format!("{name}: {NOTHING_RESTORED}") } else { NOTHING_RESTORED.to_owned() }
                },
            )?);
        }
        if let [(project, name, changes)] = projects.as_slice()
            && let [(evaluated, restore)] = evaluations.as_slice()
        {
            let central = CentralVersions::of(session, project, evaluated, changes);
            let (restore_folder, project_name) = (restore.folder.clone(), name.clone());
            let part = PlannedChange { project: project.to_path_buf(), project_name, restore_folder, central, changes: changes.to_vec(), origin };
            return Ok(PlannedChanges::of_project(part));
        }
        let concerned: Vec<_> = projects.iter().zip(&evaluations).map(|((_, _, changes), (evaluated, _))| (*evaluated, changes.as_slice())).collect();
        let centrals = CentralVersions::of_all(session, &concerned);
        let restore_folders: Vec<String> = evaluations.iter().map(|(_, restore)| restore.folder.clone()).collect();
        let parts = projects.into_iter().zip(centrals).zip(restore_folders).map(|(((project, project_name, changes), central), restore_folder)| {
            PlannedChange { project, project_name, restore_folder, central, changes, origin }
        });
        Ok(PlannedChanges::of_solution(parts.collect(), session.clone(), origin))
    }

    /// Returns the project at `named`, or the only one, with the folder of its solution.
    fn project_of(&self, named: Option<PathBuf>, app: &App) -> Result<(PathBuf, PathBuf), String> {
        let solution = self.solution.read(app).session().ok_or(NO_SOLUTION)?.solution();
        let folder = solution.folder().to_path_buf();
        let mut projects = solution.project_paths().into_iter().map(|path| AsRef::<Path>::as_ref(&path).to_path_buf());
        let project = if let Some(named) = named {
            // Joining an absolute path gives that path. Collecting the parts makes the separators the same.
            let wanted: PathBuf = folder.join(named).components().collect();
            projects.find(|path| path.components().collect::<PathBuf>() == wanted).ok_or("The solution has no project with this file.")?
        } else {
            let first = projects.next().ok_or("The solution has no project.")?;
            if projects.next().is_some() {
                return Err("The solution has several projects, so the argument project has to say which one is meant.".to_owned());
            }
            first
        };
        Ok((project, folder))
    }

    /// Follows which document is in front, and forgets the window of a closed one. With the last one the host ends (NUGET-046).
    fn follow(&mut self, event: &DocumentWellEvent, context: &mut Context<'_, Self>) {
        match event {
            DocumentWellEvent::Activated(path) => {
                if let Some(place) = self.place_of(path, context) {
                    let window = self.windows.remove(place);
                    self.windows.push(window);
                    context.notify();
                }
            }
            DocumentWellEvent::Closed(path) => {
                if let Some(place) = self.place_of(path, context) {
                    let window = self.windows.remove(place);
                    self.waiting.retain(|uninstall| uninstall.window != window);
                    window.update(context, |closed, window_context| closed.leave_change(window_context));
                    self.end_unneeded_host(context);
                    context.notify();
                }
            }
            // A NuGet window has no text, so it never becomes that of a file.
            DocumentWellEvent::ChangesDiscarded(_) | DocumentWellEvent::ChangedOnDisk(_) | DocumentWellEvent::PathChanged { .. } => {}
        }
    }

    /// Closes the windows whose project is gone: all of them when the solution was closed (NUGET-070).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        if self.windows.is_empty() {
            self.closing_count = self.solution.read(context).closing_count();
            return;
        }
        let solution = self.solution.read(context);
        let is_other = solution.closing_count() != self.closing_count;
        self.closing_count = solution.closing_count();
        let has_project = |window: &Entity<PackagesWindow>| {
            !is_other && solution.session().is_some_and(|session| window.read(context).project().is_none_or(|project| session.project_state(project).is_some()))
        };
        let gone: Vec<PathBuf> = self.windows.iter().filter(|window| !has_project(window)).map(|window| window.read(context).path().to_path_buf()).collect();
        for window in self.windows.clone() {
            if gone.iter().any(|path| window.read(context).path() == path) {
                window.update(context, |closed, window_context| closed.leave_change(window_context));
            }
        }
        // The windows go at once, so that no command acts on one whose tab is about to close.
        self.windows.retain(|window| !gone.iter().any(|path| window.read(context).path() == path));
        self.waiting.retain(|uninstall| self.windows.contains(&uninstall.window));
        for path in gone {
            if let Err(error) = self.documents.update(context, |well, well_context| well.close(&path, well_context)) {
                tracing::debug!(%error, "the tab of a NuGet window was closed already");
            }
        }
        self.end_unneeded_host(context);
        context.notify();
    }

    /// Ends the host when no window is open.
    fn end_unneeded_host(&self, context: &mut Context<'_, Self>) {
        if self.windows.is_empty() {
            self.host.update(context, PackageHost::end);
        }
    }

    /// Returns the place of the window whose document is `path`, if it is one of this service.
    fn place_of(&self, path: &Path, app: &App) -> Option<usize> {
        self.windows.iter().position(|window| window.read(app).path() == path)
    }
}
