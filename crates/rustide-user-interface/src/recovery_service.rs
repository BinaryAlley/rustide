//! The [`RecoveryService`] type.

use std::{
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use futures_channel::oneshot::Canceled;
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Global, Subscription, Task, WeakEntity};
use jiff::Timestamp;
use rustide_platform::PathDestination;
use rustide_workspace::{LeftCopyId, RecoveryError};
use serde_json::{Value, json};

use crate::{
    ColumnList, DocumentWell, ExitProgress, FileAccess, ListRows as _, ModalDialog, SettingsRegistry, SolutionService, StatusMessage, UnsavedWork,
    WindowActivation,
    closing_solution::open_solution_beside_documents,
    copies_on_disk::{FoundCopies, find_copies, list_copies},
    exit_progress,
    file_sentences::FileSentences,
    offered_copy::{CopyRemark, OfferedCopy},
    recovering_documents::{OldCopy, read_copies, recover_document},
    recovery_choice::{RecoveryChoice, RecoveryRows},
    recovery_dialog::RecoveryDialog,
    recovery_keeper::HeldCopies,
    recovery_settings::DAYS_KEPT,
};

/// How long it takes at least until Rustide looks again for the copies of another one that seemed to run (RECOVER-022).
const TIME_BETWEEN_LOOKS: Duration = Duration::from_mins(1);

/// What the commands say when no copies are kept or offered in this Rustide.
const NOT_STARTED: &str = "This Rustide offers no unsaved work.";

/// What the commands of the dialog say while it is not open.
const NOT_OPEN: &str = "No unsaved work is offered now.";

/// Offers the copies of unsaved changes that a Rustide has left behind which did not end normally, and opens those documents again that the user wants back
/// (specs/shell/recovering-unsaved-work.md, RECOVER-040 to RECOVER-047).
///
/// [`UnsavedWork::start`] starts it too, and the application calls [`Self::offer`] once its main window is open. What the user chooses is kept here, so that
/// the dialog only draws it, and only the commands change it.
#[derive(Debug)]
pub struct RecoveryService {
    /// What keeps the copies of this Rustide, and reads those of others.
    work: Entity<UnsavedWork>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The copies that were left behind, as far as is known.
    copies: Vec<OfferedCopy>,
    /// How far it is.
    stage: RecoveryStage,
    /// What the user has chosen, while the dialog is open.
    choice: RecoveryChoice,
    /// The dialog, when there is a window for it.
    dialog: Option<ModalDialog>,
    /// The list in it, whose columns the state tells.
    list: WeakEntity<ColumnList<RecoveryRows>>,
    /// What the status bar says of the documents that could not be recovered since the user chose.
    failures: FileSentences,
    /// The marks of the copies that were offered since Rustide started, which are not offered again by themselves (RECOVER-022).
    offered: HashSet<String>,
    /// From when on it is worth looking again, when another Rustide seemed to run that can have just crashed.
    looks_again_from: Option<Instant>,
    /// Looks again when the main window becomes active.
    _subscription: Subscription,
}

/// The service of the application.
struct MainRecovery(Entity<RecoveryService>);

impl Global for MainRecovery {}

/// How far the offer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryStage {
    /// Nothing is offered.
    Resting,
    /// The copies are being looked for.
    Looking,
    /// The user chooses.
    Choosing,
    /// The documents are being opened.
    Recovering,
}

/// Why copies are looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookReason {
    /// Rustide has started, or another one that seemed to run can be gone. Only what the user has not decided about is offered.
    Started,
    /// The user wants to see all of them (RECOVER-047).
    Asked,
}

impl RecoveryService {
    /// Creates the service, which opens documents in `documents` and the solution in `solution`.
    pub(crate) fn start(app: &mut App, work: Entity<UnsavedWork>, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) {
        let service = app.new(|context| Self {
            work,
            solution: solution.clone(),
            documents: documents.clone(),
            copies: Vec::new(),
            stage: RecoveryStage::Resting,
            choice: RecoveryChoice::new(Vec::new(), true),
            dialog: None,
            list: WeakEntity::new_invalid(),
            failures: FileSentences::default(),
            offered: HashSet::new(),
            looks_again_from: None,
            _subscription: WindowActivation::observe(context, Self::window_activated),
        });
        app.set_global(MainRecovery(service));
    }

