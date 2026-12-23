//! Integration tests for [`QuestionService`]: the contract of the extension point through which every feature asks (specs/shell/question-dialog.md).

use std::{cell::RefCell, rc::Rc};

use gpui::{App, AppContext as _, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    AgentConnections, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, Question, QuestionAnswer, QuestionError, QuestionId, QuestionKind,
    QuestionService, RegistrationError, StatusMessage,
};
use serde_json::{Value, json};

use crate::{
    asked_questions::{
        AskedQuestions, CANCEL, DELETE, ENABLE_ALL, PLAIN, SAVE, give_answer, is_question_open, label_of, many_items, question_of, question_state,
    },
    checked_question::{CheckedQuestion, REASON, refuse_all, refused},
};

/// Registers a kind the way a feature's registration function does.
fn register_feature(app: &mut App) -> Result<(), RegistrationError> {
    QuestionService::register(app, DELETE)?;
    Ok(())
}

/// Covers QUESTION-050.
#[test]
fn register_when_kinds_are_valid_should_list_them_in_order_and_open_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let asks_before_exit = QuestionKind {
        id: "test.exit",
        description: "A default may need a permission that loses no work.",
        answers: &[
            QuestionAnswer { id: "save", permissions: &[&EXIT_RUSTIDE], is_default: true, is_way_out: false },
            QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true },
        ],
        user_only: None,
    };

    // Act
    let results = [SAVE, ENABLE_ALL, asks_before_exit].map(|kind| context.update(|app| QuestionService::register(app, kind)));

    // Assert
    assert_eq!(results, [Ok(()), Ok(()), Ok(())]);
    assert_eq!(context.update(register_feature), Ok(()), "a feature registers its kind with its other parts");
    assert_eq!(context.read(QuestionService::kinds), [SAVE, ENABLE_ALL, asks_before_exit, DELETE]);
    assert_eq!(context.read(QuestionService::check_none_open), Ok(()));
}

/// Covers QUESTION-050, QUESTION-014, QUESTION-020, QUESTION-021 and QUESTION-062: a kind whose answers are not safe is refused at start-up.
#[test]
fn register_when_the_answers_are_not_safe_should_refuse_the_kind() {
    // Arrange
    const DEFAULT: QuestionAnswer = QuestionAnswer { id: "go-on", is_default: true, ..PLAIN };
    const WAY_OUT: QuestionAnswer = QuestionAnswer { id: "stop", is_way_out: true, ..PLAIN };
    let kind = "test.kind";
    let cases: [(&str, &'static [QuestionAnswer], QuestionError); 11] = [
        ("no answers", &[], QuestionError::AnswerCount { kind, count: 0 }),
        ("the way out alone", &[CANCEL], QuestionError::AnswerCount { kind, count: 1 }),
        ("no default", &[PLAIN, WAY_OUT], QuestionError::NotOneDefault { kind, count: 0 }),
        ("two defaults", &[DEFAULT, CANCEL], QuestionError::NotOneDefault { kind, count: 2 }),
        ("no way out", &[PLAIN, DEFAULT], QuestionError::NotOneWayOut { kind, count: 0 }),
        ("two ways out", &[DEFAULT, WAY_OUT, QuestionAnswer { id: "stop-too", is_way_out: true, ..PLAIN }], QuestionError::NotOneWayOut { kind, count: 2 }),
        ("a way out that is not the last button", &[CANCEL, PLAIN], QuestionError::WayOutNotLast { kind }),
        ("an id used twice", &[DEFAULT, QuestionAnswer { id: "go-on", ..PLAIN }, WAY_OUT], QuestionError::DuplicateAnswer { kind, answer: "go-on" }),
        (
            "a default that discards work",
            &[QuestionAnswer { permissions: &[&EXIT_RUSTIDE, &DISCARD_UNSAVED_WORK], ..DEFAULT }, WAY_OUT],
            QuestionError::UnsafeDefault { kind, permission: DISCARD_UNSAVED_WORK.name },
        ),
        (
            "a default that deletes files",
            &[QuestionAnswer { permissions: &[&DELETE_FILES], ..DEFAULT }, WAY_OUT],
            QuestionError::UnsafeDefault { kind, permission: DELETE_FILES.name },
        ),
        (
            "a way out that needs a permission",
            &[DEFAULT, QuestionAnswer { permissions: &[&EXIT_RUSTIDE], ..WAY_OUT }],
            QuestionError::WayOutNeedsPermission { kind, permission: EXIT_RUSTIDE.name },
        ),
    ];

    for (case, answers, expected) in cases {
        let context = TestAppContext::single();

        // Act
        let result = context.update(|app| QuestionService::register(app, QuestionKind { id: kind, description: "d", answers, user_only: None }));

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
        assert_eq!(context.read(QuestionService::kinds), [], "case: {case}");
    }
}

/// Covers QUESTION-050.
#[test]
fn register_when_the_id_is_taken_should_fail_and_keep_the_first_kind() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| QuestionService::register(app, DELETE)).expect("the kind is new");

    // Act
    let result = context.update(|app| QuestionService::register(app, QuestionKind { id: DELETE.id, ..SAVE }));

    // Assert
    assert_eq!(result, Err(QuestionError::DuplicateKind { kind: DELETE.id }));
    assert_eq!(context.read(QuestionService::kinds), [DELETE]);
}

