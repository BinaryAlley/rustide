//! Staging, unstaging and undoing single differences of the active comparison (COMPARE-080 to COMPARE-086, COMPARE-103).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, Context, Entity, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, PermissionNeed};
use rustide_editor_view::{AGENT_OPERATION_NOTE, ChosenDifference, ComparisonDocument, DIFFERENCE_ARGUMENTS, DifferenceAction, FileAction, active_comparison};
use rustide_text::{ComparedSide, LineIndex};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, DISCARD_UNSAVED_WORK, FileAccess, QuestionService, StatusMessage, SystemEncoding};

use crate::{
    GitService, IndexPart,
    agent_paths::{follow_after_answer, follow_as_operation},
    changes_commands::{STAGE, UNDO_CHANGES, UNSTAGE},
    changes_questions::{UNDO_ANSWER, undo_difference_question},
    compare_commands::OpenComparison,
    git_service::set_check,
    index_comparison::FollowedComparison,
    operation_command::OperationCommand,
    repository_snapshot::document_path_in,
};

/// Puts the left lines of a difference in the place of the right ones.
const UNDO_DIFFERENCE: CommandId = CommandId::new("git.undo-difference");

/// What the step in the history of the document is called.
const UNDO_STEP: &str = "Undo Change";

/// Which versions a comparison has whose differences can be staged, unstaged or undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComparedStages {
    /// The last commit or the staged version, with the file.
    WithFile,
    /// The last commit with the staged version.
    CommitWithStaged,
}

impl ComparedStages {
    /// Returns what the upper line of the comparison offers for the whole file (COMPARE-020).
    fn file_actions(self) -> Vec<FileAction> {
        match self {
            Self::WithFile => vec![
                FileAction { command: STAGE, text: "Stage All", icon: "stage", tooltip: "Stage All Changes of This File" },
                FileAction { command: UNDO_CHANGES, text: "Undo All", icon: "undo", tooltip: "Undo All Changes of This File" },
            ],
            Self::CommitWithStaged => {
                vec![FileAction { command: UNSTAGE, text: "Unstage All", icon: "unstage", tooltip: "Unstage All Changes of This File" }]
            }
        }
    }
}

/// Something that is done with a difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DifferenceDeed {
    /// It is staged.
    Stage,
    /// It is unstaged.
    Unstage,
    /// It is undone in the document.
    Undo,
}

impl DifferenceDeed {
    /// Returns what `command` does, or `None` when that acts on something else.
    const fn of(command: OperationCommand) -> Option<Self> {
        if matches!(command, OperationCommand::StageDifference) {
            Some(Self::Stage)
        } else if matches!(command, OperationCommand::UnstageDifference) {
            Some(Self::Unstage)
        } else {
            None
        }
    }

    /// Returns whether it can be done in a comparison of `stages`, which has a document at its right when `has_document` is set.
    const fn is_for(self, stages: ComparedStages, has_document: bool) -> bool {
        match self {
            Self::Stage => matches!(stages, ComparedStages::WithFile),
            Self::Unstage => matches!(stages, ComparedStages::CommitWithStaged),
            Self::Undo => matches!(stages, ComparedStages::WithFile) && has_document,
        }
    }

    /// Returns what a message calls it.
    const fn done(self) -> &'static str {
        match self {
            Self::Stage => "staged",
            Self::Unstage => "unstaged",
            Self::Undo => "undone",
        }
    }

    /// Returns it as a comparison shows it.
    fn action(self) -> DifferenceAction {
        let (command, verb, icon, tooltip) = match self {
            Self::Stage => (OperationCommand::StageDifference.command().id, "Stage", "stage", "Put This into the Next Commit"),
            Self::Unstage => (OperationCommand::UnstageDifference.command().id, "Unstage", "unstage", "Take This out of the Next Commit"),
            Self::Undo => (UNDO_DIFFERENCE, "Undo", "undo", "Bring the Left Text Back"),
        };
        DifferenceAction { command, verb, icon, tooltip }
    }

    /// Returns why it cannot be done in a comparison of something else.
    const fn refusal(self) -> &'static str {
        match self {
            Self::Stage => "Nothing of the active comparison can be staged.",
            Self::Unstage => "The active comparison is not one of staged changes.",
            Self::Undo => "Nothing of the active comparison can be undone.",
        }
    }
}

