//! Unit tests for [`AwaitedAnswer`].

use std::{cell::RefCell, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_commands::CommandOrigin;
use serde_json::Value;

use crate::{AwaitedAnswer, CommandDispatcher, Question, QuestionAnswer, QuestionError, QuestionKind, QuestionService, StatePart};

/// The kind of the questions of these tests.
const KIND: QuestionKind = QuestionKind {
    id: "test.kind",
    description: "d",
    answers: &[
        QuestionAnswer { id: "go-on", permissions: &[], is_default: true, is_way_out: false },
        QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true },
    ],
    user_only: None,
};

/// Asks a question of [`KIND`] on behalf of a person, whose answers `check` checks.
///
/// # Errors
///
/// Returns why it is not asked.
fn ask(app: &mut App, check: fn(&'static str, &mut App) -> Result<(), String>) -> Result<AwaitedAnswer, QuestionError> {
    let question = Question {
        kind: KIND.id,
        origin: CommandOrigin::User,
        title: "t".into(),
        text: "q".into(),
        items: Vec::new(),
        note: None,
        labels: KIND.answers.iter().map(|answer| (answer.id, answer.id.into())).collect(),
    };
    AwaitedAnswer::ask(app, question, check)
}

/// Returns the number of the open question, if one is open.
fn open_question(context: &TestAppContext) -> Option<u64> {
    context.read(|app| QuestionService::state(app, StatePart::default(), &|_| true).get("id").and_then(Value::as_u64))
}

/// The one who waits gets the answer and whoever counts as giving it.
#[test]
fn given_when_the_question_is_answered_should_return_the_answer_and_its_origin() {
    for (origin, expected) in [(CommandOrigin::User, CommandOrigin::User), (CommandOrigin::Agent(None), CommandOrigin::Agent(None))] {
        // Arrange
        let context = TestAppContext::single();
        context.update(|app| QuestionService::register(app, KIND)).expect("the kind is new");
        let asked = context.update(|app| ask(app, |_, _| Ok(()))).expect("no question is open");
        let given: Rc<RefCell<Option<(&str, CommandOrigin)>>> = Rc::default();
        let kept = Rc::clone(&given);
        context.update(|app| app.spawn(async move |_| *kept.borrow_mut() = asked.given().await).detach());
        let number = open_question(&context).expect("the question is open").to_string();

        // Act
        let answered = context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| QuestionService::answer(origin_app, &number, "go-on")));
        context.run_until_parked();

        // Assert
        assert!(answered.is_ok(), "case: {origin:?}: {answered:?}");
        assert_eq!(given.take(), Some(("go-on", expected)), "case: {origin:?}");
    }
}

/// When nobody waits any more the question closes by itself, and another one can be asked.
#[test]
fn drop_when_the_question_is_open_should_withdraw_it() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| QuestionService::register(app, KIND)).expect("the kind is new");
    let asked = context.update(|app| ask(app, |_, _| Ok(()))).expect("no question is open");
    let is_open = open_question(&context).is_some();

    // Act
    drop(asked);
    context.run_until_parked();

    // Assert
    assert_eq!((is_open, open_question(&context)), (true, None));
    context.update(|app| ask(app, |_, _| Ok(()))).expect("another question can be asked");
}

/// A question that cannot be asked is an error at once: here its kind is unknown.
#[test]
fn ask_when_the_kind_is_not_registered_should_return_the_error() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let asked = context.update(|app| ask(app, |_, _| Ok(())));

    // Assert
    asked.expect_err("the kind is unknown");
}
