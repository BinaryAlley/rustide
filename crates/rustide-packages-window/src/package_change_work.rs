//! The [`PackageChangeWork`] type.

use std::{
    future::{Future, poll_fn},
    path::PathBuf,
    pin::pin,
    rc::Rc,
    slice,
    task::Poll,
    time::Duration,
};

use async_channel::Receiver;
use gpui::{App, AsyncApp, Entity, Subscription};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_host_protocol::{MessageFromHost, PackageLicenseDemand, PreparePackageChangeOutcome, StillNeededPackage};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, PackageRestoreEnd, PackageTurn, PackageTurns, QuestionService, SolutionService, StatusMessage, follow_changed_files,
    main_document_well,
};
use rustide_workspace::OutputLineKind;

use crate::{
    change_report::ChangeReport,
    license_question::{ACCEPT, demanding_packages, license_question},
    package_change_run::{ChangeResult, ChangeStep, PackageChangeRun},
    package_host::PackageHost,
    package_trouble::PackageTrouble,
    packages_permission::ASK_PACKAGE_SOURCES,
    planned_change::{PlannedChange, refusal_text},
    project_file_writer::{CHANGE_NEEDS, ProjectFileWriter, TakeBackFailure, WrittenProjectFile},
};

/// How long it takes until it is looked again whether another question is still open.
const QUESTION_PAUSE: Duration = Duration::from_millis(500);

/// What is said in the Error List in place of a reason that can name what a person has found (NUGET-090).
const NOT_INSTALLED: &str = "A package could not be installed. The output \"Package Manager\" says why.";

/// Carries a [`PlannedChange`] out, step by step (NUGET-053), and tells its [`PackageChangeRun`]. It owns that, so it does not depend on the window.
pub(crate) struct PackageChangeWork {
    /// What changes.
    pub(crate) plan: PlannedChange,
    /// What shows how far it is.
    pub(crate) run: Entity<PackageChangeRun>,
    /// Closes when the change is to be cancelled.
    pub(crate) cancelled: Receiver<()>,
    /// The host that tries it out.
    pub(crate) host: Entity<PackageHost>,
    /// The solution with the project.
    pub(crate) solution: Entity<SolutionService>,
    /// What restores the packages, one change at a time.
    pub(crate) turns: Rc<dyn PackageTurns>,
    /// Where it says what it does.
    pub(crate) report: Rc<ChangeReport>,
}

/// Why a change does not go on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stop {
    /// Something went wrong, for these reasons.
    Failed(Vec<String>),
    /// Somebody declined a license.
    Declined,
    /// Somebody has cancelled it.
    Cancelled,
    /// The solution was closed.
    SolutionClosed,
}

/// A change that was not made.
#[derive(Debug)]
struct UnmadeChange {
    /// Why.
    stop: Stop,
    /// What became of the project file, in sentences, if it was written.
    file_notes: Option<Vec<String>>,
}

impl From<Stop> for UnmadeChange {
    fn from(stop: Stop) -> Self {
        Self { stop, file_notes: None }
    }
}

impl Stop {
    /// Returns the stop for the one reason `reason`.
    fn because(reason: impl Into<String>) -> Self {
        Self::Failed(vec![reason.into()])
    }
}

impl PackageChangeWork {
    /// Carries the change out and says how it ended. The turn is kept until the very end, so that nothing builds or restores in between (NUGET-058).
    pub(crate) async fn carry_out(self, app: &mut AsyncApp) {
        let turn = self.wait_for_turn(app).await;
        let (_kept, outcome) = match turn {
            Ok(turn) => (Some(turn), self.change(app).await),
            Err(stop) => (None, Err(stop.into())),
        };
        self.tell_end(outcome, app).await;
    }

    /// Waits until nothing else builds, restores or changes packages.
    async fn wait_for_turn(&self, app: &AsyncApp) -> Result<PackageTurn, Stop> {
        let turn = app.update(|turn_app| self.turns.take_turn(turn_app));
        self.unless_cancelled(turn.recv()).await?.map_err(|_| Stop::SolutionClosed)
    }

