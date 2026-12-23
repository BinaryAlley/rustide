//! Integration tests for [`QuestionService`] with a feature that checks answers: how such a question is asked, and how it ends without an answer after one was
//! refused (QUESTION-070).

use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{ANSWER_QUESTION, AgentConnections, CommandDispatcher, Question, QuestionError, QuestionService};

use crate::{
    asked_questions::{AskedQuestions, SAVE, answer_arguments, is_question_open, question_of, question_state},
    checked_question::{CheckedQuestion, refuse_all, refused},
};

/// The connection of the agent of these tests.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent of these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// Covers QUESTION-070 and QUESTION-051: the check runs only when somebody answers, while the question is still open and before the feature gets the answer.
#[test]
fn ask_with_check_when_the_answer_is_allowed_should_check_it_while_the_question_is_open_and_then_hand_it_over() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let was_open: Rc<Cell<Option<bool>>> = Rc::default();
    let seen = Rc::clone(&was_open);

    // Act
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), move |_, app| {
        seen.set(Some(QuestionService::check_none_open(app).is_err()));
        Ok(())
    })
    .expect("no question is open");
    context.run_until_parked();

    // Assert
    assert_eq!((checked.checks(), checked.answers()), (vec![], vec![]), "nobody has answered yet");
    assert_eq!(checked.give(&context, CommandOrigin::User, "save"), CommandOutcome::Completed);
    assert_eq!(was_open.get(), Some(true));
    assert_eq!(checked.checks(), [("save", CommandOrigin::User)]);
    assert_eq!(checked.answers(), [("save", CommandOrigin::User)]);
    assert!(!is_question_open(&context));
}

/// Covers QUESTION-070, QUESTION-036 and QUESTION-051: a question with a check is refused for the same reasons as one without, and its feature hears nothing.
#[test]
fn ask_with_check_when_the_question_cannot_be_asked_should_return_why_as_ask_does() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let unknown = CheckedQuestion::ask(&context, Question { kind: "test.missing", ..question_of(&SAVE) }, refuse_all).map(|checked| checked.id);
    let open = context.update(|app| asked.ask("open", question_of(&SAVE), app)).expect("no question is open");
    let before = question_state(&context);

    // Act
    let second = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_all).map(|checked| checked.id);

    // Assert
    assert_eq!(unknown, Err(QuestionError::UnknownKind { kind: "test.missing" }));
    assert_eq!(second, Err(QuestionError::AlreadyOpen { question: open, title: "Delete Files".to_owned() }));
    assert_eq!(question_state(&context), before);
}

/// Covers QUESTION-070 and QUESTION-065: a question whose agent has gone already gets the way out, which is not checked.
#[test]
fn ask_with_check_when_the_agents_connection_has_ended_already_should_give_the_way_out_without_a_check() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    context.update(|app| AgentConnections::end(app, CONNECTION));

    // Act
    let checked = CheckedQuestion::ask(&context, Question { origin: AGENT, ..question_of(&SAVE) }, refuse_all).expect("the question is taken, not opened");
    context.run_until_parked();

    // Assert
    assert_eq!((checked.checks(), checked.answers()), (vec![], vec![("cancel", AGENT)]));
    assert!(!is_question_open(&context));
}

/// Covers QUESTION-070 and QUESTION-051: a refusal does not keep the feature from taking its question back, and the way out is not checked then either.
#[test]
fn withdraw_when_an_answer_was_refused_should_give_the_way_out_without_a_check() {
    for cause in [CommandOrigin::User, AGENT] {
        // Arrange
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let checked = CheckedQuestion::ask(&context, Question { origin: cause, ..question_of(&SAVE) }, refuse_all).expect("no question is open");
        let outcome = checked.give(&context, AGENT, "save");

        // Act
        context.update(|app| QuestionService::withdraw(app, checked.id));
        context.run_until_parked();

        // Assert
        assert_eq!(outcome, refused(), "{cause:?}");
        assert_eq!(checked.checks(), [("save", AGENT)], "{cause:?}");
        assert_eq!(checked.answers(), [("cancel", cause)], "{cause:?}");
        assert!(!is_question_open(&context), "{cause:?}");
    }
}

/// Covers QUESTION-070 and QUESTION-065: when the refused agent goes away, its own question gets the way out, and the question of a person stays.
#[test]
fn end_when_an_answer_of_the_agent_was_refused_should_give_the_way_out_to_its_own_question_only() {
    for (cause, expected) in [(AGENT, vec![("cancel", AGENT)]), (CommandOrigin::User, vec![]), (CommandOrigin::Rustide, vec![])] {
        // Arrange
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let checked = CheckedQuestion::ask(&context, Question { origin: cause, ..question_of(&SAVE) }, refuse_all).expect("no question is open");
        let outcome = checked.give(&context, AGENT, "save");

        // Act
        context.update(|app| AgentConnections::end(app, CONNECTION));
        context.run_until_parked();

        // Assert
        assert_eq!(outcome, refused(), "{cause:?}");
        assert_eq!(checked.checks(), [("save", AGENT)], "{cause:?}");
        assert_eq!(is_question_open(&context), expected.is_empty(), "{cause:?}");
        assert_eq!(checked.answers(), expected, "{cause:?}");
    }
}

/// Covers QUESTION-070 and QUESTION-051: when Rustide exits after a refusal, the feature gets the way out.
#[test]
fn quit_when_an_answer_was_refused_should_give_the_way_out_without_a_check() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_all).expect("no question is open");
    let outcome = checked.give(&context, AGENT, "save");

    // Act
    context.quit();

    // Assert
    assert_eq!(outcome, refused());
    assert_eq!(checked.checks(), [("save", AGENT)]);
    assert_eq!(checked.answers(), [("cancel", CommandOrigin::User)]);
}

/// Covers QUESTION-070 and QUESTION-051: a question without a check takes every answer as before, also after one whose feature refused.
#[test]
fn ask_when_an_earlier_question_had_a_check_should_carry_out_every_answer() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_all).expect("no question is open");
    let outcomes = [checked.give(&context, AGENT, "save"), checked.give(&context, AGENT, "cancel")];

    // Act
    let id = context.update(|app| asked.ask("without a check", question_of(&SAVE), app)).expect("the checked question is closed");

    // Assert
    assert_eq!(outcomes, [refused(), CommandOutcome::Completed]);
    let arguments = answer_arguments(&id.to_string(), "save");
    let outcome = context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| CommandDispatcher::run(ANSWER_QUESTION, &arguments, agent_app)));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(asked.answers(), [("without a check", "save")]);
    assert_eq!(checked.checks(), [("save", AGENT)], "the check of the earlier question is gone with it");
}
