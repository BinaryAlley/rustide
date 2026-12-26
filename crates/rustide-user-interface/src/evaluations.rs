//! The [`Evaluations`] type.

use std::path::Path;

use gpui::{App, AppContext as _, AsyncApp, Global, Task};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_workspace::{AgentChange, AgentWriting, EvaluationCause, EvaluationClearance, EvaluationGate, EvaluationRefusal, EvaluationWork, is_build_file};

use crate::{AgentPermissions, CommandDispatcher, OPEN_SOLUTIONS, RUN_PROGRAMS, SolutionService, permission_refusal};

/// What a person reads when Rustide does not read the projects by itself (MCPOPTIONS-065).
const WAITING_MESSAGE: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from. \
     Build the solution or open it again to go on.";

/// The way for features to the application's one [`EvaluationGate`]: may whoever is behind what runs right now have projects evaluated, the solution built,
/// tests run or a program started (MCPOPTIONS-066)?
///
/// A feature that does one of these calls [`Self::clear`] on the user interface thread, while it still runs for whoever wants it, and hands the clearance to
/// what does the work, which asks it once more right before it begins. A person is always let through and notices nothing. When a person has the whole solution
/// evaluated, what agents have written until then counts as accepted, and Rustide goes on with what it had put off.
#[derive(Debug, Default)]
pub struct Evaluations(EvaluationGate);

impl Global for Evaluations {}

impl Evaluations {
    /// Returns the application's gate. There is one from the first call on, so what is noted there is never lost.
    pub fn gate(app: &mut App) -> EvaluationGate {
        if let Some(evaluations) = app.try_global::<Self>() {
            return evaluations.0.clone();
        }
        let gate = EvaluationGate::default();
        app.set_global(Self(gate.clone()));
        gate
    }

    /// Lets whoever is behind what runs right now do `work`.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told that lacks a permission for it, or that Rustide waits for a person.
    pub fn clear(app: &mut App, work: EvaluationWork) -> Result<EvaluationClearance, String> {
        Self::clear_with(app, work, |clearance| clearance)
    }

    /// Lets whoever is behind what runs right now open the solution at `path`, as [`Self::clear`] does. A person accepts by that what agents have written for
    /// this solution, and nothing that was noted for the one that is open now (MCPOPTIONS-067).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::clear`] returns.
    pub(crate) fn clear_opening(app: &mut App, path: &Path) -> Result<EvaluationClearance, String> {
        Self::clear_with(app, EvaluationWork::Load, |clearance| clearance.for_solution(path))
    }

    /// Lets Rustide open the solution at `path` that the command line of a session without a window names: as the agent of the session could, if Open Solutions
    /// is on, and else as what nobody has asked for just then (MCPOPTIONS-067).
    ///
    /// # Errors
    ///
    /// Returns that Rustide waits for a person.
    pub(crate) fn clear_opening_for_session(app: &mut App, path: &Path) -> Result<EvaluationClearance, String> {
        let cause = if AgentPermissions::is_on(app, &OPEN_SOLUTIONS) {
            EvaluationCause::Agent { may_open_solutions: true, may_run_programs: AgentPermissions::is_on(app, &RUN_PROGRAMS) }
        } else {
            EvaluationCause::Rustide
        };
        Self::gate(app).decide(cause, EvaluationWork::Load).map(|clearance| clearance.for_solution(path)).map_err(Self::refusal_text)
    }

    /// Lets whoever is behind what runs right now do `work`, for the solution that `name_solution` gives the clearance.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::clear`] returns.
    fn clear_with(
        app: &mut App,
        work: EvaluationWork,
        name_solution: impl FnOnce(EvaluationClearance) -> EvaluationClearance,
    ) -> Result<EvaluationClearance, String> {
        let cause = Self::cause(app);
        let is_a_persons = cause == EvaluationCause::Person;
        let clearance = Self::gate(app).decide(cause, work.clone()).map(name_solution).map_err(|refusal| Self::refusal_now(app, refusal, work))?;
        if is_a_persons {
            clearance.accept_changes();
            Self::settle_notes(app);
            // After the work that the person wants, which comes first.
            app.defer(|later_app| {
                if let Some(solution) = SolutionService::main(later_app) {
                    solution.update(later_app, SolutionService::go_on);
                }
            });
        }
        Ok(clearance)
    }

