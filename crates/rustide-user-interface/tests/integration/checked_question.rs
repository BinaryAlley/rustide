//! [`CheckedQuestion`]: a question whose feature can refuse an answer before the question closes (QUESTION-070), and what the feature was told.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, Question, QuestionError, QuestionId, QuestionService};

use crate::asked_questions::answer_arguments;

/// Why the features of these tests refuse an answer.
pub(crate) const REASON: &str = "The file \"notes.txt\" is outside the folders that this agent may use.";

/// Answers with the one on whose behalf the feature was called, in order.
type Calls = Rc<RefCell<Vec<(&'static str, CommandOrigin)>>>;

/// A question that was asked with a check, and every call its feature got.
#[derive(Debug)]
pub(crate) struct CheckedQuestion {
    /// The question's number.
    pub(crate) id: QuestionId,
    /// The answers that the feature was asked about.
    checks: Calls,
    /// The answers that the feature got.
    answers: Calls,
}

impl CheckedQuestion {
    /// Asks `question` as a feature does whose check is `check`.
    ///
    /// # Errors
    ///
    /// Returns why the question is not asked.
    pub(crate) fn ask(
        context: &TestAppContext,
        question: Question,
        check: impl Fn(&'static str, &mut App) -> Result<(), String> + 'static,
    ) -> Result<Self, QuestionError> {
        let (checks, answers) = (Calls::default(), Calls::default());
        let (seen_checks, seen_answers) = (Rc::clone(&checks), Rc::clone(&answers));
        let recorded_check = move |answer: &'static str, app: &mut App| {
            seen_checks.borrow_mut().push((answer, CommandDispatcher::origin(app)));
            check(answer, app)
        };
        let answered = move |answer: &'static str, app: &mut App| seen_answers.borrow_mut().push((answer, CommandDispatcher::origin(app)));
        let id = context.update(|app| QuestionService::ask_with_check(app, question, recorded_check, answered))?;
        Ok(Self { id, checks, answers })
    }

    /// Returns the answers that the feature was asked about so far, each with the one on whose behalf it was asked.
    pub(crate) fn checks(&self) -> Vec<(&'static str, CommandOrigin)> {
        self.checks.borrow().clone()
    }

    /// Returns the answers that the feature got so far, each with the one on whose behalf it got them.
    pub(crate) fn answers(&self) -> Vec<(&'static str, CommandOrigin)> {
        self.answers.borrow().clone()
    }

    /// Lets `origin` give `answer` to the question, as an agent's connection and the dialog's buttons do.
    pub(crate) fn give(&self, context: &TestAppContext, origin: CommandOrigin, answer: &str) -> CommandOutcome {
        let arguments = answer_arguments(&self.id.to_string(), answer);
        let outcome =
            context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(ANSWER_QUESTION, &arguments, origin_app)));
        context.run_until_parked();
        outcome
    }
}

/// Refuses every answer that would be carried out on behalf of an agent.
///
/// # Errors
///
/// Returns [`REASON`] for an agent.
pub(crate) fn refuse_agents(_: &'static str, app: &mut App) -> Result<(), String> {
    match CommandDispatcher::origin(app) {
        CommandOrigin::Agent(_) => Err(REASON.to_owned()),
        CommandOrigin::User | CommandOrigin::Rustide => Ok(()),
    }
}

/// Refuses every answer.
///
/// # Errors
///
/// Always returns [`REASON`].
pub(crate) fn refuse_all(_: &'static str, _: &mut App) -> Result<(), String> {
    Err(REASON.to_owned())
}

/// Returns the outcome of an answer that was refused for [`REASON`].
pub(crate) fn refused() -> CommandOutcome {
    CommandOutcome::Failed { message: REASON.to_owned() }
}