    /// Does the four steps, and takes the file back when the restore does not succeed (NUGET-055).
    async fn change(&self, app: &AsyncApp) -> Result<Vec<StillNeededPackage>, UnmadeChange> {
        app.update(|begin_app| {
            self.report.begin(self.plan.beginning(), begin_app);
            StatusMessage::set_guarded(begin_app, Guarded::new(self.plan.beginning(), Some(&ASK_PACKAGE_SOURCES)));
        });
        self.prepare(app).await?;
        let still_needed = self.try_out(app).await?;
        let written = self.write(app).await?;
        self.go_on(ChangeStep::Restoring, app);
        // Whoever cancelled while the file was written wants the packages as they were.
        let restored = match self.check_cancelled() {
            Ok(()) => self.restore(app).await,
            Err(stop) => Err(stop),
        };
        match restored {
            Ok(()) => Ok(still_needed),
            // The next opening restores what the file says, as when Rustide itself ends now.
            Err(Stop::SolutionClosed) => {
                Err(UnmadeChange { stop: Stop::SolutionClosed, file_notes: Some(vec!["The project file names the change.".to_owned()]) })
            }
            Err(stop) => Err(UnmadeChange { stop, file_notes: Some(self.take_back(written, app).await) }),
        }
    }

    /// Checks that this is a simple case (NUGET-057), and restores the packages first when they are out of date.
    async fn prepare(&self, app: &AsyncApp) -> Result<(), Stop> {
        self.go_on(ChangeStep::Preparing, app);
        self.check_permissions(app)?;
        let (writer, _following) = self.writer(app)?;
        let (project, changes) = (self.plan.project.clone(), self.plan.changes.clone());
        let checked = app.background_executor().spawn(async move { writer.check(&project, &changes) }).await;
        checked.map_err(Stop::because)?;
        let needs_restore = app.update(|needs_app| self.turns.needs_restore(needs_app));
        if self.unless_cancelled(needs_restore).await? {
            self.say(OutputLineKind::BuildMessage, "The packages are out of date, so they are restored first.");
            self.restore(app).await?;
        }
        Ok(())
    }

    /// Lets the host try the change out, and has the licenses accepted. Returns the packages that stay because others need them.
    async fn try_out(&self, app: &AsyncApp) -> Result<Vec<StillNeededPackage>, Stop> {
        self.go_on(ChangeStep::TryingOut, app);
        self.check_permissions(app)?;
        let asked = app.update(|ask_app| self.host.update(ask_app, |host, context| host.try_out(self.plan.clone(), context)));
        let mut answers = asked.ok_or(Stop::SolutionClosed)?;
        let outcome = loop {
            match self.unless_cancelled(answers.next()).await? {
                Ok(MessageFromHost::BuildOutputNotification(said)) => {
                    let request_id = said.request_id;
                    self.report.forward(said);
                    app.update(|take_app| self.host.read(take_app).take_output(request_id));
                }
                Ok(MessageFromHost::PreparePackageChangeResponse(response)) => break response.outcome,
                Ok(_) => return Err(Stop::because(PackageTrouble::Misunderstood.to_string())),
                Err(error) => {
                    let trouble = PackageTrouble::HostStopped(error.to_string());
                    app.update(|stop_app| self.host.update(stop_app, |host, context| host.has_stopped(&trouble, context)));
                    return Err(Stop::because(trouble.to_string()));
                }
            }
        };
        match outcome {
            PreparePackageChangeOutcome::Prepared { effects, licenses, still_needed } => {
                for effect in effects {
                    let text = match (effect.version_before, effect.version_after) {
                        (Some(before), Some(after)) => format!("  {}: {before} becomes {after}", effect.name),
                        (None, Some(after)) => format!("  {} {after} is added", effect.name),
                        (Some(before), None) => format!("  {} {before} goes", effect.name),
                        (None, None) => continue,
                    };
                    self.say(OutputLineKind::BuildText, text);
                }
                self.have_accepted(licenses, app).await?;
                Ok(still_needed)
            }
            PreparePackageChangeOutcome::Refused { reason } => Err(Stop::because(refusal_text(&reason))),
            PreparePackageChangeOutcome::Cancelled => Err(Stop::Cancelled),
            PreparePackageChangeOutcome::Failed { failure } => Err(Stop::because(PackageTrouble::Failed(failure).to_string())),
        }
    }