    /// Lets Rustide itself do `work`, which nobody asks for just then, whoever is behind what runs right now. When it has to wait, the status bar says so.
    ///
    /// # Errors
    ///
    /// Returns that Rustide waits for a person.
    pub fn clear_for_rustide(app: &mut App, work: EvaluationWork) -> Result<EvaluationClearance, String> {
        Self::gate(app).decide(EvaluationCause::Rustide, work).map_err(Self::refusal_text)
    }

    /// Returns whether an agent without Open Solutions may do `work` now, for the needs of a command ([`CommandDispatcher::set_agent_needs`]).
    pub fn is_open_to_agents(app: &App, work: EvaluationWork) -> bool {
        let cause = EvaluationCause::Agent { may_open_solutions: false, may_run_programs: true };
        // Without a gate no agent has done anything yet.
        app.try_global::<Self>().is_none_or(|evaluations| evaluations.0.decide(cause, work).is_ok())
    }

    /// Returns what an agent needs now to have `work` done, beside what the command for it names, for [`CommandDispatcher::set_further_agent_needs`]: Open
    /// Solutions once an agent has written something that the work reads (MCPOPTIONS-061).
    pub fn further_needs(app: &App, work: EvaluationWork) -> Vec<&'static AgentPermission> {
        if Self::is_open_to_agents(app, work) { Vec::new() } else { vec![&OPEN_SOLUTIONS] }
    }

    /// Lets `origin`, for whom `work` has waited since the gate gave `clearance` for it, begin now. An agent is asked for what it needs at this moment
    /// (MCPOPTIONS-041). Nobody else is, so that what an agent has written meanwhile does not count as accepted by the person who waits.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::clear`] returns.
    pub fn clear_waiting(app: &mut App, origin: CommandOrigin, clearance: EvaluationClearance, work: EvaluationWork) -> Result<EvaluationClearance, String> {
        match origin {
            CommandOrigin::Agent(_) => Self::clear_for(app, origin, work),
            CommandOrigin::User | CommandOrigin::Rustide => Ok(clearance),
        }
    }

    /// Lets `origin`, on whose behalf something has waited, do `work` now, as [`Self::clear`] does for whoever is behind what runs right now.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::clear`] returns.
    pub fn clear_for(app: &mut App, origin: CommandOrigin, work: EvaluationWork) -> Result<EvaluationClearance, String> {
        CommandDispatcher::run_for(app, origin, |origin_app| Self::clear(origin_app, work))
    }

    /// Returns whether the evaluation of the project at `project` reads the file at `path`, as far as that is known, or would if it were there.
    pub fn is_read_by(app: &App, project: &Path, path: &Path) -> bool {
        app.try_global::<Self>().map_or_else(|| is_build_file(path), |evaluations| evaluations.0.is_read_by(project, path))
    }

    /// Notes what is about to be written, when an agent is behind what runs right now. The returned value is kept until it is written (MCPOPTIONS-061). Files
    /// that are written through [`crate::OpenSolutionSaves`] are noted there. Before anything is written, [`Self::note_on_disk`] notes it for later sessions,
    /// and [`Self::end_writing`] says that it is over.
    pub fn note_writing(app: &mut App, change: AgentChange) -> Option<AgentWriting> {
        matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)).then(|| Self::gate(app).begin_writing(change))
    }

    /// Notes `writing` in Rustide's private folder, in the background, unless there is nothing to note: then this does not wait (MCPOPTIONS-067).
    ///
    /// # Errors
    ///
    /// Returns what an agent is told when that is not possible. Then the agent must not write. What a person does goes on.
    pub async fn note_on_disk(writing: &mut Option<AgentWriting>, context: &AsyncApp) -> Result<(), String> {
        let Some(noted) = writing.take_if(|begun| begun.has_to_be_noted()) else { return Ok(()) };
        let (noted, result) = context
            .background_spawn(async move {
                let result = noted.note();
                (noted, result)
            })
            .await;
        *writing = Some(noted);
        result.map_err(|error| error.to_string())
    }

    /// Says that what `writing` noted is written, or will never be. When a person has gone on meanwhile, it is noted anew in the background.
    pub async fn end_writing(writing: Option<AgentWriting>, context: &AsyncApp) {
        if let Some(ended) = writing {
            context.background_spawn(async move { ended.end() }).await;
        }
    }

    /// Starts to write with `begin`, on behalf of whoever is behind what runs right now, once `writing` is noted on the disk, and at once when there is nothing
    /// to note. When that cannot be noted, nothing is written for an agent, and a person notices nothing.
    pub(crate) fn write_noted<Written: 'static>(
        app: &mut App,
        mut writing: Option<AgentWriting>,
        begin: impl FnOnce(&mut App) -> Task<Result<Written, String>> + 'static,
    ) -> Task<Result<Written, String>> {
        if !writing.as_ref().is_some_and(AgentWriting::has_to_be_noted) {
            let written = begin(app);
            return app.spawn(async move |task_app| {
                let outcome = written.await;
                Self::end_writing(writing, task_app).await;
                outcome
            });
        }
        let origin = CommandDispatcher::origin(app);
        app.spawn(async move |task_app| {
            if let Err(refusal) = Self::note_on_disk(&mut writing, task_app).await
                && matches!(origin, CommandOrigin::Agent(_))
            {
                return Err(refusal);
            }
            let written = task_app.update(|begin_app| CommandDispatcher::run_for(begin_app, origin, begin));
            let outcome = written.await;
            Self::end_writing(writing, task_app).await;
            outcome
        })
    }

    /// Takes away, in the background, the notes that count for nothing any more (MCPOPTIONS-067).
    pub(crate) fn settle_notes(app: &mut App) {
        let gate = Self::gate(app);
        if gate.has_notes_to_settle() {
            app.background_spawn(async move { gate.settle_notes() }).detach();
        }
    }

    /// Returns what whoever is behind the work is told about `refusal`.
    pub fn refusal_text(refusal: EvaluationRefusal) -> String {
        match refusal {
            EvaluationRefusal::NeedsRunPrograms => permission_refusal(&RUN_PROGRAMS),
            EvaluationRefusal::NeedsOpenSolutions => permission_refusal(&OPEN_SOLUTIONS),
            EvaluationRefusal::Waits => WAITING_MESSAGE.to_owned(),
        }
    }

    /// Returns what whoever is behind what runs right now is told about `refusal`, which was decided just now for `work`. An agent can have waited until then,
    /// so what it lacks is said by the one place for that, which knows whether MCP itself was switched off and names all that is missing (MCPOPTIONS-043).
    fn refusal_now(app: &App, refusal: EvaluationRefusal, work: EvaluationWork) -> String {
        let mut needs = Self::further_needs(app, work);
        match refusal {
            EvaluationRefusal::NeedsRunPrograms => needs.insert(0, &RUN_PROGRAMS),
            EvaluationRefusal::NeedsOpenSolutions => {}
            EvaluationRefusal::Waits => return Self::refusal_text(refusal),
        }
        AgentPermissions::check_waiting(app, &needs).err().unwrap_or_else(|| Self::refusal_text(refusal))
    }

    /// Returns who is behind what runs right now.
    fn cause(app: &App) -> EvaluationCause {
        match CommandDispatcher::origin(app) {
            CommandOrigin::User => EvaluationCause::Person,
            CommandOrigin::Agent(_) => EvaluationCause::Agent {
                may_open_solutions: AgentPermissions::is_on(app, &OPEN_SOLUTIONS),
                may_run_programs: AgentPermissions::is_on(app, &RUN_PROGRAMS),
            },
            CommandOrigin::Rustide => EvaluationCause::Rustide,
        }
    }
}
