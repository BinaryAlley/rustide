//! Integration tests for answers that the feature that asked refuses, given through the command `window.answer-question` (QUESTION-070).

use std::collections::BTreeSet;

use gpui::TestAppContext;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandOrigin, CommandOutcome};
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, DISCARD_UNSAVED_WORK, Question, QuestionService};
use serde_json::json;

use crate::{
    asked_questions::{
        AskedQuestions, DELETE, ENABLE_ALL, SAVE, USER_ONLY_REASON, answer_arguments, is_question_open, many_items, question_of, question_state,
    },
    checked_question::{CheckedQuestion, REASON, refuse_agents, refuse_all, refused},
};

/// The agent that answers in these tests.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(2)));

/// Another agent, which causes questions.
const ASKING_AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// Covers QUESTION-070: the command fails with exactly the feature's reason, nothing is done, and the question stays as it was, however often it is tried.
#[test]
fn answer_question_when_the_feature_refuses_an_agents_answer_should_fail_with_its_reason_and_change_nothing() {
    for cause in [CommandOrigin::User, CommandOrigin::Rustide, AGENT] {
        // Arrange
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let question = Question { origin: cause, items: many_items(3), note: Some("A note.".into()), ..question_of(&SAVE) };
        let checked = CheckedQuestion::ask(&context, question, refuse_agents).expect("no question is open");
        let before = question_state(&context);

        // Act
        let outcomes = [checked.give(&context, AGENT, "save"), checked.give(&context, AGENT, "save")];

        // Assert
        assert_eq!(outcomes, [refused(), refused()], "caused by {cause:?}");
        assert_eq!(checked.answers(), [], "caused by {cause:?}: nothing is done");
        assert_eq!(before.get("id"), Some(&json!(checked.id.get())), "caused by {cause:?}");
        assert_eq!(question_state(&context), before, "caused by {cause:?}: the same question under the same number");
    }
}

/// Covers QUESTION-070: the person can still give the answer that an agent was refused, and it is carried out once, as the person's.
#[test]
fn answer_question_when_a_person_gives_the_answer_that_an_agent_was_refused_should_carry_it_out_once() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_agents).expect("no question is open");
    let by_the_agent = checked.give(&context, AGENT, "save");

    // Act
    let outcome = checked.give(&context, CommandOrigin::User, "save");

    // Assert
    assert_eq!((by_the_agent, outcome), (refused(), CommandOutcome::Completed));
    assert_eq!(checked.checks(), [("save", AGENT), ("save", CommandOrigin::User)], "each try is checked once");
    assert_eq!(checked.answers(), [("save", CommandOrigin::User)]);
    assert!(!is_question_open(&context));
    let once_more = checked.give(&context, CommandOrigin::User, "save");
    assert!(matches!(once_more, CommandOutcome::Failed { .. }), "{once_more:?}");
    assert_eq!((checked.checks().len(), checked.answers().len()), (2, 1), "a closed question is neither checked nor answered");
}

/// Covers QUESTION-070: only the answer that was refused is, so the agent can give another one.
#[test]
fn answer_question_when_an_agent_gives_an_allowed_answer_after_a_refusal_should_carry_it_out() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let refuse_saving = |answer: &'static str, _: &mut _| if answer == "save" { Err(REASON.to_owned()) } else { Ok(()) };
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_saving).expect("no question is open");
    let saving = checked.give(&context, AGENT, "save");
    let arguments = answer_arguments(&checked.id.to_string(), "dont-save");
    let names_on = BTreeSet::from([DISCARD_UNSAVED_WORK.name]);

    // Act
    let outcome = context.update(|app| {
        CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| CommandDispatcher::run(ANSWER_QUESTION, &arguments, agent_app))
    });
    context.run_until_parked();

    // Assert
    assert_eq!((saving, outcome), (refused(), CommandOutcome::Completed));
    assert_eq!(checked.checks(), [("save", AGENT), ("dont-save", AGENT)]);
    assert_eq!(checked.answers(), [("dont-save", AGENT)]);
    assert!(!is_question_open(&context));
}

