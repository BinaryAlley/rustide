//! The command that answers the open question, and the state that shows it (QUESTION-060, QUESTION-061).

use std::rc::Rc;

use gpui::{App, ClipboardItem};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};

use crate::{
    AgentPermissions, CommandDispatcher, CommandHandler, QuestionService, RUN_PROGRAMS, StateRegistry, StatusMessage, WebPages,
    asked_question::AskedQuestion,
    comparison_commands::register_comparison_commands,
    copy_to_clipboard,
};

/// Answers the open question, as its buttons do.
pub const ANSWER_QUESTION: CommandId = CommandId::new("window.answer-question");

/// Opens the page that an item of the open question leads to, as a click on it does (QUESTION-071).
pub const OPEN_QUESTION_LINK: CommandId = CommandId::new("window.open-question-link");

/// Copies the list of the open question, as its button does (QUESTION-072).
pub const COPY_QUESTION: CommandId = CommandId::new("window.copy-question");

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

/// The inputs of [`OPEN_QUESTION_LINK`].
const LINK_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "question",
        description: "The number of the question, the id that the state shell.question shows, in digits.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "item",
        description: "The place of the item with the link among the question's items, counted from 0.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The inputs of [`COPY_QUESTION`].
const COPY_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "question",
    description: "The number of the question, the id that the state shell.question shows, in digits.",
    kind: ParameterKind::Text,
    is_required: true,
}];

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
    // It starts the browser, which is another program.
    let link_command = Command::new(OPEN_QUESTION_LINK, "Open Link of Question")
        .with_parameters(LINK_PARAMETERS)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    CommandDispatcher::register(app, link_command, Some(Rc::new(open_link)))?;
    CommandDispatcher::register(app, Command::new(COPY_QUESTION, "Copy List of Question").with_parameters(COPY_PARAMETERS), Some(Rc::new(copy_list)))?;
    register_comparison_commands(app)?;
    StateRegistry::register_long(
        app,
        QUESTION_STATE,
        "The open question, which every other window waits for: its number, kind, title, text and note, its answers with what an AI agent needs for each, who caused it, its items, and, when it is about two versions of a file, their comparison, of which start and count choose the rows, and, when its dialog has a check box, checkBox with its label, its command and whether it is checked. Every field is null or empty while no question is open.",
        Rc::new(|reader_app, part| QuestionService::state(reader_app, part, &|permission| AgentPermissions::is_on(reader_app, permission))),
    )
    .map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })
}

/// Returns the open question, which `arguments` name by its number.
///
/// # Errors
///
/// Returns that it is not open.
fn named_question(arguments: &CommandArguments, app: &App) -> Result<Rc<AskedQuestion>, String> {
    let question = QuestionService::open(app).filter(|open| arguments.get("question") == Some(open.id.get().to_string().as_str()));
    question.ok_or_else(|| "This question is not open.".to_owned())
}

/// Copies the list of the open question that `arguments` name, a line for each item, as whoever wants that may read it.
///
/// # Errors
///
/// Returns that there is no such question, or that its list is not one that is copied.
fn copy_list(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let question = named_question(arguments, app)?;
    if !question.look.is_some_and(|look| look.can_copy) {
        return Err("The list of this question cannot be copied.".to_owned());
    }
    let lines: Vec<String> = question.items.iter().map(|item| item.line(app)).collect();
    copy_to_clipboard(ClipboardItem::new_string(lines.join("\n")), app);
    Ok(())
}

/// Opens the page that the item of the open question named by `arguments` leads to.
///
/// # Errors
///
/// Returns that there is no such question, item or link, or why no page can be opened.
fn open_link(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let question = named_question(arguments, app)?;
    let place = arguments.get("item").and_then(|item| item.parse::<usize>().ok()).ok_or("item must be a number, in digits.")?;
    let link = question.items.get(place).and_then(|item| item.link.clone()).ok_or("The question has no such item with a link.")?;
    let opening = WebPages::open(app, &link)?;
    app.spawn(async move |task_app| {
        if let Err(error) = opening.await {
            task_app.update(|update_app| StatusMessage::set(update_app, format!("The page cannot be opened: {error}.")));
        }
    })
    .detach();
    Ok(())
}
