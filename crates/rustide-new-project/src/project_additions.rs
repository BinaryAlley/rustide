//! The [`ProjectAdditions`] type.

use std::{fmt, path::PathBuf, rc::Rc};

use gpui::{App, AsyncApp, Entity};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, DebugService, FileAccess, SolutionBuilds, SolutionService};
use serde_json::Value;

use crate::{
    addition_log::{AdditionLog, AdditionResult},
    addition_run::{AdditionRun, DEBUGGING},
    error::AdditionProblem,
    wanted_project::WantedProject,
};

/// Takes the file that was chosen in a picker, or returns why it cannot be taken now, which the picker shows in the status bar.
pub type ProjectTaker = Box<dyn FnOnce(PathBuf, &mut App) -> Result<(), String>>;

/// Lets a person choose a file and gives it to the taker; nothing happens when none is chosen. The application hands in the dialog of the operating system.
pub type ProjectPicker = Rc<dyn Fn(&mut App, ProjectTaker)>;

/// The name under which builds are held off while a project is being added.
const HOLDER: &str = "new-project";

/// Why no build starts while a project is being added (NEWPROJ-066).
const HOLD_REASON: &str = "A project is being added to the solution.";

/// Adds projects that are on the disk already to the open solution, one at a time (NEWPROJ-050 to NEWPROJ-068).
pub(crate) struct ProjectAdditions {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// Opens the picker.
    picker: ProjectPicker,
    /// The last additions.
    log: AdditionLog,
}

impl fmt::Debug for ProjectAdditions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ProjectAdditions").field("solution", &self.solution).field("log", &self.log).finish_non_exhaustive()
    }
}

impl ProjectAdditions {
    /// Creates what adds projects to `solution`, chosen with `picker`.
    pub(crate) fn new(solution: &Entity<SolutionService>, picker: ProjectPicker) -> Self {
        Self { solution: solution.clone(), picker, log: AdditionLog::default() }
    }

    /// Checks that a project can be added now, whichever it is (NEWPROJ-066).
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_add(&self, app: &App) -> Result<(), String> {
        let reason = if self.solution.read(app).session().is_none() {
            "No solution is open."
        } else if self.log.is_running() {
            "Another project is being added to the solution."
        } else if SolutionBuilds::is_running(app) {
            "The solution is being built. A project can be added when the build has ended."
        } else if DebugService::can_stop(app) {
            DEBUGGING
        } else {
            return Ok(());
        };
        Err(reason.to_owned())
    }

    /// Returns the last additions as state for whoever has `access`.
    pub(crate) fn to_json_for(&self, access: &FileAccess) -> Value {
        self.log.to_json_for(access)
    }

    /// Adds the project that `arguments` name with `additions`, or opens the picker when they name none. Returns the number of the addition, if one began.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be added now, or why the one behind this may not add it.
    pub(crate) fn run(additions: &Entity<Self>, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
        let folder = arguments.get("folder");
        if let Some(path) = arguments.get("path") {
            return Self::add(additions, (path, folder), false, app).map(Some);
        }
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Err("This did not run. Give the project file as path: only the user can choose one in the dialog.".to_owned());
        }
        Self::pick(additions, folder, app);
        Ok(None)
    }

    /// Opens the picker for the solution folder `folder`.
    fn pick(additions: &Entity<Self>, folder: Option<&str>, app: &mut App) {
        let (picker, closing_count) = {
            let this = additions.read(app);
            (Rc::clone(&this.picker), this.solution.read(app).closing_count())
        };
        let (additions, folder) = (additions.clone(), folder.map(str::to_owned));
        let take = move |path: PathBuf, taken_app: &mut App| {
            if additions.read(taken_app).solution.read(taken_app).closing_count() != closing_count {
                return Err("Nothing was added, because the solution was closed meanwhile.".to_owned());
            }
            let path = path.to_str().ok_or_else(|| "The name of this file cannot be written into a solution file.".to_owned())?;
            Self::add(&additions, (path, folder.as_deref()), true, taken_app).map(drop)
        };
        picker(app, Box::new(take));
    }

    /// Begins to add the project at `path` to the solution folder `folder` on behalf of whoever wants it now, and returns the number of the addition. After a
    /// refusal the picker opens again when the project `is_chosen` in one.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be added now, or why an agent may not use the project or the solution file, going by their names. Where the names lead is
    /// checked in the background, right before the files are read and written (NEWPROJ-056).
    fn add(additions: &Entity<Self>, (path, folder): (&str, Option<&str>), is_chosen: bool, app: &mut App) -> Result<u64, String> {
        let this = additions.read(app);
        this.check_can_add(app)?;
        let service = this.solution.clone();
        let solution = service.read(app).session().map_or_default(|session| session.solution().path().to_path_buf());
        let wanted = WantedProject::new(path, folder, &solution)?;
        wanted.check_names(&FileAccess::now(app))?;
        let message = format!("Adding {} to the solution...", wanted.name());
        wanted.tell(message.clone(), AdditionResult::Running, app);
        SolutionBuilds::hold(app, HOLDER, HOLD_REASON);
        let number = additions.update(app, |adding, context| {
            context.notify();
            let number = adding.log.start(wanted.path.clone(), message);
            adding.log.set_solution(wanted.solution.clone());
            number
        });
        let closing_count = service.read(app).closing_count();
        let mut run = AdditionRun { service, closing_count, wanted, origin: CommandDispatcher::origin(app), restore_refusal: None };
        let (additions, folder) = (additions.clone(), folder.map(str::to_owned));
        app.spawn(async move |task_app: &mut AsyncApp| {
            let outcome = run.carry_out(task_app).await;
            task_app.update(|end_app| {
                Self::end(&additions, &run, &outcome, end_app);
                if is_chosen && matches!(outcome, Err(AdditionProblem::Refused(_))) {
                    CommandDispatcher::run_for(end_app, run.origin, |origin_app| Self::pick(&additions, folder.as_deref(), origin_app));
                }
            });
        })
        .detach();
        Ok(number)
    }

    /// Records the `outcome` of `run`. Why it failed is said in the status bar, unless the solution was closed, which nobody wants to read of any more. A
    /// success was said there already.
    fn end(additions: &Entity<Self>, run: &AdditionRun, outcome: &Result<String, AdditionProblem>, app: &mut App) {
        SolutionBuilds::release(app, HOLDER);
        additions.update(app, |adding, context| {
            adding.log.finish(outcome);
            if let Some(refusal) = &run.restore_refusal {
                adding.log.set_restore_refusal(refusal.clone());
            }
            context.notify();
        });
        if let Err(problem) = outcome
            && run.is_solution_open(app)
        {
            run.wanted.tell(problem.to_string(), AdditionResult::of(outcome), app);
        }
    }
}