/// Covers QUESTION-070: the way out is never refused, and the feature is not even asked.
#[test]
fn answer_question_when_the_answer_is_the_way_out_should_close_the_question_without_a_check() {
    // The way out of the first kind is an answer of its own, that of the second is the default too.
    for kind in [SAVE, DELETE] {
        for (cause, answering) in [(CommandOrigin::User, CommandOrigin::User), (CommandOrigin::User, AGENT), (AGENT, CommandOrigin::User), (AGENT, AGENT)] {
            for is_refused_before in [false, true] {
                // Arrange
                let context = TestAppContext::single();
                let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
                let checked = CheckedQuestion::ask(&context, Question { origin: cause, ..question_of(&kind) }, refuse_all).expect("no question is open");
                let first_answer = kind.answers.first().expect("every kind has answers").id;
                if is_refused_before {
                    assert_eq!(checked.give(&context, CommandOrigin::User, first_answer), refused());
                }
                let checks_before = checked.checks();

                // Act
                let outcome = checked.give(&context, answering, "cancel");

                // Assert
                let case = format!("{} caused by {cause:?}, answered by {answering:?}, refused before: {is_refused_before}", kind.id);
                assert_eq!(outcome, CommandOutcome::Completed, "{case}");
                assert_eq!(checked.checks(), checks_before, "{case}");
                assert_eq!(checked.answers().iter().map(|(answer, _)| *answer).collect::<Vec<_>>(), ["cancel"], "{case}");
                assert!(!is_question_open(&context), "{case}");
            }
        }
    }
}

/// Covers QUESTION-070 and GITBASE-098: the feature is asked on behalf of the one for whom things would go on, and they do go on for the same one.
#[test]
fn answer_question_when_the_answer_is_checked_should_ask_on_behalf_of_the_one_for_whom_things_go_on() {
    // Arrange
    let nameless_agent = CommandOrigin::Agent(None);
    let cases = [
        ("a person answers a person's question", CommandOrigin::User, CommandOrigin::User, CommandOrigin::User),
        ("an agent answers a person's question", CommandOrigin::User, AGENT, AGENT),
        ("an agent without a connection answers a person's question", CommandOrigin::User, nameless_agent, nameless_agent),
        ("a person answers an agent's question", ASKING_AGENT, CommandOrigin::User, ASKING_AGENT),
        ("an agent answers its own question", ASKING_AGENT, ASKING_AGENT, ASKING_AGENT),
        ("an agent answers another agent's question", ASKING_AGENT, AGENT, ASKING_AGENT),
        ("a person answers a question of Rustide itself", CommandOrigin::Rustide, CommandOrigin::User, CommandOrigin::Rustide),
        ("an agent answers a question of Rustide itself", CommandOrigin::Rustide, AGENT, AGENT),
    ];

    for (case, cause, answering, expected) in cases {
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let checked = CheckedQuestion::ask(&context, Question { origin: cause, ..question_of(&SAVE) }, |_, _| Ok(())).expect("no question is open");

        // Act
        let outcome = checked.give(&context, answering, "save");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(checked.checks(), [("save", expected)], "case: {case}");
        assert_eq!(checked.answers(), [("save", expected)], "case: {case}");
    }
}

/// Covers QUESTION-070 and QUESTION-062: what a permission forbids is refused before the feature is asked, and with it on the feature decides.
#[test]
fn answer_question_when_the_agent_lacks_the_permission_should_say_so_before_the_feature_is_asked() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let checked = CheckedQuestion::ask(&context, question_of(&SAVE), refuse_all).expect("no question is open");
    let before = question_state(&context);
    let arguments = answer_arguments(&checked.id.to_string(), "dont-save");
    let answer_with = |names_on: BTreeSet<&'static str>| {
        context.update(|app| {
            CommandDispatcher::run_with_permissions(app, AGENT, names_on, |agent_app| CommandDispatcher::run(ANSWER_QUESTION, &arguments, agent_app))
        })
    };

    // Act
    let without = answer_with(BTreeSet::new());
    let checks_without = checked.checks();
    let with = answer_with(BTreeSet::from([DISCARD_UNSAVED_WORK.name]));

    // Assert
    assert!(matches!(&without, CommandOutcome::Failed { message } if message.contains(DISCARD_UNSAVED_WORK.name) && !message.contains(REASON)), "{without:?}");
    assert_eq!(checks_without, []);
    assert_eq!((with, checked.checks()), (refused(), vec![("dont-save", AGENT)]));
    assert_eq!(checked.answers(), []);
    assert_eq!(question_state(&context), before);
}

