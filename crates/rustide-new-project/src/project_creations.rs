//! The [`ProjectCreations`] type.

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use async_channel::Sender;
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_user_interface::{
    CommandDispatcher, ExitWork, FileAccess, RegistrationError, SolutionReplacement, SolutionService, StatusMessage, register_exit_work,
};

use crate::{
    choices_keeper::{ChoicesKeeper, FileResult, WRITING_PATIENCE},
    creation_log::{CreationEnd, CreationLog},
    creation_run::{CreationRun, SolutionStep},
    open_solution_work::OpenSolutionWork,
    project_creation_options::ProjectCreationOptions,
    project_work::ProjectWork,
    remembered_creations::{NotedCreation, RememberedCreations},
    remembered_kinds::RememberedKinds,
    remembered_options::RememberedOptions,
    remembered_places::RememberedPlaces,
    stop_signal::{StopReason, StopSignal},
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// How long Rustide waits for a creation when it exits (EXITING-011).
const EXIT_PATIENCE: Duration = Duration::from_secs(10);

/// Creates projects, one at a time, in a new solution or in the open one (NEWPROJ-089 to NEWPROJ-100).
#[derive(Debug)]
pub(crate) struct ProjectCreations {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// How a host is started.
    options: ProjectCreationOptions,
    /// The last creations.
    log: CreationLog,
    /// Where a person's new solutions were created, and of which kinds the projects were.
    remembered: RememberedCreations,
    /// What keeps that in a file, if it is kept.
    keeper: Option<ChoicesKeeper>,
    /// With which framework and options a person's projects were created.
    chosen_options: RememberedOptions,
    /// Those who wait until no project is being created. They go on when their senders are dropped.
    idle_waiters: Vec<Sender<()>>,
}

impl ProjectCreations {
    /// Creates what creates projects with hosts that `options` start, into what is open in `solution` or in its place.
    pub(crate) fn new(solution: &Entity<SolutionService>, options: ProjectCreationOptions) -> Self {
        Self {
            solution: solution.clone(),
            options,
            log: CreationLog::default(),
            remembered: RememberedCreations::default(),
            keeper: None,
            chosen_options: RememberedOptions::default(),
            idle_waiters: Vec::new(),
        }
    }

    /// Has Rustide cancel the creation that goes on when it exits, and wait until nothing is left of it (NEWPROJ-095).
    ///
    /// # Errors
    ///
    /// Returns that this was done before.
    pub(crate) fn finish_on_exit(creations: &Entity<Self>, app: &mut App) -> Result<(), RegistrationError> {
        let finishing = creations.clone();
        let finish = Rc::new(move |exit_app: &mut App| finishing.update(exit_app, Self::finish_creating));
        register_exit_work(app, ExitWork { name: "New projects", limit: EXIT_PATIENCE, finish })
    }

    /// Begins to read what `creations` remember from the file in `folder`, and from then on keeps it there (NEWPROJ-113).
    ///
    /// # Errors
    ///
    /// Returns that this was done before.
    pub(crate) fn keep_choices(creations: &Entity<Self>, folder: PathBuf, app: &mut App) -> Result<(), RegistrationError> {
        let finishing = creations.clone();
        let finish = move |exit_app: &mut App| match &finishing.read(exit_app).keeper {
            Some(keeper) => keeper.finish(exit_app),
            None => Task::ready(Ok(())),
        };
        register_exit_work(app, ExitWork { name: "Choices for new projects", limit: WRITING_PATIENCE, finish: Rc::new(finish) })?;
        let keeper = ChoicesKeeper::start(folder, creations, app);
        creations.update(app, |this, _| this.keeper = Some(keeper));
        Ok(())
    }

    /// Returns the last creations.
    pub(crate) const fn log(&self) -> &CreationLog {
        &self.log
    }

    /// Returns the last creations to record something about the one that runs.
    pub(crate) const fn log_mut(&mut self) -> &mut CreationLog {
        &mut self.log
    }

    /// Returns where a person's new solutions were created (NEWPROJ-030).
    pub(crate) const fn places(&self) -> &RememberedPlaces {
        &self.remembered.places
    }

    /// Returns the kinds that a person has created projects of (NEWPROJ-018).
    pub(crate) const fn used_kinds(&self) -> &RememberedKinds {
        &self.remembered.kinds
    }

    /// Takes over what came of reading or writing the file.
    pub(crate) fn take_choices(&mut self, result: FileResult, context: &mut Context<'_, Self>) {
        if let Some(remembered) = self.keeper.as_mut().and_then(|keeper| keeper.take(result)) {
            self.remembered = remembered;
            context.notify();
        }
    }

    /// Returns with which framework and options a person's projects were created (NEWPROJ-109).
    pub(crate) const fn chosen_options(&self) -> &RememberedOptions {
        &self.chosen_options
    }

    /// Checks that a project can be created now, for the open solution when it `is_for_open_solution` (NEWPROJ-090).
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_create(&self, is_for_open_solution: bool, app: &App) -> Result<(), String> {
        if is_for_open_solution && self.solution.read(app).session().is_none() {
            return Err("No solution is open.".to_owned());
        }
        ProjectWork::check_can_begin(app)
    }

    /// Begins the creation that `arguments` want, for the open solution when it `is_for_open_solution`, on behalf of whoever wants it now. Returns its number.
    ///
    /// # Errors
    ///
    /// Returns what NEWPROJ-090 refuses at once.
    pub(crate) fn run(creations: &Entity<Self>, is_for_open_solution: bool, arguments: &CommandArguments, app: &mut App) -> Result<u64, String> {
        let known = creations.read(app);
        known.check_can_create(is_for_open_solution, app)?;
        let open = known.solution.read(app).session().filter(|_| is_for_open_solution);
        let wanted = WantedCreation::of(arguments, open.map(|session| session.solution().path()))?;
        Self::create(creations, wanted, app)
    }

    /// Begins to create `wanted` on behalf of whoever wants it now. Returns the number of the creation.
    ///
    /// # Errors
    ///
    /// Returns what NEWPROJ-090 refuses at once.
    pub(crate) fn create(creations: &Entity<Self>, wanted: WantedCreation, app: &mut App) -> Result<u64, String> {
        let origin = CommandDispatcher::origin(app);
        let is_a_persons = !matches!(origin, CommandOrigin::Agent(_));
        let known = creations.read(app);
        known.check_can_create(wanted.is_for_open_solution(), app)?;
        let service = known.solution.clone();
        // First of all, so that an agent is told nothing else about a place that is not its own (NEWPROJ-071).
        wanted.check_names(&FileAccess::now(app))?;
        if let SolutionPlace::Open { file, .. } = &wanted.solution {
            let open = service.read(app).session().filter(|session| session.solution().path() == file);
            wanted.check_place_in(open.ok_or("The solution that the project was to go to is not open any more.")?.solution())?;
        }
        let stop = StopSignal::new();
        let solution = solution_step(&wanted, &service, (origin, &stop), app);
        let options = known.options.clone();
        ProjectWork::Creating.begin(app);
        let number = creations.update(app, |this, context| {
            context.notify();
            this.log.start(wanted.clone(), is_a_persons, stop.clone())
        });
        Self::tell(creations, app);
        let origin = Rc::new(Cell::new(origin));
        let creations = creations.clone();
        let run = CreationRun {
            creations,
            service,
            options,
            wanted,
            origin,
            is_a_persons,
            kind: None,
            solution,
            stop,
            planned: Vec::new(),
            writings: Vec::new(),
            done: String::new(),
            not_done: Vec::new(),
            opened_count: None,
        };
        Self::start(run, number, app);
        Ok(number)
    }

    /// Cancels the creation that goes on (NEWPROJ-096).
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that it is too late.
    pub(crate) fn cancel(&self) -> Result<(), String> {
        let stop = self.log.running().ok_or_else(|| "No project is being created.".to_owned())?;
        if stop.stop(StopReason::Cancelled) {
            Ok(())
        } else {
            Err("It is too late to cancel: the project is being written into its solution already.".to_owned())
        }
    }

    /// Cancels the creation that goes on, unless it is too late, and returns what is ready once none goes on.
    fn finish_creating(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        if let Err(reason) = self.cancel() {
            tracing::debug!(reason, "no creation of a project is cancelled before Rustide ends");
        }
        let (waiter, idle) = async_channel::bounded::<()>(1);
        self.idle_waiters.push(waiter);
        self.release_waiters();
        context.background_spawn(async move {
            let _closed = idle.recv().await;
            Ok(())
        })
    }

    /// Lets those go on that wait until no project is being created, if so.
    fn release_waiters(&mut self) {
        if self.log.running().is_none() {
            self.idle_waiters.clear();
        }
    }

    /// Lets `run`, the creation with the number `number`, go on in the background to its end.
    fn start(mut run: CreationRun, number: u64, app: &mut App) {
        app.spawn(async move |task_app: &mut AsyncApp| {
            let watching = task_app.update(|watch_app| run.watch(watch_app));
            let end = run.carry_out(task_app).await;
            drop(watching);
            task_app.update(|end_app| {
                ProjectWork::end(end_app);
                run.creations.update(end_app, |this, context| {
                    if run.is_a_persons && matches!(end, CreationEnd::Succeeded { .. }) {
                        this.chosen_options.note(&run.wanted);
                        if let Some(kind) = run.kind.clone() {
                            this.remember(NotedCreation { wanted: run.wanted.clone(), kind });
                        }
                    }
                    this.log.finish(end);
                    this.release_waiters();
                    if let SolutionStep::Extend(work) = &run.solution
                        && let Some(refusal) = work.restore_refusal.clone()
                    {
                        this.log.set_restore_refusal(refusal);
                    }
                    context.notify();
                });
                Self::tell(&run.creations, end_app);
            });
            // Opening a solution says things of its own until its projects were read, and this is what counts then.
            if let Some(message) = run.wait_for_load(task_app).await {
                task_app.update(|tell_app| {
                    let is_last = run.creations.update(tell_app, |this, context| {
                        context.notify();
                        this.log.set_message(number, message)
                    });
                    if is_last && !ProjectWork::is_going_on(tell_app) {
                        Self::tell(&run.creations, tell_app);
                    }
                });
            }
        })
        .detach();
    }

    /// Remembers `creation`, which a person has made, for the next dialog.
    fn remember(&mut self, creation: NotedCreation) {
        self.remembered.note(&creation);
        if let Some(keeper) = &mut self.keeper {
            keeper.note(creation);
        }
    }

    /// Shows in the status bar what there is to say about the last creation.
    fn tell(creations: &Entity<Self>, app: &mut App) {
        if let Some(message) = creations.read(app).log.message() {
            StatusMessage::set_by_reader(app, message);
        }
    }
}

/// Returns what happens to the solution of `wanted`, for `origin` and as long as `stop` says nothing else, with `service` having the open one.
fn solution_step(wanted: &WantedCreation, service: &Entity<SolutionService>, (origin, stop): (CommandOrigin, &StopSignal), app: &App) -> SolutionStep {
    match &wanted.solution {
        SolutionPlace::New { folder, .. } => SolutionStep::Replace(SolutionReplacement::new(service, folder.clone(), origin)),
        SolutionPlace::Open { file, .. } => SolutionStep::Extend(OpenSolutionWork {
            service: service.clone(),
            closing_count: service.read(app).closing_count(),
            solution: file.clone(),
            places: wanted.places(),
            project: wanted.name.clone(),
            title: "Add New Project",
            origin,
            stop: stop.clone(),
            restore_refusal: None,
        }),
    }
}
