//! Closing the solution and exiting during a debugging session: the question whether to stop debugging, and what follows its answers (DEBUGRUN-028).

use gpui::{App, Entity};
use rustide_commands::{CommandError, CommandId};

use crate::{
    CommandDispatcher, DebugService, DocumentWell, EXIT_RUSTIDE, OPEN_SOLUTIONS, Question, QuestionAnswer, QuestionKind, QuestionService, RUN_PROGRAMS,
    SolutionService, StatusMessage,
    closing_solution::close_solution_or_ask,
    saving_before_closing::{check_can_exit, exit_or_ask},
};

/// The answer that ends the debugging session with its program, and goes on. For an agent that is what Stop Debugging is (DEBUGRUN-078).
const STOP: QuestionAnswer = QuestionAnswer { id: "stop", permissions: &[&RUN_PROGRAMS], is_default: true, is_way_out: false };

/// The answer that leaves everything as it is.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether debugging is stopped before the solution closes. What goes on from here closes it, so for an agent that counts too (DEBUGRUN-028, RECENTSLN-012).
const STOP_BEFORE_CLOSING: QuestionKind = QuestionKind {
    id: "debug.stop-before-closing",
    description: "Whether the debugging session is ended, and its program with it, before the solution closes.",
    answers: &[QuestionAnswer { permissions: &[&RUN_PROGRAMS, &OPEN_SOLUTIONS], ..STOP }, CANCEL],
    user_only: None,
};

/// Whether debugging is stopped before Rustide exits. What goes on from here exits, so for an agent that counts too (QUESTION-062, EXITING-020).
const STOP_BEFORE_EXIT: QuestionKind = QuestionKind {
    id: "debug.stop-before-exit",
    description: "Whether the debugging session is ended, and its program with it, before Rustide exits.",
    answers: &[QuestionAnswer { permissions: &[&RUN_PROGRAMS, &EXIT_RUSTIDE], ..STOP }, CANCEL],
    user_only: None,
};

/// What the user or an agent wants to close during a debugging session.
#[derive(Debug, Clone)]
enum Closing {
    /// The solution.
    Solution(Entity<SolutionService>),
    /// Rustide, with its open documents.
    Rustide(Entity<DocumentWell>),
}

/// Registers the questions about a debugging session that is in the way of closing.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_stopping_questions(app: &mut App) -> Result<(), CommandError> {
    [STOP_BEFORE_CLOSING, STOP_BEFORE_EXIT]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Closes the solution as [`close_solution_or_ask`] does while there is no debugging session; during one it asks first whether to stop debugging
/// (DEBUGRUN-028).
///
/// # Errors
///
/// Returns why nothing happened: a question is open, or the origin may not open one.
pub(crate) fn close_solution_or_ask_to_stop(solution: &Entity<SolutionService>, app: &mut App) -> Result<(), String> {
    Closing::Solution(solution.clone()).go_on_or_ask(app)
}

/// Exits Rustide as [`exit_or_ask`] does while there is no debugging session; during one it asks first whether to stop debugging. File > Exit and closing
/// the main window both come here (DEBUGRUN-028).
///
/// # Errors
///
/// Returns why nothing happened: a question or the options window is open.
pub(crate) fn exit_or_ask_to_stop(documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    Closing::Rustide(documents.clone()).go_on_or_ask(app)
}

impl Closing {
    /// Goes on with what was asked for, as without a debugging session. That may ask about unsaved changes next (EDITOR-121).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened.
    fn go_on(&self, app: &mut App) -> Result<(), String> {
        match self {
            Self::Solution(solution) => close_solution_or_ask(solution, app),
            Self::Rustide(documents) => exit_or_ask(documents, app),
        }
    }

    /// Goes on at once while there is no debugging session, which includes the time in which a debugger is still being started; during a session it asks
    /// whether to stop debugging, and does nothing yet.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened, or why it could not ask.
    fn go_on_or_ask(self, app: &mut App) -> Result<(), String> {
        let (debugged, ends) = match DebugService::debugged_names(app).as_slice() {
            [] => return self.go_on(app),
            [program] => (format!("{program} is being debugged"), "the program"),
            programs => (format!("{} are being debugged", programs.join(", ")), "the programs"),
        };
        let (kind, text) = match &self {
            Self::Solution(_) => {
                QuestionService::check_can_ask(app).map_err(|error| error.to_string())?;
                (STOP_BEFORE_CLOSING, format!("{debugged}. Closing the solution ends the debugging session and {ends}."))
            }
            Self::Rustide(_) => {
                check_can_exit(app)?;
                (STOP_BEFORE_EXIT, format!("{debugged}. Exiting ends the debugging session and {ends}."))
            }
        };
        let question = Question {
            kind: kind.id,
            origin: CommandDispatcher::origin(app),
            title: "Rustide".into(),
            text: text.into(),
            items: Vec::new(),
            note: None,
            labels: vec![(STOP.id, "Stop Debugging".into()), (CANCEL.id, "Cancel".into())],
        };
        QuestionService::ask(app, question, move |answer, answer_app| {
            if answer == STOP.id {
                self.stop_and_go_on(answer_app);
            }
        })
        .map(drop)
        .map_err(|error| error.to_string())
    }

    /// Ends the debugging session with its debugger and its program, as Stop Debugging does (DEBUGRUN-022), and then goes on with what was asked for. Here
    /// no command is there to say why that could not go on, so the status bar says it.
    fn stop_and_go_on(&self, app: &mut App) {
        if let Some(debugging) = DebugService::existing(app) {
            debugging.update(app, DebugService::end_everything);
        }
        if let Err(message) = self.go_on(app) {
            StatusMessage::set(app, message);
        }
    }
}