/// Covers QUESTION-051 and QUESTION-060: asking returns at once with the question's number, and the answer comes later.
#[test]
fn ask_when_no_question_is_open_should_open_it_and_return_before_there_is_an_answer() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");

    // Act
    let first = context.update(|app| asked.ask("first", question_of(&SAVE), app)).expect("no question is open");
    context.run_until_parked();

    // Assert
    assert_eq!(asked.answers(), [], "nobody has answered yet");
    assert_eq!(question_state(&context).get("id"), Some(&json!(first.get())));
    give_answer(&context, first, "save");
    let second = context.update(|app| asked.ask("second", question_of(&SAVE), app)).expect("the first question was answered");
    assert!(second > first, "the number grows with each question: {second} after {first}");
}

/// Covers QUESTION-051: the feature gets exactly the answer that was given, once.
#[test]
fn ask_when_the_question_is_answered_should_hand_over_that_answer_exactly_once() {
    for (kind, answer) in [(SAVE, "save"), (SAVE, "dont-save"), (SAVE, "cancel"), (DELETE, "delete"), (DELETE, "cancel")] {
        // Arrange
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let id = context.update(|app| asked.ask("it", question_of(&kind), app)).expect("no question is open");

        // Act
        give_answer(&context, id, answer);
        give_answer(&context, id, "cancel");
        context.update(|app| QuestionService::withdraw(app, id));
        context.run_until_parked();
        context.quit();

        // Assert
        assert_eq!(asked.answers(), [("it", answer)], "{}", kind.id);
        assert!(!is_question_open(&context));
    }
}

