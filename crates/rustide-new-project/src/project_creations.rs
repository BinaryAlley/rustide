//! The [`ProjectCreations`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{App, AsyncApp, Entity};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, FileAccess, SolutionReplacement, SolutionService, StatusMessage};

use crate::{
    creation_log::{CreationEnd, CreationLog},
    creation_run::{CreationRun, SolutionStep},
    open_solution_work::OpenSolutionWork,
    project_creation_options::ProjectCreationOptions,
    project_work::ProjectWork,
    remembered_places::RememberedPlaces,
    stop_signal::{StopReason, StopSignal},
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// Creates projects, one at a time, in a new solution or in the open one (NEWPROJ-089 to NEWPROJ-100).
#[derive(Debug)]
pub(crate) struct ProjectCreations {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// How a host is started.
    options: ProjectCreationOptions,
    /// The last creations.
    log: CreationLog,
    /// Where a person's new solutions were created.
    places: RememberedPlaces,
}

impl ProjectCreations {
    /// Creates what creates projects with hosts that `options` start, into what is open in `solution` or in its place.
    pub(crate) fn new(solution: &Entity<SolutionService>, options: ProjectCreationOptions) -> Self {
        Self { solution: solution.clone(), options, log: CreationLog::default(), places: RememberedPlaces::default() }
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
        &self.places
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
        let origin = CommandDispatcher::origin(app);
        let is_a_persons = !matches!(origin, CommandOrigin::Agent(_));
        let known = creations.read(app);
        known.check_can_create(is_for_open_solution, app)?;
        let service = known.solution.clone();
        let session = service.read(app).session().filter(|_| is_for_open_solution);
        let wanted = WantedCreation::of(arguments, session.map(|open| open.solution().path()))?;
        // First of all, so that an agent is told nothing else about a place that is not its own (NEWPROJ-071).
        wanted.check_names(&FileAccess::now(app))?;
        if let Some(open) = session {
            wanted.check_place_in(open.solution())?;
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
                        this.places.note(&run.wanted);
                    }
                    this.log.finish(end);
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
