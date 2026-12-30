//! Undoing changes in an open document after a question (COMPARE-108): a difference of a comparison, some lines of it, or what has changed in the selected
//! lines of a document (GITLINK-046).

use std::{path::PathBuf, rc::Rc};

use gpui::{App, Context, WeakEntity};
use rustide_commands::CommandOrigin;
use rustide_editor_view::{ChosenDifference, ComparisonDocument};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, DISCARD_UNSAVED_WORK, FileAccess, QuestionService, StatusMessage};

use crate::{
    GitService,
    agent_paths::follow_after_answer,
    changes_questions::{UNDO_ANSWER, UndoneLines, undo_difference_question},
    difference_commands::UNDO_STEP,
    range_commands::ComparedRange,
};

/// A change that is undone in an open document once somebody has said so. It does not keep the document open.
#[derive(Clone)]
pub(crate) enum UndoableChange {
    /// A difference of a comparison, or lines of it.
    Difference {
        /// The comparison, which has the document at its right.
        view: WeakEntity<ComparisonDocument>,
        /// The lines.
        chosen: ChosenDifference,
    },
    /// What has changed in the selected lines of a document since the last commit.
    SelectedLines(Rc<ComparedRange>),
}

impl UndoableChange {
    /// Returns what the question calls the lines.
    fn undone_lines(&self) -> UndoneLines {
        match self {
            Self::Difference { chosen, .. } => UndoneLines::of(chosen),
            Self::SelectedLines(range) => range.undone_lines(),
        }
    }

    /// Returns the path of the earlier version and that of the document, or `None` when the comparison or the document was closed.
    fn paths(&self, app: &App) -> Option<[PathBuf; 2]> {
        match self {
            Self::Difference { view, .. } => {
                let shown = view.upgrade()?;
                let comparison = shown.read(app);
                Some([comparison.earlier_path().to_path_buf(), comparison.document().read(app).file_path().to_path_buf()])
            }
            Self::SelectedLines(range) => {
                let [_, committed_path] = range.wanted.paths();
                Some([committed_path.to_path_buf(), range.text.upgrade()?.file(app)])
            }
        }
    }

    /// Checks that whoever asks right now may use both files. What was closed has nothing to refuse.
    fn check_open_to_asker(&self, app: &App) -> Result<(), String> {
        match self {
            Self::Difference { view, .. } => view.upgrade().map_or(Ok(()), |shown| shown.read(app).check_open_to_asker(app)),
            Self::SelectedLines(range) => range.text.upgrade().map_or(Ok(()), |text| text.check_open_to_asker(app)),
        }
    }
}

impl GitService {
    /// Asks whether `change` is undone, on behalf of whoever this runs for (COMPARE-108).
    ///
    /// # Errors
    ///
    /// Returns why nobody was asked: another question is open, or what would change was closed.
    pub(crate) fn ask_to_undo(&mut self, change: UndoableChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let asked_by = CommandDispatcher::origin(context);
        self.ask_to_undo_for(asked_by, change, context)
    }

    /// Asks whether `change` is undone, on behalf of `asked_by`.
    fn ask_to_undo_for(&mut self, asked_by: CommandOrigin, change: UndoableChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let [_, file] = change.paths(context).ok_or_else(|| "The document was closed meanwhile. Nothing was undone.".to_owned())?;
        let question = undo_difference_question(&file, &change.undone_lines(), asked_by);
        let (service, checked_change) = (context.weak_entity(), change.clone());
        // An agent that may not use both files does not decide about them.
        let check = move |_: &'static str, check_app: &mut App| checked_change.check_open_to_asker(check_app);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            let followed = service.update(answer_app, |this, update_context| this.follow_undo_answer(asked_by, change, answer, update_context));
            if followed.is_err() {
                tracing::debug!("a question about a change was answered after the Git service was gone");
            }
        };
        self.question = Some(QuestionService::ask_with_check(context, question, check, answered).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Undoes `change`, about which `asked_by` had the question asked, when `answer` says so. For an agent it is looked up anew where the paths lead, since
    /// time has passed.
    fn follow_undo_answer(&mut self, asked_by: CommandOrigin, change: UndoableChange, answer: &str, context: &mut Context<'_, Self>) {
        self.question = None;
        if answer != UNDO_ANSWER {
            return;
        }
        let access = FileAccess::now(context);
        if !access.is_unrestricted()
            && let Some(paths) = change.paths(context)
        {
            follow_after_answer(paths.to_vec(), access, context, move |this, checked, update_context| {
                this.undo_or_ask_again(asked_by, change, checked, update_context)
            });
            return;
        }
        if let Err(problem) = self.undo_or_ask_again(asked_by, change, Ok(()), context) {
            if matches!(CommandDispatcher::origin(context), CommandOrigin::Agent(_)) {
                StatusMessage::set(context, problem);
            } else {
                self.show_information(problem, context);
            }
        }
    }

    /// Undoes `change` for whoever answered. `checked` says whether the paths lead where an agent may use them. When an agent is refused, the question opens
    /// again for the person, whoever ran the command (GITBASE-085), unless what it is about has changed meanwhile.
    fn undo_or_ask_again(
        &mut self,
        asked_by: CommandOrigin,
        change: UndoableChange,
        checked: Result<(), String>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let allowed = checked.and_then(|()| AgentPermissions::check_going_on(context, &[&DISCARD_UNSAVED_WORK]));
        let Err(refusal) = allowed.and_then(|()| change.check_open_to_asker(context)) else { return self.undo_now(&change, context) };
        if self.check_undoable_change(&change, context).is_ok()
            && let Err(problem) = self.ask_to_undo_for(asked_by, change, context)
        {
            tracing::debug!(%problem, "a question could not be asked again after an agent's answer to it was refused");
        }
        Err(refusal)
    }

    /// Checks that nothing that `change` is about has changed since the question was asked.
    fn check_undoable_change(&self, change: &UndoableChange, app: &App) -> Result<(), String> {
        match change {
            UndoableChange::Difference { view, chosen } => Self::check_unchanged_difference(view, chosen, app).map(drop),
            UndoableChange::SelectedLines(range) => self.check_unchanged_range(range, app).map(drop),
        }
    }

    /// Undoes `change`, when that can still be done.
    fn undo_now(&self, change: &UndoableChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        match change {
            UndoableChange::Difference { view, chosen } => {
                let shown = self.check_still_undoable(view, chosen, context)?;
                shown.update(context, |comparison, view_context| comparison.take_left_lines(chosen, UNDO_STEP, view_context))
            }
            UndoableChange::SelectedLines(range) => self.revert_range(range, context),
        }
    }
}
