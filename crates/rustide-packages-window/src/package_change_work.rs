//! The [`PackageChangeWork`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use async_channel::Receiver;
use gpui::{App, AsyncApp, Entity, Subscription};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_host_protocol::{MessageFromHost, OtherProjectChange, PackageEffect, PackageLicenseDemand, PreparePackageChangeOutcome, StillNeededPackage};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, FileAccess, PackageRestoreEnd, PackageTurns, PreparedQuestion, Question, QuestionLook, QuestionService,
    SettingsRegistry, SolutionService, StatusMessage, follow_changed_files, main_document_well,
};
use rustide_workspace::{OutputLineKind, PackageFileNote};

use crate::{
    bounded_work::{PROJECTS_AT_ONCE, try_bounded, until_closed},
    change_report::ChangeReport,
    license_question::{ACCEPT, LICENSE_LOOK, demanding_packages, license_question},
    package_change_run::{ChangeResult, ChangeStep, PackageChangeRun},
    package_host::PackageHost,
    package_trouble::PackageTrouble,
    packages_view_commands::SHOW_PREVIEW,
    planned_change::{PlannedChange, refusal_text},
    planned_changes::{PlannedChanges, gone_text},
    preview_question::{APPLY, PREVIEW_LOOK, preview_question},
    project_file_writer::{CHANGE_NEEDS, ProjectFileWriter, TakeBackFailure, WrittenPackageFiles, file_name},
};

/// How long it takes until it is looked again whether another question is still open.
const QUESTION_PAUSE: Duration = Duration::from_millis(500);

/// How many files that got their former text back are named at the end, one by one.
const NAMED_FILE_COUNT: usize = 2;

/// What is said in the Error List in place of a reason that can name what a person has found (NUGET-090).
const NOT_INSTALLED: &str = "A package could not be installed. The output \"Package Manager\" says why.";

/// What is said there in place of a reason that can tell something of a project outside the folders of agents (NUGET-100).
const NOT_CHANGED: &str = "The packages could not be changed. The output \"Package Manager\" says why.";

/// Carries [`PlannedChanges`] out, step by step (NUGET-053), and tells its [`PackageChangeRun`]. It owns that, so it does not depend on the window.
pub(crate) struct PackageChangeWork {
    /// What changes.
    pub(crate) plan: PlannedChanges,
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
    /// Something went wrong in the project whose file this is, for this reason.
    FailedIn(PathBuf, String),
    /// Somebody declined a license.
    Declined,
    /// Somebody has cancelled it.
    Cancelled,
    /// The solution was closed.
    SolutionClosed,
}

/// What the host says about a change that fits in one project.
#[derive(Debug)]
struct TriedChange {
    /// The packages that get another version, come or go.
    effects: Vec<PackageEffect>,
    /// The packages that want their license accepted.
    licenses: Vec<PackageLicenseDemand>,
    /// The packages that stay because others need them.
    still_needed: Vec<StillNeededPackage>,
}

/// A change that was made.
#[derive(Debug)]
struct MadeChange {
    /// The packages that stay because others need them.
    still_needed: Vec<StillNeededPackage>,
    /// What else there is to know about the files, for each project.
    notes: Vec<Vec<PackageFileNote>>,
}

/// A change that was not made.
#[derive(Debug)]
struct UnmadeChange {
    /// Why.
    stop: Stop,
    /// What became of the files, in sentences, if they were written.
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
    /// Carries the change out and says how it ended. Whoever calls this has the turn (NUGET-058).
    pub(crate) async fn carry_out(self, app: &mut AsyncApp) {
        let outcome = self.change(app).await;
        self.tell_end(outcome, app).await;
    }

    /// Does the four steps, and takes the files back when the restore does not succeed (NUGET-055).
    async fn change(&self, app: &AsyncApp) -> Result<MadeChange, UnmadeChange> {
        app.update(|begin_app| {
            self.report.begin(self.plan.beginning(), self.plan.reading_needs().clone(), begin_app);
            StatusMessage::set_guarded(begin_app, Guarded::new(self.plan.beginning(), self.plan.reading_needs().clone()));
        });
        let notes = self.prepare(app).await?;
        let tried = self.try_out(app).await?;
        self.preview(&tried, &notes, app).await?;
        self.have_accepted(demands_of(&tried), app).await?;
        let written = self.write(&notes, app).await?;
        self.go_on(ChangeStep::Restoring, app);
        // Whoever cancelled while the file was written wants the packages as they were.
        let restored = match self.check_cancelled() {
            Ok(()) => self.restore(app).await,
            Err(stop) => Err(stop),
        };
        match restored {
            Ok(()) => Ok(MadeChange { still_needed: tried.into_iter().flat_map(|part| part.still_needed).collect(), notes }),
            // The next opening restores what the file says, as when Rustide itself ends now.
            Err(Stop::SolutionClosed) => {
                Err(UnmadeChange { stop: Stop::SolutionClosed, file_notes: Some(vec!["The files of the project have the change.".to_owned()]) })
            }
            Err(stop) => Err(UnmadeChange { stop, file_notes: Some(self.take_back(written, &notes, app).await) }),
        }
    }

