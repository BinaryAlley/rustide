//! [`AskedQuestions`]: an app whose features ask questions, and the answers they got.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, SharedString, TestAppContext};
use rustide_commands::{CommandArguments, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    ANSWER_QUESTION, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionError, QuestionId, QuestionItem, QuestionKind,
    QuestionService, RegistrationError, StatePart, StateRegistry, register_question_commands,
};
use serde_json::Value;

/// The state that shows the open question.
pub(crate) const QUESTION_STATE: &str = "shell.question";

/// An answer that needs nothing from an agent and is neither the default nor the way out.
pub(crate) const PLAIN: QuestionAnswer = QuestionAnswer { id: "plain", permissions: &[], is_default: false, is_way_out: false };

/// The answer that is the default and the way out at once.
pub(crate) const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// A kind whose answers lose something, so that its way out is also its default.
pub(crate) const DELETE: QuestionKind = QuestionKind {
    id: "test.delete",
    description: "Whether files are deleted.",
    answers: &[
        QuestionAnswer { id: "delete", permissions: &[&DELETE_FILES], ..PLAIN },
        QuestionAnswer { id: "delete-unsaved", permissions: &[&DELETE_FILES, &DISCARD_UNSAVED_WORK], ..PLAIN },
        CANCEL,
    ],
    user_only: None,
};

/// A kind whose default goes on, with a way out of its own.
pub(crate) const SAVE: QuestionKind = QuestionKind {
    id: "test.save",
    description: "Whether changes are saved.",
    answers: &[
        QuestionAnswer { id: "save", is_default: true, ..PLAIN },
        QuestionAnswer { id: "dont-save", permissions: &[&DISCARD_UNSAVED_WORK], ..PLAIN },
        QuestionAnswer { id: "cancel", is_way_out: true, ..PLAIN },
    ],
    user_only: None,
};

/// Why no agent answers a question of the kind [`ENABLE_ALL`].
pub(crate) const USER_ONLY_REASON: &str = "Only the user can change what AI agents may do.";

/// A kind that only the user answers.
pub(crate) const ENABLE_ALL: QuestionKind = QuestionKind {
    id: "test.enable-all",
    description: "Whether agents may do everything.",
    answers: &[QuestionAnswer { id: "enable-all", ..PLAIN }, CANCEL],
    user_only: Some(USER_ONLY_REASON),
};

/// Returns a question of `kind` from the user with a label for each of its answers, a title, a text and nothing else. The label of an answer is its id in
/// capitals.
pub(crate) fn question_of(kind: &QuestionKind) -> Question {
    Question {
        kind: kind.id,
        origin: CommandOrigin::User,
        title: "Delete Files".into(),
        text: "The files will be deleted.".into(),
        items: Vec::new(),
        note: None,
        labels: kind.answers.iter().map(|answer| (answer.id, label_of(answer.id))).collect(),
    }
}

/// Returns the label the tests give the answer `id`.
pub(crate) fn label_of(id: &str) -> SharedString {
    id.to_uppercase().into()
}

/// Returns `count` items, `file 0` onwards.
pub(crate) fn many_items(count: usize) -> Vec<QuestionItem> {
    (0..count).map(|index| QuestionItem::new(format!("file {index}"))).collect()
}

/// Returns the arguments that give `answer` to the question numbered `question`.
pub(crate) fn answer_arguments(question: &str, answer: &str) -> CommandArguments {
    CommandArguments::default().with("question", question).with("answer", answer)
}

/// The kinds of this file registered in an app, and every answer their features got, in order.
#[derive(Debug, Clone, Default)]
pub(crate) struct AskedQuestions {
    /// Each answer, with the question's name in the test.
    answers: Rc<RefCell<Vec<(&'static str, &'static str)>>>,
}

impl AskedQuestions {
    /// Registers the question's command and state and the kinds [`DELETE`], [`SAVE`] and [`ENABLE_ALL`] in `context`.
    ///
    /// # Errors
    ///
    /// Returns why one of them could not be registered.
    pub(crate) fn register(context: &TestAppContext) -> Result<Self, RegistrationError> {
        context.update(register_question_commands)?;
        Self::with_kinds(context)
    }

    /// Registers the kinds [`DELETE`], [`SAVE`] and [`ENABLE_ALL`] in `context`, where the question's command and state are there already.
    ///
    /// # Errors
    ///
    /// Returns why one of them could not be registered.
    pub(crate) fn with_kinds(context: &TestAppContext) -> Result<Self, RegistrationError> {
        for kind in [DELETE, SAVE, ENABLE_ALL] {
            context.update(|app| QuestionService::register(app, kind))?;
        }
        Ok(Self::default())
    }

    /// Asks `question`, which the test calls `name`, as a feature does, and records its answer.
    ///
    /// # Errors
    ///
    /// Returns why the question is not asked.
    pub(crate) fn ask(&self, name: &'static str, question: Question, app: &mut App) -> Result<QuestionId, QuestionError> {
        let answers = Rc::clone(&self.answers);
        QuestionService::ask(app, question, move |answer, _| answers.borrow_mut().push((name, answer)))
    }

    /// Returns the answers so far, each with the name of its question.
    pub(crate) fn answers(&self) -> Vec<(&'static str, &'static str)> {
        self.answers.borrow().clone()
    }
}

/// Answers the question `id` with `answer`, as the dialog's buttons do.
pub(crate) fn give_answer(context: &TestAppContext, id: QuestionId, answer: &str) -> CommandOutcome {
    let outcome = context.update(|app| CommandDispatcher::run(ANSWER_QUESTION, &answer_arguments(&id.to_string(), answer), app));
    context.run_until_parked();
    outcome
}

/// Returns the state of the open question with the first items of its list.
pub(crate) fn question_state(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, QUESTION_STATE)).unwrap_or_default()
}

/// Returns the state of the open question with the part of its list from `start` that holds `count` items.
pub(crate) fn question_part(context: &TestAppContext, start: usize, count: usize) -> Value {
    context.read(|app| StateRegistry::read_part(app, QUESTION_STATE, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
}

/// Returns whether a question is open.
pub(crate) fn is_question_open(context: &TestAppContext) -> bool {
    question_state(context).get("id").is_some_and(|id| !id.is_null())
}
