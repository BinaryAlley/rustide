//! The command that answers the open question, and the state that shows it (QUESTION-060, QUESTION-061).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{AgentPermissions, CommandDispatcher, CommandHandler, QuestionService, StateRegistry, comparison_commands::register_comparison_commands};

/// Answers the open question, as its buttons do.
pub const ANSWER_QUESTION: CommandId = CommandId::new("window.answer-question");

/// The state that shows the open question.
const QUESTION_STATE: &str = "shell.question";

/// The inputs of [`ANSWER_QUESTION`].
const ANSWER_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "question",
        description: "The number of the question, the id that the state shell.question shows, in digits.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "answer",
        description: "The id of one of the question's answers, as the state shell.question shows them.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// What agents need to answer a question.
const ANSWER_ACCESS: AgentAccess = AgentAccess::DependsOnState {
    explanation: "What an AI agent needs for it depends on the open question: read the state shell.question, which lists the permissions of each answer and whether an agent may give it now.",
};

/// What the command tells an agent about what follows an answer (FILECMD-045).
const ANSWER_RESULT_NOTE: &str = "\"Completed\" means that the answer was taken. What it leads to, such as saving files, goes on afterwards and is read as state: shell.documents tells which documents still have unsaved changes, shell.status-bar has what could not be saved, and shell.question has the next question.";

/// Registers the command that answers the open question, those that go through the differences between two versions that it shows, and the state
/// `shell.question`. The shell does this with its other commands, before any feature registers its kinds of questions.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command or the state is already registered.
pub fn register_question_commands(app: &mut App) -> Result<(), CommandError> {
    let answer: CommandHandler = Rc::new(|arguments, handler_app| {
        let (question, answer) = (arguments.get("question").unwrap_or_default(), arguments.get("answer").unwrap_or_default());
        QuestionService::answer(handler_app, question, answer).map_err(|error| error.to_string())
    });
    let command = Command::new(ANSWER_QUESTION, "Answer Question")
        .with_parameters(ANSWER_PARAMETERS)
        .with_agent_access(ANSWER_ACCESS)
        .with_result_note(ANSWER_RESULT_NOTE);
    CommandDispatcher::register(app, command, Some(answer))?;
    CommandDispatcher::set_agent_needs(app, ANSWER_QUESTION, Rc::new(QuestionService::agent_needs));
    register_comparison_commands(app)?;
    StateRegistry::register_long(
        app,
        QUESTION_STATE,
        "The open question, which every other window waits for: its number, kind, title, text and note, its answers with what an AI agent needs for each, who caused it, its items, and, when it is about two versions of a file, their comparison, of which start and count choose the rows. Every field is null or empty while no question is open.",
        Rc::new(|reader_app, part| QuestionService::state(reader_app, part, &|permission| AgentPermissions::is_on(reader_app, permission))),
    )
    .map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })
}