    /// Checks that this is a simple case (NUGET-057), and restores the packages first when they are out of date. Returns what else there is to know about the
    /// files, for each project.
    async fn prepare(&self, app: &AsyncApp) -> Result<Vec<Vec<PackageFileNote>>, Stop> {
        self.go_on(ChangeStep::Preparing, app);
        self.check_permissions(app)?;
        let (writer, _following) = self.writer(app)?;
        let plan = self.plan.clone();
        let notes = app.background_executor().spawn(async move { writer.check(&plan) }).await.map_err(Stop::because)?;
        let needs_restore = app.update(|needs_app| self.turns.needs_restore(needs_app));
        if self.unless_cancelled(needs_restore).await? {
            self.say(OutputLineKind::BuildMessage, "The packages are out of date, so they are restored first.");
            self.restore(app).await?;
        }
        Ok(notes)
    }

    /// Lets the host try the change out for each project, some of them at the same time, and writes to the output what comes of it (NUGET-098).
    async fn try_out(&self, app: &AsyncApp) -> Result<Vec<TriedChange>, Stop> {
        self.go_on(ChangeStep::TryingOut, app);
        self.check_permissions(app)?;
        let plan = self.plan.clone();
        let others = app.background_executor().spawn(async move { plan.others_by_part() }).await;
        let works = self.plan.parts().iter().zip(others).map(|(part, part_others)| self.try_out_part(part, part_others, app)).collect();
        let tried = try_bounded(works, PROJECTS_AT_ONCE).await?;
        for (part, of_part) in self.plan.parts().iter().zip(&tried) {
            if self.plan.has_several_projects() && !of_part.effects.is_empty() {
                self.say(OutputLineKind::BuildText, format!("{}:", part.project_name));
            }
            self.say_effects(&of_part.effects);
        }
        Ok(tried)
    }

    /// Writes to the output what `effects` say.
    fn say_effects(&self, effects: &[PackageEffect]) {
        for effect in effects {
            let text = match (&effect.version_before, &effect.version_after) {
                (Some(before), Some(after)) => format!("  {}: {before} becomes {after}", effect.name),
                (None, Some(after)) => format!("  {} {after} is added", effect.name),
                (Some(before), None) => format!("  {} {before} goes", effect.name),
                (None, None) => continue,
            };
            self.say(OutputLineKind::BuildText, text);
        }
    }