impl GitService {
    /// Checks that `command` can act on the active comparison, when it is one that acts on a difference. An agent that may not read the comparison is told so
    /// before anything else (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_difference_command(&self, command: OperationCommand, app: &App) -> Result<(), String> {
        DifferenceDeed::of(command).map_or(Ok(()), |deed| self.check_deed(deed, app).map(drop))
    }

    /// Returns the lines that `command` stages or unstages with `arguments`, as the active comparison shows them now, or `None` for a command that acts on
    /// something else. Why there are none is said to a person in the message bar.
    ///
    /// # Errors
    ///
    /// Returns why there is nothing to act on.
    pub(crate) fn chosen_part(
        &mut self,
        command: OperationCommand,
        arguments: &CommandArguments,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<Arc<IndexPart>>, String> {
        let Some(deed) = DifferenceDeed::of(command) else { return Ok(None) };
        let found = self.part_for(deed, arguments, context);
        let (view, line, part) = self.tell_person(found, context)?;
        if self.followed_comparisons.iter().any(|known| known.is_in(&view.downgrade()) && known.loses_what_is_staged()) {
            view.update(context, |shown, view_context| shown.leave_difference(line, view_context));
        }
        Ok(Some(Arc::new(part)))
    }

    /// Returns the lines that `deed` moves in or out of the index with `arguments`, after the comparison that they are in and the line of its right text at
    /// which they begin.
    fn part_for(&self, deed: DifferenceDeed, arguments: &CommandArguments, app: &App) -> Result<(Entity<ComparisonDocument>, LineIndex, IndexPart), String> {
        let view = self.check_deed(deed, app)?;
        let shown = view.read(app);
        let chosen = shown.chosen_difference(arguments, deed.done(), app)?;
        let snapshot = self.state().usable_snapshot()?;
        let no_file = || "This is not a file of the repository.".to_owned();
        let path = document_path_in(&snapshot.top_folder, shown.document().read(app).file_path()).ok_or_else(no_file)?;
        let committed_path = document_path_in(&snapshot.top_folder, shown.earlier_path()).ok_or_else(no_file)?;
        let into = if deed == DifferenceDeed::Stage { ComparedSide::Left } else { ComparedSide::Right };
        let part = IndexPart::new((path, committed_path), &chosen.comparison, (chosen.index, &chosen.part), into, SystemEncoding::detection(app));
        let part = part.ok_or_else(|| "The texts are not compared yet.".to_owned())?;
        Ok((view, chosen.part.right_lines.start, part))
    }

    /// Returns the active comparison when `deed` can be done in it and it has a difference.
    fn check_deed(&self, deed: DifferenceDeed, app: &App) -> Result<Entity<ComparisonDocument>, String> {
        let view = active_comparison(app)?;
        self.check_deed_in(&view, deed, app)?;
        Ok(view)
    }

    /// Checks that `deed` can be done in the comparison `view` and that it has a difference.
    fn check_deed_in(&self, view: &Entity<ComparisonDocument>, deed: DifferenceDeed, app: &App) -> Result<(), String> {
        let shown = view.read(app);
        shown.check_open_to_asker(app)?;
        let stages = self.compared_stages(&view.downgrade());
        if !stages.is_some_and(|compared| deed.is_for(compared, shown.has_document())) {
            return Err(deed.refusal().to_owned());
        }
        if !shown.has_differences(app) {
            return Err("The active comparison has no differences.".to_owned());
        }
        if deed != DifferenceDeed::Undo && !self.repository_of(&view.downgrade()).is_some_and(|top_folder| self.shows_repository(top_folder)) {
            return Err("The file is in another repository than the one that is shown.".to_owned());
        }
        Ok(())
    }

    /// Asks whether the difference that `arguments` name in the active comparison is undone in the document at its right (COMPARE-082, COMPARE-108). For an
    /// agent it is looked up first where the paths of both versions lead (COMPARE-104, COMPARE-105), so it gets the number of an operation, which ends once the
    /// question is open; a person is asked at once.
    fn undo_difference(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let asked = self.check_deed(DifferenceDeed::Undo, context).and_then(|view| {
            let chosen = view.read(context).chosen_difference(arguments, DifferenceDeed::Undo.done(), context)?;
            let access = FileAccess::now(context);
            if access.is_unrestricted() {
                return self.ask_to_undo(&view, chosen, context).map(|()| None);
            }
            let (paths, view) = (compared_paths(&view, context), view.downgrade());
            Ok(Some(follow_as_operation(paths, access, context, move |this, _, checked, update_context| {
                checked?;
                let shown = this.check_still_undoable(&view, &chosen, update_context)?;
                this.ask_to_undo(&shown, chosen, update_context)
            })))
        });
        self.tell_person(asked, context)
    }

    /// Asks whether `chosen` is undone in the comparison `view`, on behalf of whoever this runs for (COMPARE-108).
    fn ask_to_undo(&mut self, view: &Entity<ComparisonDocument>, chosen: ChosenDifference, context: &mut Context<'_, Self>) -> Result<(), String> {
        let file = view.read(context).document().read(context).file_path().to_path_buf();
        let question = undo_difference_question(&file, chosen.name_of_lines().as_deref(), CommandDispatcher::origin(context));
        let (service, checked_view, asked_view) = (context.weak_entity(), view.downgrade(), view.downgrade());
        // An agent that may not use both files does not decide about them. A comparison that was closed has nothing to refuse.
        let check =
            move |_: &'static str, check_app: &mut App| checked_view.upgrade().map_or(Ok(()), |shown| shown.read(check_app).check_open_to_asker(check_app));
        let answered = move |answer: &'static str, answer_app: &mut App| {
            let followed = service.update(answer_app, |this, update_context| this.follow_undo_answer(asked_view, chosen, answer, update_context));
            if followed.is_err() {
                tracing::debug!("a question about a difference was answered after the Git service was gone");
            }
        };
        self.question = Some(QuestionService::ask_with_check(context, question, check, answered).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Undoes `chosen` in the comparison `view` when `answer` says so. For an agent it is looked up anew where the paths lead, since time has passed.
    fn follow_undo_answer(&mut self, view: WeakEntity<ComparisonDocument>, chosen: ChosenDifference, answer: &str, context: &mut Context<'_, Self>) {
        self.question = None;
        if answer != UNDO_ANSWER {
            return;
        }
        let access = FileAccess::now(context);
        if !access.is_unrestricted()
            && let Some(shown) = view.upgrade()
        {
            follow_after_answer(compared_paths(&shown, context), access, context, move |this, checked, update_context| {
                checked?;
                this.undo_now(&view, &chosen, update_context)
            });
            return;
        }
        if let Err(problem) = self.undo_now(&view, &chosen, context) {
            if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
                StatusMessage::set(context, problem);
            } else {
                self.show_information(problem, context);
            }
        }
    }

    /// Undoes `chosen` in the comparison `view`, when that can still be done.
    fn undo_now(&self, view: &WeakEntity<ComparisonDocument>, chosen: &ChosenDifference, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.check_still_undoable(view, chosen, context)?;
        shown.update(context, |comparison, view_context| comparison.take_left_lines(chosen, UNDO_STEP, view_context))
    }

    /// Returns the comparison `view` when `chosen` can still be undone in it. Everything may be different from when somebody ran the command: the permission of
    /// an agent, the comparison and its texts (COMPARE-086, MCPOPTIONS-041).
    fn check_still_undoable(&self, view: &WeakEntity<ComparisonDocument>, chosen: &ChosenDifference, app: &App) -> Result<Entity<ComparisonDocument>, String> {
        AgentPermissions::check_going_on(app, &[&DISCARD_UNSAVED_WORK])?;
        let view = view.upgrade().ok_or_else(|| "The comparison was closed meanwhile. Nothing was undone.".to_owned())?;
        let shown = view.read(app);
        shown.check_open_to_asker(app)?;
        shown.check_unchanged(&chosen.comparison, DifferenceDeed::Undo.done(), app)?;
        self.check_deed_in(&view, DifferenceDeed::Undo, app)?;
        Ok(view)
    }

    /// Returns `outcome`, and says its problem in the message bar when a person has run the command.
    fn tell_person<Found>(&mut self, outcome: Result<Found, String>, context: &mut Context<'_, Self>) -> Result<Found, String> {
        outcome.inspect_err(|problem| {
            if !matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
                self.show_information(problem.clone(), context);
            }
        })
    }

    /// Lets the comparison `view`, which has just been followed, offer what can be done with its differences and with the whole file.
    pub(crate) fn offer_difference_actions(&self, view: &WeakEntity<ComparisonDocument>, context: &mut Context<'_, Self>) {
        let stages = self.compared_stages(view);
        let is_shown = self.repository_of(view).is_some_and(|top_folder| self.shows_repository(top_folder));
        let offered = view.update(context, |shown, view_context| {
            let has_document = shown.has_document();
            let deeds = [DifferenceDeed::Stage, DifferenceDeed::Unstage, DifferenceDeed::Undo].into_iter();
            let possible = deeds.filter(|deed| stages.is_some_and(|compared| deed.is_for(compared, has_document)));
            shown.offer_actions(possible.map(DifferenceDeed::action).collect(), view_context);
            shown.offer_file_actions(stages.map_or_default(ComparedStages::file_actions), is_shown, view_context);
        });
        if let Err(error) = offered {
            tracing::debug!(%error, "a comparison was closed before its differences could be staged");
        }
    }

    /// Lets every followed comparison offer anew what can be done, because another repository is shown now, or none (GITBASE-104).
    pub(crate) fn offer_actions_again(&self, context: &mut Context<'_, Self>) {
        let of_last_commit = self.open_comparisons.iter().map(OpenComparison::view);
        for view in of_last_commit.chain(self.followed_comparisons.iter().map(FollowedComparison::view)) {
            self.offer_difference_actions(view, context);
        }
    }

    /// Returns the top folder of the repository that the comparison `view` belongs to, when its versions are followed (GITBASE-104).
    fn repository_of(&self, view: &WeakEntity<ComparisonDocument>) -> Option<&Path> {
        let of_last_commit = self.open_comparisons.iter().find(|known| known.is_in(view)).map(|known| known.top_folder.as_path());
        of_last_commit.or_else(|| self.followed_comparisons.iter().find(|known| known.is_in(view)).map(FollowedComparison::top_folder))
    }

    /// Returns whether `view` compares the last commit or the staged version with the file.
    pub(crate) fn compares_with_file(&self, view: &WeakEntity<ComparisonDocument>) -> bool {
        self.compared_stages(view) == Some(ComparedStages::WithFile)
    }

    /// Returns which versions `view` compares, or `None` when nothing can be staged in it.
    fn compared_stages(&self, view: &WeakEntity<ComparisonDocument>) -> Option<ComparedStages> {
        if self.open_comparisons.iter().any(|known| known.is_in(view)) {
            return Some(ComparedStages::WithFile);
        }
        self.followed_comparisons.iter().find(|known| known.is_in(view))?.stages()
    }
}

/// Returns the paths of both versions that the comparison `view` shows.
fn compared_paths(view: &Entity<ComparisonDocument>, app: &App) -> Vec<PathBuf> {
    let shown = view.read(app);
    vec![shown.earlier_path().to_path_buf(), shown.document().read(app).file_path().to_path_buf()]
}

/// Registers the command that undoes a difference in the document, after a question. Those that stage and unstage one are operations of Git.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_undo_difference(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let command = Command::new(UNDO_DIFFERENCE, UNDO_STEP)
        .with_icon("undo")
        .with_parameters(DIFFERENCE_ARGUMENTS)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]))
        .with_result_note(AGENT_OPERATION_NOTE);
    let undoing_service = service.downgrade();
    let undo = move |arguments: &CommandArguments, run_app: &mut App| {
        let running = undoing_service.upgrade().ok_or("The Git service has ended.")?;
        running.update(run_app, |this, context| this.undo_difference(arguments, context))
    };
    CommandDispatcher::register_maybe_starting(app, command, Rc::new(undo))?;
    set_check(app, UNDO_DIFFERENCE, service, |git, check_app| git.check_deed(DifferenceDeed::Undo, check_app).map(drop));
    Ok(())
}