    /// Asks a person to accept the licenses of `demands`, if there are any (NUGET-033). A change of an agent ends here (NUGET-067).
    async fn have_accepted(&self, demands: Vec<PackageLicenseDemand>, app: &AsyncApp) -> Result<(), Stop> {
        if demands.is_empty() {
            return Ok(());
        }
        let origin = self.plan.origin;
        if matches!(origin, CommandOrigin::Agent(_)) {
            let names = demanding_packages(&demands);
            return Err(Stop::because(format!("Only a person can accept the licenses that these packages ask for: {names}.")));
        }
        self.go_on(ChangeStep::AskingAboutLicenses, app);
        let can_ask = || app.update(|check_app| QuestionService::check_none_open(check_app).is_ok());
        while !can_ask() {
            self.unless_cancelled(app.background_executor().timer(QUESTION_PAUSE)).await?;
        }
        let (sender, answered) = async_channel::bounded(1);
        let question = license_question(&demands, &self.plan.project_name, origin);
        let take = move |answer: &'static str, _: &mut App| {
            if sender.try_send(answer == ACCEPT.id).is_err() {
                tracing::debug!("a license was answered after its change had ended");
            }
        };
        let id = app.update(|ask_app| QuestionService::ask(ask_app, question, take)).map_err(|error| Stop::because(error.to_string()))?;
        match self.unless_cancelled(answered.recv()).await {
            Ok(Ok(true)) => Ok(()),
            Ok(Ok(false) | Err(_)) => Err(Stop::Declined),
            Err(stop) => {
                app.update(|withdraw_app| QuestionService::withdraw(withdraw_app, id));
                Err(stop)
            }
        }
    }

    /// Writes the project file (NUGET-054), and tells the documents and the solution.
    async fn write(&self, app: &AsyncApp) -> Result<WrittenProjectFile, Stop> {
        self.check_cancelled()?;
        self.go_on(ChangeStep::Writing, app);
        self.check_permissions(app)?;
        let (writer, following) = self.writer(app)?;
        let (project, changes) = (self.plan.project.clone(), self.plan.changes.clone());
        let written = app.background_executor().spawn(async move { writer.write(&project, &changes) }).await.map_err(Stop::because)?;
        drop(following);
        self.tell_of_file(app);
        Ok(written)
    }

    /// Gives the project file its former text back and restores the packages with that (NUGET-055). Returns what became of the file, in sentences.
    async fn take_back(&self, written: WrittenProjectFile, app: &AsyncApp) -> Vec<String> {
        self.go_on(ChangeStep::TakingBack, app);
        match app.background_executor().spawn(async move { written.take_back() }).await {
            Ok(()) => {
                self.tell_of_file(app);
                let mut notes = vec!["The project file has its former text again.".to_owned()];
                match self.restore(app).await {
                    Err(Stop::Failed(reasons)) => notes.push(format!("The packages were not restored afterwards. {}", reasons.join(" "))),
                    Ok(()) | Err(Stop::Declined | Stop::Cancelled | Stop::SolutionClosed) => {}
                }
                notes
            }
            Err(TakeBackFailure::ChangedMeanwhile) => {
                vec!["Something else has changed the project file meanwhile, so it was left alone and the change is still in it.".to_owned()]
            }
            Err(TakeBackFailure::Unwritable(reason)) => {
                vec![format!("The project file could not get its former text back, so the change is still in it: {}.", reason.trim_end_matches('.'))]
            }
        }
    }

    /// Restores the packages on behalf of whoever wants the change, whose permissions are looked at again there (NUGET-067).
    async fn restore(&self, app: &AsyncApp) -> Result<(), Stop> {
        let ending = app.update(|restore_app| {
            AgentPermissions::check_going_on_for(restore_app, self.plan.origin, CHANGE_NEEDS)?;
            self.turns.restore(self.plan.origin, restore_app)
        });
        match ending.map_err(Stop::because)?.recv().await {
            Ok(PackageRestoreEnd::Succeeded) => Ok(()),
            Ok(PackageRestoreEnd::Failed { reasons }) if reasons.is_empty() => Err(Stop::because("The packages could not be restored.")),
            Ok(PackageRestoreEnd::Failed { reasons }) => Err(Stop::Failed(reasons)),
            Ok(PackageRestoreEnd::Cancelled) => Err(Stop::Cancelled),
            Err(_) => Err(Stop::SolutionClosed),
        }
    }

    /// Says how the change ended, in the output, the Error List, the status bar and the state.
    async fn tell_end(&self, outcome: Result<Vec<StillNeededPackage>, UnmadeChange>, app: &AsyncApp) {
        let (result, message, errors) = match outcome {
            Ok(still_needed) => (ChangeResult::Succeeded, success_text(&self.plan, &still_needed), Vec::new()),
            Err(unmade) => self.failure_texts(&unmade),
        };
        let kind = match result {
            ChangeResult::Succeeded => OutputLineKind::BuildMessage,
            ChangeResult::Failed => OutputLineKind::Error,
            ChangeResult::Cancelled => OutputLineKind::Warning,
        };
        self.say(kind, message.clone());
        app.update(|show_app| self.report.show_errors(&self.plan.project, errors, show_app)).await;
        app.update(|end_app| {
            StatusMessage::set_guarded(end_app, Guarded::new(message.clone(), Some(&ASK_PACKAGE_SOURCES)));
            self.run.update(end_app, |run, context| run.finish(result, message, context));
        });
    }

    /// Returns the result of a change that was not made, its message and its errors for the Error List.
    fn failure_texts(&self, unmade: &UnmadeChange) -> (ChangeResult, String, Vec<String>) {
        let (result, why, reasons) = match &unmade.stop {
            Stop::Failed(reasons) => (ChangeResult::Failed, reasons.join(" "), reasons.clone()),
            Stop::Declined => (ChangeResult::Cancelled, "The license was not accepted.".to_owned(), Vec::new()),
            Stop::Cancelled => (ChangeResult::Cancelled, "The change was canceled.".to_owned(), Vec::new()),
            Stop::SolutionClosed => (ChangeResult::Cancelled, "The solution was closed.".to_owned(), Vec::new()),
        };
        // Every agent reads the Error List, and before the file is written nobody but whoever searched knows the package.
        let is_secret = unmade.file_notes.is_none() && self.plan.is_installing() && !reasons.is_empty();
        let errors = if is_secret { vec![NOT_INSTALLED.to_owned()] } else { reasons };
        let mut sentences = vec![self.plan.failure(), why];
        sentences.extend(unmade.file_notes.iter().flatten().cloned());
        (result, sentences.join(" "), errors)
    }

    /// Returns what writes the project file on behalf of whoever wants the change, with what is kept until then.
    fn writer(&self, app: &AsyncApp) -> Result<(ProjectFileWriter, Vec<Subscription>), Stop> {
        let made = app
            .update(|writer_app| CommandDispatcher::run_for(writer_app, self.plan.origin, |origin_app| ProjectFileWriter::now(&self.plan.project, origin_app)));
        made.map_err(Stop::because)
    }

    /// Tells the documents and the solution that the project file has changed.
    fn tell_of_file(&self, app: &AsyncApp) {
        app.update(|told_app| {
            CommandDispatcher::run_for(told_app, self.plan.origin, |origin_app| {
                let project: &PathBuf = &self.plan.project;
                if let Some(documents) = main_document_well(origin_app) {
                    follow_changed_files(&documents, slice::from_ref(project), origin_app);
                }
                if !self.solution.update(origin_app, |service, context| service.change_packages(project, context)) {
                    tracing::debug!("the solution of a changed project file is not open any more");
                }
            });
        });
    }

    /// Checks that an agent may still change packages (NUGET-067).
    fn check_permissions(&self, app: &AsyncApp) -> Result<(), Stop> {
        app.update(|check_app| AgentPermissions::check_going_on_for(check_app, self.plan.origin, CHANGE_NEEDS)).map_err(Stop::because)
    }

    /// Checks that nobody has cancelled the change.
    fn check_cancelled(&self) -> Result<(), Stop> {
        if self.cancelled.is_closed() { Err(Stop::Cancelled) } else { Ok(()) }
    }

    /// Waits for `work`, or until somebody cancels the change. `work` is given up then.
    async fn unless_cancelled<Output>(&self, work: impl Future<Output = Output>) -> Result<Output, Stop> {
        let mut cancelled = pin!(self.cancelled.recv());
        let mut working = pin!(work);
        poll_fn(|task_context| {
            if cancelled.as_mut().poll(task_context).is_ready() {
                return Poll::Ready(Err(Stop::Cancelled));
            }
            working.as_mut().poll(task_context).map(Ok)
        })
        .await
    }

    /// Notes that the change does `step` now.
    fn go_on(&self, step: ChangeStep, app: &AsyncApp) {
        app.update(|step_app| self.run.update(step_app, |run, context| run.go_on(step, context)));
    }

    /// Writes `text` to the output.
    fn say(&self, kind: OutputLineKind, text: impl Into<String>) {
        self.report.say(kind, text.into());
    }
}

/// Returns what is said when `plan` was carried out: also who needs the packages of `still_needed`, which stay (NUGET-035).
fn success_text(plan: &PlannedChange, still_needed: &[StillNeededPackage]) -> String {
    let stays = still_needed.iter().map(|package| {
        let others = package.needed_by.join(", ");
        format!("{} stays as a transitive package, because it is needed by {others}.", package.name)
    });
    let sentences: Vec<String> = [plan.success()].into_iter().chain(stays).collect();
    sentences.join(" ")
}