    /// Lets the host try `part` out while the same change does `others` in other projects.
    async fn try_out_part(&self, part: &PlannedChange, others: Vec<OtherProjectChange>, app: &AsyncApp) -> Result<TriedChange, Stop> {
        let asked = app.update(|ask_app| self.host.update(ask_app, |host, context| host.try_out(part, others, context)));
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
            PreparePackageChangeOutcome::Prepared { effects, licenses, still_needed } => Ok(TriedChange { effects, licenses, still_needed }),
            PreparePackageChangeOutcome::Refused { reason } => Err(self.failed_in(part, refusal_text(&reason))),
            PreparePackageChangeOutcome::Cancelled => Err(Stop::Cancelled),
            PreparePackageChangeOutcome::Failed { failure } => Err(self.failed_in(part, PackageTrouble::Failed(failure).to_string())),
        }
    }

    /// Returns the stop for `reason` in the project of `part`, which is named when there are others.
    fn failed_in(&self, part: &PlannedChange, reason: String) -> Stop {
        let text = if self.plan.has_several_projects() { format!("{}: {reason}", part.project_name) } else { reason };
        Stop::FailedIn(part.project.clone(), text)
    }

    /// Shows what the change leads to, if the preview is switched on, and goes on only after Apply (NUGET-034).
    async fn preview(&self, tried: &[TriedChange], notes: &[Vec<PackageFileNote>], app: &AsyncApp) -> Result<(), Stop> {
        if !app.update(|setting_app| SettingsRegistry::get(setting_app, &SHOW_PREVIEW)) {
            return Ok(());
        }
        self.go_on(ChangeStep::Previewing, app);
        let parts =
            self.plan.parts().iter().zip(tried).zip(notes).map(|((part, of_part), part_notes)| (part, of_part.effects.as_slice(), part_notes.as_slice()));
        let is_applied = self.ask(preview_question(self.plan.origin(), parts), PREVIEW_LOOK, APPLY.id, app).await?;
        if is_applied { Ok(()) } else { Err(Stop::Cancelled) }
    }

    /// Asks a person to accept the licenses of `demands`, if there are any (NUGET-033). A change of an agent ends here (NUGET-067).
    async fn have_accepted(&self, demands: Vec<PackageLicenseDemand>, app: &AsyncApp) -> Result<(), Stop> {
        if demands.is_empty() {
            return Ok(());
        }
        let origin = self.plan.origin();
        if matches!(origin, CommandOrigin::Agent(_)) {
            let names = demanding_packages(&demands);
            return Err(Stop::because(format!("Only a person can accept the licenses that these packages ask for: {names}.")));
        }
        self.go_on(ChangeStep::AskingAboutLicenses, app);
        let is_accepted = self.ask(license_question(&demands, &self.plan.place(), origin, self.plan.reading_needs()), LICENSE_LOOK, ACCEPT.id, app).await?;
        if is_accepted { Ok(()) } else { Err(Stop::Declined) }
    }

    /// Asks `question` in a dialog that looks like `look`, once no other question is open. Returns whether the answer was `wanted`, which an agent can give
    /// only when it may use every file of the change (NUGET-100).
    async fn ask(&self, question: Question, look: QuestionLook, wanted: &'static str, app: &AsyncApp) -> Result<bool, Stop> {
        let can_ask = || app.update(|check_app| QuestionService::check_none_open(check_app).is_ok());
        while !can_ask() {
            self.unless_cancelled(app.background_executor().timer(QUESTION_PAUSE)).await?;
        }
        let (sender, answered) = async_channel::bounded(1);
        let take = move |answer: &'static str, _: &mut App| {
            if sender.try_send(answer == wanted).is_err() {
                tracing::debug!("a question was answered after its change had ended");
            }
        };
        let plan = self.plan.clone();
        let check = move |answer: &'static str, check_app: &mut App| {
            let access = FileAccess::now(check_app);
            if answer == wanted && !access.is_unrestricted() { plan.files().into_iter().try_for_each(|file| access.check(file, None)) } else { Ok(()) }
        };
        let prepared = PreparedQuestion::new(question, take).with_check(check).with_look(look);
        let id = app.update(|ask_app| QuestionService::ask_prepared(ask_app, prepared)).map_err(|error| Stop::because(error.to_string()))?;
        match self.unless_cancelled(answered.recv()).await {
            // A question that went away without an answer changes nothing.
            Ok(given) => Ok(given.unwrap_or(false)),
            Err(stop) => {
                app.update(|withdraw_app| QuestionService::withdraw(withdraw_app, id));
                Err(stop)
            }
        }
    }

    /// Writes the files (NUGET-054, NUGET-057) when that still leads to what `notes` say, and tells the documents and the solution.
    async fn write(&self, notes: &[Vec<PackageFileNote>], app: &AsyncApp) -> Result<WrittenPackageFiles, Stop> {
        self.check_cancelled()?;
        self.go_on(ChangeStep::Writing, app);
        self.check_permissions(app)?;
        self.check_projects(app)?;
        let (writer, following) = self.writer(app)?;
        let (plan, expected) = (self.plan.clone(), notes.to_vec());
        let written = app.background_executor().spawn(async move { writer.write(&plan, &expected) }).await.map_err(Stop::because)?;
        drop(following);
        self.tell_of_files(&written.paths(), notes, app);
        Ok(written)
    }

    /// Checks that the solution still has every project of the change (NUGET-099).
    fn check_projects(&self, app: &AsyncApp) -> Result<(), Stop> {
        app.update(|check_app| {
            let session = self.solution.read(check_app).session().ok_or(Stop::SolutionClosed)?;
            match self.plan.parts().iter().find(|part| session.project_state(&part.project).is_none()) {
                Some(part) => Err(Stop::because(gone_text(&part.project_name))),
                None => Ok(()),
            }
        })
    }

    /// Gives each written file its former text back and restores the packages with that (NUGET-055). Returns what became of the files, in sentences.
    async fn take_back(&self, written: WrittenPackageFiles, notes: &[Vec<PackageFileNote>], app: &AsyncApp) -> Vec<String> {
        self.go_on(ChangeStep::TakingBack, app);
        let (mut sentences, mut taken_back) = (Vec::new(), Vec::new());
        for (path, outcome) in app.background_executor().spawn(async move { written.take_back() }).await {
            let name = file_name(&path);
            match outcome {
                Ok(()) => taken_back.push(path),
                Err(TakeBackFailure::ChangedMeanwhile) => {
                    sentences.push(format!("Something else has changed {name} meanwhile, so it was left alone and the change is still in it."));
                }
                Err(TakeBackFailure::Unwritable(reason)) => {
                    let why = reason.trim_end_matches('.');
                    sentences.push(format!("{name} could not get its former text back, so the change is still in it: {why}."));
                }
            }
        }
        // The files of a change of one project are named: its own, and the central one.
        if taken_back.len() > NAMED_FILE_COUNT {
            sentences.insert(0, format!("{} files have their former texts again.", taken_back.len()));
        } else {
            let named = taken_back.iter().map(|path| format!("{} has its former text again.", file_name(path)));
            sentences.splice(0..0, named);
        }
        if !taken_back.is_empty() {
            self.tell_of_files(&taken_back, notes, app);
            if let Err(Stop::Failed(reasons)) = self.restore(app).await {
                sentences.push(format!("The packages were not restored afterwards. {}", reasons.join(" ")));
            }
        }
        sentences
    }

    /// Restores the packages on behalf of whoever wants the change, whose permissions are looked at again there (NUGET-067).
    async fn restore(&self, app: &AsyncApp) -> Result<(), Stop> {
        let ending = app.update(|restore_app| {
            AgentPermissions::check_going_on_for(restore_app, self.plan.origin(), CHANGE_NEEDS)?;
            self.turns.restore(self.plan.origin(), restore_app)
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
    async fn tell_end(&self, outcome: Result<MadeChange, UnmadeChange>, app: &AsyncApp) {
        let project = match &outcome {
            Err(UnmadeChange { stop: Stop::FailedIn(project, _), .. }) => Some(project.clone()),
            Ok(_) | Err(_) => self.plan.parts().first().map(|part| part.project.clone()),
        };
        let (result, message, errors) = match outcome {
            Ok(made) => (ChangeResult::Succeeded, success_text(&self.plan, &made), Vec::new()),
            Err(unmade) => self.failure_texts(&unmade, app),
        };
        let told = Guarded::new(message, self.plan.reading_needs().clone());
        show_end((&self.run, &self.report), &project.unwrap_or_default(), (result, told, errors), app).await;
    }

    /// Returns the result of a change that was not made, its message and its errors for the Error List.
    fn failure_texts(&self, unmade: &UnmadeChange, app: &AsyncApp) -> (ChangeResult, String, Vec<String>) {
        let (result, why, reasons) = match &unmade.stop {
            Stop::Failed(reasons) => (ChangeResult::Failed, reasons.join(" "), reasons.clone()),
            Stop::FailedIn(_, reason) => (ChangeResult::Failed, reason.clone(), vec![reason.clone()]),
            Stop::Declined => (ChangeResult::Cancelled, "The license was not accepted.".to_owned(), Vec::new()),
            Stop::Cancelled => (ChangeResult::Cancelled, "The change was canceled.".to_owned(), Vec::new()),
            Stop::SolutionClosed => (ChangeResult::Cancelled, "The solution was closed.".to_owned(), Vec::new()),
        };
        // Every agent reads the Error List, and before the file is written nobody but whoever searched knows the package.
        let is_secret = unmade.file_notes.is_none() && self.plan.is_installing() && !reasons.is_empty();
        let reaches_outside = || {
            let access = app.update(|access_app| FileAccess::of(access_app, CommandOrigin::Agent(None)));
            self.plan.files().into_iter().any(|file| access.check(file, None).is_err())
        };
        let errors = if is_secret {
            vec![NOT_INSTALLED.to_owned()]
        } else if !reasons.is_empty() && reaches_outside() {
            vec![NOT_CHANGED.to_owned()]
        } else {
            reasons
        };
        let mut sentences = vec![self.plan.failure(), why];
        sentences.extend(unmade.file_notes.iter().flatten().cloned());
        (result, sentences.join(" "), errors)
    }

    /// Returns what writes the files on behalf of whoever wants the change, with what is kept until then.
    fn writer(&self, app: &AsyncApp) -> Result<(ProjectFileWriter, Vec<Subscription>), Stop> {
        let made =
            app.update(|writer_app| CommandDispatcher::run_for(writer_app, self.plan.origin(), |origin_app| ProjectFileWriter::now(&self.plan, origin_app)));
        made.map_err(Stop::because)
    }

    /// Tells the documents that the files at `paths` have changed, and the solution that the packages of each project have that this reaches by `notes`.
    fn tell_of_files(&self, paths: &[PathBuf], notes: &[Vec<PackageFileNote>], app: &AsyncApp) {
        app.update(|told_app| {
            CommandDispatcher::run_for(told_app, self.plan.origin(), |origin_app| {
                if let Some(documents) = main_document_well(origin_app) {
                    follow_changed_files(&documents, paths, origin_app);
                }
                for project in self.plan.changed_projects(notes) {
                    if !self.solution.update(origin_app, |service, context| service.change_packages(&project, context)) {
                        tracing::debug!("the solution of a changed project file is not open any more");
                    }
                }
            });
        });
    }

    /// Checks that an agent may still change packages (NUGET-067).
    fn check_permissions(&self, app: &AsyncApp) -> Result<(), Stop> {
        app.update(|check_app| AgentPermissions::check_going_on_for(check_app, self.plan.origin(), CHANGE_NEEDS)).map_err(Stop::because)
    }

    /// Checks that nobody has cancelled the change.
    fn check_cancelled(&self) -> Result<(), Stop> {
        if self.cancelled.is_closed() { Err(Stop::Cancelled) } else { Ok(()) }
    }

    /// Waits for `work`, or until somebody cancels the change. `work` is given up then.
    async fn unless_cancelled<Output>(&self, work: impl Future<Output = Output>) -> Result<Output, Stop> {
        until_closed(&self.cancelled, work).await.ok_or(Stop::Cancelled)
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

/// Says that the change of `run` has ended: its result, the message, and the errors for the Error List, which stand there for the project at `project`.
pub(crate) async fn show_end(
    (run, report): (&Entity<PackageChangeRun>, &ChangeReport),
    project: &Path,
    (result, message, errors): (ChangeResult, Guarded<String>, Vec<String>),
    app: &AsyncApp,
) {
    let kind = match result {
        ChangeResult::Succeeded => OutputLineKind::BuildMessage,
        ChangeResult::Failed => OutputLineKind::Error,
        ChangeResult::Cancelled => OutputLineKind::Warning,
    };
    report.say(kind, message.unguarded().clone());
    app.update(|show_app| report.show_errors(project, errors, show_app)).await;
    app.update(|end_app| {
        StatusMessage::set_guarded(end_app, message.clone());
        run.update(end_app, |ended, context| ended.finish(result, message, context));
    });
}

/// Returns the packages of `tried` that want their license accepted, each version once.
fn demands_of(tried: &[TriedChange]) -> Vec<PackageLicenseDemand> {
    let mut known = BTreeSet::new();
    let demands = tried.iter().flat_map(|part| &part.licenses);
    demands.filter(|demand| known.insert((demand.package.name.to_lowercase(), demand.package.version.clone()))).cloned().collect()
}

/// Returns what is said when `plan` was carried out as `made` says: also which central versions stayed (NUGET-057), and who needs the packages that stay
/// (NUGET-035). Each sentence stands there once, whatever number of projects it holds for.
fn success_text(plan: &PlannedChanges, made: &MadeChange) -> String {
    let kept = plan.parts().iter().zip(&made.notes).flat_map(|(part, notes)| {
        let file = part.central_file().map(file_name).unwrap_or_default();
        notes.iter().filter_map(move |note| match note {
            PackageFileNote::CentralVersionKept { package, version, chosen } if version != chosen => {
                Some(format!("{file} names {package} already, so its version {version} there counts and not {chosen}."))
            }
            PackageFileNote::CentralVersionKept { .. } | PackageFileNote::CentralVersionChanged { .. } | PackageFileNote::RangeReplaced { .. } => None,
        })
    });
    let mut needed_by: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for package in &made.still_needed {
        needed_by.entry(&package.name).or_default().extend(package.needed_by.iter().map(String::as_str));
    }
    let stays = needed_by.into_iter().map(|(name, others)| {
        let others: Vec<&str> = others.into_iter().collect();
        format!("{name} stays as a transitive package, because it is needed by {}.", others.join(", "))
    });
    let mut known = BTreeSet::new();
    let sentences = [plan.success(&made.notes)].into_iter().chain(kept).chain(stays);
    let sentences: Vec<String> = sentences.filter(|sentence| known.insert(sentence.clone())).collect();
    sentences.join(" ")
}