/// Covers QUESTION-014, QUESTION-020, QUESTION-021 and QUESTION-051: a question that does not fit its kind is not asked, and its feature gets no answer.
#[test]
fn ask_when_the_question_does_not_fit_its_kind_should_refuse_it_and_never_answer() {
    // Arrange
    const CROWDED: QuestionKind = QuestionKind {
        id: "test.crowded",
        description: "More answers than fit in one question.",
        answers: &[
            QuestionAnswer { id: "one", ..PLAIN },
            QuestionAnswer { id: "two", ..PLAIN },
            QuestionAnswer { id: "three", ..PLAIN },
            QuestionAnswer { id: "four", ..PLAIN },
            CANCEL,
        ],
        user_only: None,
    };
    let labels_of = |ids: &[&'static str]| ids.iter().map(|id| (*id, label_of(id))).collect::<Vec<_>>();
    let cases = [
        ("a kind that is not registered", "test.missing", labels_of(&["save", "cancel"]), QuestionError::UnknownKind { kind: "test.missing" }),
        (
            "an answer of another kind",
            SAVE.id,
            labels_of(&["save", "delete", "cancel"]),
            QuestionError::UnknownAnswer { kind: SAVE.id, answer: "delete".to_owned() },
        ),
        ("two labels for one answer", SAVE.id, labels_of(&["save", "save", "cancel"]), QuestionError::DuplicateAnswer { kind: SAVE.id, answer: "save" }),
        ("no default", SAVE.id, labels_of(&["dont-save", "cancel"]), QuestionError::MissingAnswer { kind: SAVE.id, answer: "save" }),
        ("no way out", SAVE.id, labels_of(&["save", "dont-save"]), QuestionError::MissingAnswer { kind: SAVE.id, answer: "cancel" }),
        ("one button", DELETE.id, labels_of(&["cancel"]), QuestionError::AnswerCount { kind: DELETE.id, count: 1 }),
        ("five buttons", CROWDED.id, labels_of(&["one", "two", "three", "four", "cancel"]), QuestionError::AnswerCount { kind: CROWDED.id, count: 5 }),
    ];

    for (case, kind, labels, expected) in cases {
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        context.update(|app| QuestionService::register(app, CROWDED)).expect("only a question is limited to four answers");

        // Act
        let result = context.update(|app| asked.ask("it", Question { kind, labels, ..question_of(&SAVE) }, app));
        context.run_until_parked();
        context.quit();

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
        assert!(!is_question_open(&context), "case: {case}");
        assert_eq!(asked.answers(), [], "case: {case}");
    }
}

/// Covers QUESTION-036: the second question is not asked, and the result says which one is open.
#[test]
fn ask_when_another_question_is_open_should_refuse_and_keep_the_open_one() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let id = context.update(|app| asked.ask("first", question_of(&SAVE), app)).expect("no question is open");
    let before = question_state(&context);

    // Act
    let result = context.update(|app| asked.ask("second", question_of(&DELETE), app));
    context.run_until_parked();

    // Assert
    let error = result.expect_err("a question is open");
    assert_eq!(error, QuestionError::AlreadyOpen { question: id, title: "Delete Files".to_owned() });
    assert!(error.to_string().contains(&id.to_string()) && error.to_string().contains("Delete Files"), "{error}");
    assert_eq!(context.read(QuestionService::check_none_open), Err(error), "a command that would ask can find out before it does anything");
    assert_eq!(question_state(&context), before);
    give_answer(&context, id, "save");
    assert_eq!(asked.answers(), [("first", "save")], "the question that was refused never gets an answer");
    assert_eq!(context.read(QuestionService::check_none_open), Ok(()));
}

/// Covers QUESTION-051: the feature takes the question back when it has become pointless, such as when the solution is closed.
#[test]
fn withdraw_when_the_question_is_open_should_give_the_way_out_and_no_other_question_one() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let first = context.update(|app| asked.ask("first", question_of(&SAVE), app)).expect("no question is open");

    // Act
    context.update(|app| QuestionService::withdraw(app, first));
    context.run_until_parked();

    // Assert
    assert_eq!(asked.answers(), [("first", "cancel")], "the way out, not the default");
    assert!(!is_question_open(&context));
    let second = context.update(|app| asked.ask("second", question_of(&DELETE), app)).expect("no question is open");
    context.update(|app| QuestionService::withdraw(app, first));
    context.run_until_parked();
    assert_eq!(asked.answers().len(), 1, "a feature cannot close the question of another one by its own old number");
    assert_eq!(question_state(&context).get("id"), Some(&json!(second.get())));
}

/// What a feature that keeps its work in an entity remembers.
#[derive(Default)]
struct Deletion {
    /// The answer it got.
    answer: Option<&'static str>,
}