    /// Offers what a Rustide has left behind that did not end normally, if there is anything (RECOVER-040). It returns at once, and looks in the background.
    /// The application calls this when its main window is open.
    pub fn offer(app: &mut App) {
        if let Some(service) = Self::main(app) {
            service.update(app, |this, context| this.look(LookReason::Started, context));
        }
    }

    /// Returns the service of `app`, if one was started.
    pub(crate) fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainRecovery>().map(|main| main.0.clone())
    }

    /// Changes the service with `change`, for a command.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or the error of `change`.
    pub(crate) fn change(app: &mut App, change: impl FnOnce(&mut Self, &mut Context<'_, Self>) -> Result<(), String>) -> Result<(), String> {
        Self::main(app).ok_or(NOT_STARTED)?.update(app, change)
    }

    /// Returns whether copies are left behind, as far as is known (RECOVER-047).
    pub(crate) fn has_copies(app: &App) -> bool {
        Self::main(app).is_some_and(|service| !service.read(app).copies.is_empty())
    }

    /// Returns what the user has chosen.
    pub(crate) const fn choice(&self) -> &RecoveryChoice {
        &self.choice
    }

    /// Takes in the list of the dialog that has just opened.
    pub(crate) fn set_list(&mut self, list: &Entity<ColumnList<RecoveryRows>>) {
        self.list = list.downgrade();
    }

    /// Shows all copies that are left behind, or brings the dialog to the front that shows some already.
    ///
    /// # Errors
    ///
    /// Returns that Rustide is busy with them.
    pub(crate) fn show(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        match self.stage {
            RecoveryStage::Resting => self.look(LookReason::Asked, context),
            RecoveryStage::Choosing => {
                if let Some(dialog) = self.dialog {
                    dialog.bring_to_front(context);
                }
            }
            RecoveryStage::Looking => return Err("Rustide is still looking for unsaved work.".to_owned()),
            RecoveryStage::Recovering => return Err("Rustide is still opening the recovered documents.".to_owned()),
        }
        Ok(())
    }

    /// Selects the row `row`, counted from 1.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn select(&mut self, row: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let id = self.copy_in(row)?;
        self.choice.select(id)?;
        context.notify();
        Ok(())
    }

    /// Turns the tick in the row `row` around, counted from 1, and selects it.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row, or why its copy cannot be ticked.
    pub(crate) fn toggle(&mut self, row: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let id = self.copy_in(row)?;
        self.choice.select(id)?;
        self.choice.toggle(id)?;
        context.notify();
        Ok(())
    }

    /// Turns the tick of the solution around.
    ///
    /// # Errors
    ///
    /// Returns that no solution is offered.
    pub(crate) fn toggle_solution(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_choosing()?;
        let solution = self.choice.solution.as_mut().ok_or("No solution is offered.")?;
        solution.is_ticked = !solution.is_ticked;
        context.notify();
        Ok(())
    }

    /// Closes the dialog without deciding anything, so that the next start asks again (RECOVER-044).
    ///
    /// # Errors
    ///
    /// Returns that it is not open.
    pub(crate) fn close(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.end_choosing(RecoveryStage::Resting, context)?;
        drop(self.work.read(context).keeper().ask_left(HeldCopies::release));
        Ok(())
    }

    /// Keeps all copies for some days, without offering them again at a start (RECOVER-043).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    pub(crate) fn decline(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let choice = self.end_choosing(RecoveryStage::Looking, context)?;
        self.keep_for_days(to_decline(choice.rows.copies()), context);
        self.settle(context);
        Ok(())
    }

    /// Opens the documents that are ticked with the texts of their copies, and the solution if it is ticked, beside all documents that are open (RECOVER-042).
    /// Rows without a tick are treated as by [`Self::decline`].
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    pub(crate) fn recover(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let choice = self.end_choosing(RecoveryStage::Recovering, context)?;
        let solution = choice.solution.filter(|solution| solution.is_ticked && !self.has_solution(context));
        let (mut ticked, others): (Vec<OfferedCopy>, Vec<OfferedCopy>) = choice.rows.copies().iter().cloned().partition(|copy| choice.rows.is_ticked(copy.id));
        // The newest is opened last, so that it is the active one then.
        ticked.reverse();
        self.failures = FileSentences::default();
        self.keep_for_days(to_decline(&others), context);
        if let Some(offered) = solution
            && let Err(reason) = open_solution_beside_documents(&self.solution, offered.path.clone(), context)
        {
            self.tell_failure(format!("{} could not be opened: {reason}", offered.path.display()), Some(offered.path), None, context);
        }
        let (documents, work) = (self.documents.clone(), self.work.clone());
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let read = read_copies(&ticked, &work, task_context).await;
                // All are opened at once, so that one whose file is slow holds up no other.
                let opening = service.update(task_context, |_, open_context| {
                    let open = |(copy, result): (OfferedCopy, _)| {
                        let recovering = match result {
                            Ok(read_copy) => recover_document(read_copy, &documents, &work, open_context),
                            Err(reason) => Task::ready(Err(reason)),
                        };
                        open_context.spawn(async move |this: WeakEntity<Self>, end_context: &mut AsyncApp| {
                            let ended = recovering.await;
                            this.update(end_context, |ended_service, ended_context| ended_service.recovered(copy, ended, ended_context))
                        })
                    };
                    ticked.into_iter().zip(read).map(open).collect::<Vec<_>>()
                });
                for recovering in opening.unwrap_or_default() {
                    if recovering.await.is_err() {
                        return;
                    }
                }
                if service.update(task_context, Self::settle).is_err() {
                    tracing::debug!("Rustide ended while it recovered documents");
                }
            })
            .detach();
        Ok(())
    }

    /// Takes in what became of the old copy of `copy`, or why its document could not get its text, which the status bar then says.
    fn recovered(&mut self, copy: OfferedCopy, ended: Result<OldCopy, String>, context: &mut Context<'_, Self>) {
        match ended {
            Ok(OldCopy::Removed) => self.copies.retain(|left| left.id != copy.id),
            Ok(OldCopy::Declined) => self.mark_declined(&[copy.id]),
            Ok(OldCopy::Kept) => {}
            Err(reason) => {
                let message = format!("{} could not be recovered: {}. Its copy is kept.", copy.name(), reason.trim_end_matches('.'));
                self.tell_failure(message, copy.path().map(Path::to_path_buf), copy.destination, context);
            }
        }
        context.notify();
    }

    /// Adds `message` to what the status bar says of what could not be recovered. It names the file at `path`, which leads to `destination`.
    fn tell_failure(&mut self, message: String, path: Option<PathBuf>, destination: Option<PathDestination>, context: &mut Context<'_, Self>) {
        self.failures.add(message, path, destination);
        StatusMessage::set_about_files(context, self.failures.clone());
    }

    /// Keeps the copies `declined` for some days, without offering them again at a start (RECOVER-043).
    fn keep_for_days(&mut self, declined: Vec<LeftCopyId>, context: &Context<'_, Self>) {
        self.mark_declined(&declined);
        drop(self.work.read(context).keeper().ask_left(move |held| declined.into_iter().for_each(|id| held.decline(id))));
    }

    /// Takes in that the user has decided against the copies `declined`.
    fn mark_declined(&mut self, declined: &[LeftCopyId]) {
        for copy in self.copies.iter_mut().filter(|copy| declined.contains(&copy.id)) {
            copy.is_declined = true;
        }
    }

    /// Returns what agents and tests see: the copies that are left behind, and what the user has chosen (RECOVER-061). Whoever reads this is told only of files
    /// that they may use. A copy without a file is only counted for an agent.
    pub(crate) fn state(app: &App) -> Value {
        let Some(service) = Self::main(app) else {
            return json!({ "isOpen": false, "copies": [], "withoutFile": 0, "solution": null, "columns": [], "columnWidths": {} });
        };
        let this = service.read(app);
        let access = FileAccess::now(app);
        let is_open = this.stage == RecoveryStage::Choosing;
        let copies = if is_open { this.choice.rows.copies() } else { &this.copies };
        let may_know = |copy: &OfferedCopy| match copy.path() {
            Some(path) => access.check_told_file(path, copy.destination.as_ref()).is_ok(),
            None => access.is_unrestricted(),
        };
        let rows = copies.iter().zip(1_usize..).filter(|(copy, _)| may_know(copy)).map(|(copy, row)| {
            json!({
                // Gaps between the numbers would tell of copies that are withheld.
                "row": access.is_unrestricted().then_some(row),
                "name": copy.name(),
                "path": copy.path(),
                "time": copy.written_at.and_then(time_text),
                "remark": copy.remark.text(),
                "isTicked": is_open && this.choice.rows.is_ticked(copy.id),
                "isSelected": is_open && this.choice.selection.contains(copy.id),
                "isDeclined": copy.is_declined,
            })
        });
        let solution = this.choice.solution.as_ref().filter(|solution| is_open && access.check_told_file(&solution.path, None).is_ok());
        let list = this.list.upgrade().filter(|_| is_open);
        let (columns, widths) = list.map_or_else(|| (json!([]), json!({})), |list| (list.read(app).columns_state(), list.read(app).column_widths_state(app)));
        json!({
            "isOpen": is_open,
            "copies": rows.collect::<Vec<_>>(),
            "withoutFile": copies.iter().filter(|copy| copy.path().is_none()).count(),
            "solution": solution.map(|solution| json!({ "path": solution.path, "isTicked": solution.is_ticked })),
            "columns": columns,
            "columnWidths": widths,
        })
    }

    /// Looks again when the main window has become active and another Rustide seemed to run, which can be one that had just crashed (RECOVER-022).
    fn window_activated(&mut self, context: &mut Context<'_, Self>) {
        let is_main = context.active_window().is_some_and(|window| Some(window) == ModalDialog::main_window(context));
        let is_time = self.looks_again_from.is_some_and(|from| from <= context.background_executor().now());
        if is_main && is_time {
            self.look(LookReason::Started, context);
        }
    }

    /// Looks for copies that were left behind, unless that goes on already or the user is choosing.
    fn look(&mut self, reason: LookReason, context: &mut Context<'_, Self>) {
        if self.stage != RecoveryStage::Resting {
            return;
        }
        self.stage = RecoveryStage::Looking;
        self.looks_again_from = None;
        let settings_loaded = SettingsRegistry::loaded(context);
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                settings_loaded.await;
                let looking = service.update(task_context, |this, look_context| (this.work.clone(), SettingsRegistry::get(look_context, &DAYS_KEPT).get()));
                let Ok((work, days)) = looking else { return };
                let found = find_copies(days, &work, task_context).await;
                if service.update(task_context, |this, found_context| this.found(found, reason, found_context)).is_err() {
                    tracing::debug!("Rustide ended while it looked for unsaved work");
                }
            })
            .detach();
    }

    /// Offers what was `found`, or says in the status bar what cannot be offered (RECOVER-041).
    fn found(&mut self, found: Result<Result<FoundCopies, RecoveryError>, Canceled>, reason: LookReason, context: &mut Context<'_, Self>) {
        self.stage = RecoveryStage::Resting;
        let found = match found {
            Ok(Ok(found)) => found,
            Ok(Err(error)) => {
                tracing::warn!(%error, "nobody can tell whether there is unsaved work from before a crash");
                if reason == LookReason::Asked {
                    StatusMessage::set(context, format!("Rustide could not look for unsaved work: {error}"));
                }
                return;
            }
            Err(Canceled) => return,
        };
        self.looks_again_from = found.is_another_running.then(|| context.background_executor().now() + TIME_BETWEEN_LOOKS);
        self.copies.clone_from(&found.copies);
        context.notify();
        let is_wanted = |copy: &OfferedCopy| reason == LookReason::Asked || !(copy.is_declined || self.offered.contains(&copy.mark));
        let offered: Vec<OfferedCopy> = found.copies.into_iter().filter(is_wanted).collect();
        self.offered.extend(offered.iter().map(|copy| copy.mark.clone()));
        if exit_progress(context) == ExitProgress::Running && offered.iter().any(OfferedCopy::can_be_recovered) {
            self.choice = RecoveryChoice::new(offered, self.has_solution(context));
            self.stage = RecoveryStage::Choosing;
            match RecoveryDialog::open(&context.entity(), context) {
                Ok(dialog) => self.dialog = dialog,
                Err(error) => tracing::warn!(%error, "the dialog that offers unsaved work cannot open now"),
            }
            return;
        }
        drop(self.work.read(context).keeper().ask_left(HeldCopies::release));
        if !offered.is_empty() {
            StatusMessage::set(context, unusable_message(offered.len()));
        } else if reason == LookReason::Asked {
            StatusMessage::set(context, "There is no unsaved work to recover.".to_owned());
        }
    }

    /// Returns whether a solution is open or being opened.
    fn has_solution(&self, app: &App) -> bool {
        let solution = self.solution.read(app);
        solution.session().is_some() || solution.is_loading()
    }

    /// Checks that the dialog is open.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    fn check_choosing(&self) -> Result<(), String> {
        if self.stage == RecoveryStage::Choosing { Ok(()) } else { Err(NOT_OPEN.to_owned()) }
    }

    /// Returns the copy in the row `row` of the open dialog, counted from 1.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn copy_in(&self, row: usize) -> Result<LeftCopyId, String> {
        self.check_choosing()?;
        row.checked_sub(1).and_then(|position| self.choice.rows.key_at(position)).ok_or_else(|| format!("There is no row {row}."))
    }

    /// Closes the dialog, goes on in the stage `next`, and returns what the user has chosen.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    fn end_choosing(&mut self, next: RecoveryStage, context: &mut Context<'_, Self>) -> Result<RecoveryChoice, String> {
        self.check_choosing()?;
        self.stage = next;
        if let Some(dialog) = self.dialog.take() {
            dialog.close(context);
        }
        context.notify();
        Ok(mem::replace(&mut self.choice, RecoveryChoice::new(Vec::new(), true)))
    }

    /// Takes in which copies are left, and lets others have them.
    fn settle(&mut self, context: &mut Context<'_, Self>) {
        let work = self.work.clone();
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let left = list_copies(&work, task_context).await;
                let taken = service.update(task_context, |this, left_context| {
                    drop(this.work.read(left_context).keeper().ask_left(HeldCopies::release));
                    if let Ok(copies) = left {
                        this.copies = copies;
                    }
                    this.stage = RecoveryStage::Resting;
                    left_context.notify();
                });
                if taken.is_err() {
                    tracing::debug!("Rustide ended before it knew which copies are left");
                }
            })
            .detach();
    }
}

/// Returns which of `copies` the user decides against by not recovering them. One of a newer Rustide is left for that one (RECOVER-031), and one that cannot be
/// read now is looked at again (RECOVER-032). The days of one that was declined before go on.
fn to_decline(copies: &[OfferedCopy]) -> Vec<LeftCopyId> {
    let counts = |copy: &&OfferedCopy| !copy.is_declined && !matches!(copy.remark, CopyRemark::Newer | CopyRemark::UnreadableCopy);
    copies.iter().filter(counts).map(|copy| copy.id).collect()
}

/// Returns `time` as state shows it.
fn time_text(time: SystemTime) -> Option<String> {
    Timestamp::try_from(time).ok().map(|timestamp| timestamp.to_string())
}

/// Returns what the status bar says about `count` copies of which none can be recovered.
fn unusable_message(count: usize) -> String {
    match count {
        1 => "Rustide did not end normally, and the one copy of unsaved changes cannot be used.".to_owned(),
        _ => format!("Rustide did not end normally, and none of the {count} copies of unsaved changes can be used."),
    }
}