/// Covers QUESTION-070 and QUESTION-066: an agent's answer to a question for the user only never reaches the feature.
#[test]
fn answer_question_when_only_the_user_may_answer_should_refuse_an_agent_before_the_feature_is_asked() {
    for answer in ["enable-all", "cancel"] {
        // Arrange
        let context = TestAppContext::single();
        let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let checked = CheckedQuestion::ask(&context, question_of(&ENABLE_ALL), refuse_all).expect("no question is open");

        // Act
        let outcome = checked.give(&context, AGENT, answer);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains(USER_ONLY_REASON)), "{answer}: {outcome:?}");
        assert_eq!((checked.checks(), checked.answers()), (vec![], vec![]), "{answer}");
        assert!(is_question_open(&context), "{answer}");
    }
}

/// Covers QUESTION-070 and QUESTION-061: the feature is asked only about an answer that the open question has.
#[test]
fn answer_question_when_the_arguments_do_not_fit_the_open_question_should_fail_without_a_check() {
    // Arrange
    let context = TestAppContext::single();
    let _asked = AskedQuestions::register(&context).expect("nothing is registered yet");
    let labels = question_of(&SAVE).labels.into_iter().filter(|(answer, _)| *answer != "dont-save").collect();
    let checked = CheckedQuestion::ask(&context, Question { labels, ..question_of(&SAVE) }, refuse_all).expect("no question is open");
    let before = question_state(&context);
    let (id, later_id) = (checked.id.to_string(), (checked.id.get() + 1).to_string());
    let cases = [
        ("the number of another question", answer_arguments(&later_id, "save")),
        ("a number with a space", answer_arguments(&format!(" {id}"), "save")),
        ("no number", CommandArguments::default().with("answer", "save")),
        ("no answer", CommandArguments::default().with("question", id.as_str())),
        ("an answer that the kind does not have", answer_arguments(&id, "delete")),
        ("an answer that was left out of this question", answer_arguments(&id, "dont-save")),
        ("an argument the command does not take", answer_arguments(&id, "save").with("force", "true")),
    ];

    for (case, arguments) in cases {
        for origin in [CommandOrigin::User, AGENT] {
            // Act
            let outcome =
                context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(ANSWER_QUESTION, &arguments, origin_app)));
            context.run_until_parked();

            // Assert
            assert!(matches!(&outcome, CommandOutcome::Failed { message } if message != REASON), "case: {case}, {origin:?}: {outcome:?}");
            assert_eq!((checked.checks(), checked.answers()), (vec![], vec![]), "case: {case}, {origin:?}");
            assert_eq!(question_state(&context), before, "case: {case}, {origin:?}");
        }
    }
}

/// Covers QUESTION-070 and QUESTION-061: a feature that takes its question back while it is asked about an answer, and asks another one, does not get that
/// answer for the other one.
#[test]
fn answer_question_when_the_check_replaces_the_question_should_not_give_the_answer_to_the_new_one() {
    for verdict in [Ok(()), Err(REASON.to_owned())] {
        // Arrange
        let context = TestAppContext::single();
        let asked = AskedQuestions::register(&context).expect("nothing is registered yet");
        let (asked_by_check, returned) = (asked.clone(), verdict.clone());
        let checked = CheckedQuestion::ask(&context, question_of(&SAVE), move |_, app| {
            let open = QuestionService::check_none_open(app).expect_err("the question is still open while its answer is checked");
            let rustide_user_interface::QuestionError::AlreadyOpen { question, .. } = open else { return Err(open.to_string()) };
            QuestionService::withdraw(app, question);
            asked_by_check.ask("new", question_of(&SAVE), app).map_err(|error| error.to_string())?;
            returned.clone()
        })
        .expect("no question is open");

        // Act
        checked.give(&context, CommandOrigin::User, "save");

        // Assert
        assert_eq!(checked.answers().iter().map(|(answer, _)| *answer).collect::<Vec<_>>(), ["cancel"], "{verdict:?}: it was taken back, and answered once");
        assert_eq!(asked.answers(), [], "{verdict:?}");
        let state = question_state(&context);
        assert!(state.get("id").and_then(serde_json::Value::as_u64) > Some(checked.id.get()), "{verdict:?}: the new question is open: {state}");
    }
}