/// Covers QUESTION-051: no answer arrives while the feature is still asking or taking back, so it can do both while it changes its own entity.
#[test]
fn withdraw_when_called_while_the_features_entity_changes_should_answer_afterwards() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let deletion = context.update(|app| app.new(|_| Deletion::default()));
    let answered = deletion.clone();

    // Act
    let answer_inside = context.update(|app| {
        deletion.update(app, |this, entity_context| {
            let id = QuestionService::ask(entity_context, question_of(&DELETE), move |answer, answer_app| {
                answered.update(answer_app, |answered_deletion, _| answered_deletion.answer = Some(answer));
            })
            .expect("no question is open");
            QuestionService::withdraw(entity_context, id);
            this.answer
        })
    });
    context.run_until_parked();

    // Assert
    assert_eq!(answer_inside, None);
    assert_eq!(context.read(|app| deletion.read(app).answer), Some("cancel"));
}

/// Covers QUESTION-051 and the edge case of a computer that shuts down: when Rustide exits, the feature gets the way out.
#[test]
fn ask_when_rustide_exits_should_give_the_way_out_and_ask_nothing_more() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let again: Rc<RefCell<Option<Result<QuestionId, QuestionError>>>> = Rc::default();
    let (asked_again, again_result) = (asked.clone(), Rc::clone(&again));
    let answer: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let recorded = Rc::clone(&answer);
    context
        .update(|app| {
            QuestionService::ask(app, question_of(&SAVE), move |given, answer_app| {
                recorded.borrow_mut().push(given);
                *again_result.borrow_mut() = Some(asked_again.ask("again", question_of(&SAVE), answer_app));
            })
        })
        .expect("no question is open");

    // Act
    context.quit();

    // Assert
    assert_eq!(*answer.borrow(), ["cancel"], "the way out, not the default, which would go on");
    assert_eq!(*again.borrow(), Some(Err(QuestionError::Exiting)), "a question that nobody could answer any more is not asked");
    assert_eq!(asked.answers(), []);
}

/// Covers QUESTION-022: the feature finds out that something has changed when it gets the answer, and asks again with the new facts.
#[test]
fn ask_when_called_from_the_answer_of_the_last_question_should_open_a_new_one() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let asked_again = asked.clone();
    let first = context
        .update(|app| {
            QuestionService::ask(app, question_of(&DELETE), move |_, answer_app| {
                let facts = Question { items: many_items(2), ..question_of(&DELETE) };
                asked_again.ask("again", facts, answer_app).expect("the first question is closed before its answer arrives");
            })
        })
        .expect("no question is open");

    // Act
    give_answer(&context, first, "delete");

    // Assert
    let state = question_state(&context);
    assert!(state.get("id").and_then(Value::as_u64) > Some(first.get()), "the old answer does not fit the new question: {state}");
    assert_eq!(state.get("itemCount"), Some(&json!(2)));
    assert_eq!(asked.answers(), [], "the new question waits for an answer of its own");
}

/// Covers QUESTION-065: whoever answers, what follows belongs to the one who caused the question, so a question asked again says so too.
#[test]
fn ask_when_answered_should_run_the_answer_for_the_one_who_caused_the_question() {
    for cause in [CommandOrigin::User, CommandOrigin::Agent(None), CommandOrigin::Agent(Some(AgentConnectionId::new(7))), CommandOrigin::Rustide] {
        // Arrange
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let seen: Rc<RefCell<Option<CommandOrigin>>> = Rc::default();
        let seen_by_answer = Rc::clone(&seen);
        let question = Question { origin: cause, ..question_of(&SAVE) };
        let id = context
            .update(|app| QuestionService::ask(app, question, move |_, answer_app| *seen_by_answer.borrow_mut() = Some(CommandDispatcher::origin(answer_app))))
            .expect("no question is open");

        // Act
        give_answer(&context, id, "save");

        // Assert
        assert_eq!(*seen.borrow(), Some(cause));
    }
}

/// Covers QUESTION-065: when the connection of the agent that caused the question ends, the question gets the way out; nobody else's does.
#[test]
fn end_when_the_agent_had_caused_the_open_question_should_give_it_the_way_out() {
    // Arrange
    let (ended, other) = (AgentConnectionId::new(1), AgentConnectionId::new(2));
    let cases = [
        ("the agent's own question", CommandOrigin::Agent(Some(ended)), vec![("it", "cancel")]),
        ("the question of another agent", CommandOrigin::Agent(Some(other)), vec![]),
        ("a question of an agent without a connection", CommandOrigin::Agent(None), vec![]),
        ("the user's question", CommandOrigin::User, vec![]),
        ("a question of Rustide itself", CommandOrigin::Rustide, vec![]),
    ];

    for (case, origin, expected) in cases {
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let question = Question { origin, ..question_of(&SAVE) };
        context.update(|app| asked.ask("it", question, app)).expect("no question is open");

        // Act
        context.update(|app| AgentConnections::end(app, ended));
        context.run_until_parked();

        // Assert
        assert_eq!(asked.answers(), expected, "case: {case}");
        assert_eq!(is_question_open(&context), expected.is_empty(), "case: {case}");
    }
}

/// Covers QUESTION-065 and QUESTION-051: a feature that looks at the disk before it asks can come too late for its agent.
#[test]
fn ask_when_the_agents_connection_has_ended_already_should_give_the_way_out_without_a_question() {
    // Arrange
    let context = TestAppContext::single();
    let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let gone = AgentConnectionId::new(1);
    context.update(|app| AgentConnections::end(app, gone));
    let question = Question { origin: CommandOrigin::Agent(Some(gone)), ..question_of(&DELETE) };

    // Act
    let (result, answers_inside) = context.update(|app| (asked.ask("late", question, app), asked.answers()));
    context.run_until_parked();

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(answers_inside, [], "the answer does not arrive while the feature is still asking");
    assert_eq!(asked.answers(), [("late", "cancel")]);
    assert!(!is_question_open(&context));
}

/// Covers QUESTION-070: a person reads in the status bar why the answer was refused.
#[test]
fn ask_with_check_when_a_persons_answer_is_refused_should_show_the_reason_in_the_status_bar() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_all).expect("no question is open");
    let before = context.read(StatusMessage::text);

    // Act
    let outcome = checked.give(&context, CommandOrigin::User, "save");

    // Assert
    assert_eq!(outcome, refused());
    assert_ne!(before, REASON);
    assert_eq!(context.read(StatusMessage::text), REASON);
    assert!(is_question_open(&context));
}

/// Covers QUESTION-070: when the check takes its question back, the answer fails because the question is no longer open, whatever the check returns and whether
/// or not another question is open by then, which the answer never reaches.
#[test]
fn ask_with_check_when_the_check_takes_the_question_back_should_fail_the_answer_because_it_is_no_longer_open() {
    for (verdict, asks_another) in [(Ok(()), false), (Ok(()), true), (Err(REASON.to_owned()), false), (Err(REASON.to_owned()), true)] {
        // Arrange
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let (asked_by_check, returned) = (asked.clone(), verdict.clone());
        let checked = CheckedQuestion::ask(&context, question_of(&SAVE), move |_, app| {
            if let Err(QuestionError::AlreadyOpen { question, .. }) = QuestionService::check_none_open(app) {
                QuestionService::withdraw(app, question);
            }
            if asks_another {
                asked_by_check.ask("another", question_of(&SAVE), app).map_err(|error| error.to_string())?;
            }
            returned.clone()
        })
        .expect("no question is open");

        // Act
        let outcome = checked.give(&context, CommandOrigin::User, "save");

        // Assert
        let case = format!("the check returns {verdict:?}, asks another: {asks_another}");
        assert_eq!(outcome, CommandOutcome::Failed { message: QuestionError::NoLongerOpen { question: checked.id }.to_string() }, "{case}");
        assert_eq!(checked.answers(), [("cancel", CommandOrigin::User)], "{case}");
        assert_eq!(asked.answers(), [], "{case}");
        assert_eq!(is_question_open(&context), asks_another, "{case}");
    }
}
