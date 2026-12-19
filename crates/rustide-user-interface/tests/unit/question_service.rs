//! Unit tests for [`QuestionService`].

use gpui::TestAppContext;
use rustide_commands::{AgentPermission, CommandOrigin};
use serde_json::{Value, json};

use crate::{DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, Question, QuestionAnswer, QuestionKind, QuestionService, StatePart};

/// The answers of the kinds of these tests: one that needs two permissions, one that needs one, and one that never needs any.
const ANSWERS: &[QuestionAnswer] = &[
    QuestionAnswer { id: "save", permissions: &[&EXIT_RUSTIDE], is_default: true, is_way_out: false },
    QuestionAnswer { id: "dont-save", permissions: &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE], is_default: false, is_way_out: false },
    QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true },
];

/// A case: its name, the permissions that are on, why only the user may answer, if so, and whether an agent may give each answer.
type AnswerCase = (&'static str, &'static [&'static AgentPermission], Option<&'static str>, [bool; 3]);

/// Covers QUESTION-060, QUESTION-062 and QUESTION-066: whether an agent may give an answer now follows the permissions that are on. Only code inside this crate
/// can say which are, until there are settings (ADR 0006, point 9).
#[test]
fn state_when_permissions_are_on_should_say_which_answers_an_agent_may_give_now() {
    // Arrange
    let cases: [AnswerCase; 6] = [
        ("none is on", &[], None, [false, false, true]),
        ("one of two is on", &[&DISCARD_UNSAVED_WORK], None, [false, false, true]),
        ("the other is on", &[&EXIT_RUSTIDE], None, [true, false, true]),
        ("both are on", &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE], None, [true, true, true]),
        ("only the user may answer", &[], Some("Only the user can."), [false, false, false]),
        ("only the user may answer, whatever is on", &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE], Some("Only the user can."), [false, false, false]),
    ];

    for (case, permissions_on, user_only, expected) in cases {
        let context = TestAppContext::single();
        let kind = QuestionKind { id: "test.kind", description: "d", answers: ANSWERS, user_only };
        let question = Question {
            kind: kind.id,
            origin: CommandOrigin::User,
            title: "t".into(),
            text: "q".into(),
            items: Vec::new(),
            note: None,
            labels: ANSWERS.iter().map(|answer| (answer.id, answer.id.into())).collect(),
        };
        context.update(|app| QuestionService::register(app, kind)).expect("the kind is new and valid");
        context.update(|app| QuestionService::ask(app, question, |_, _| {})).expect("no question is open");

        // Act
        let state = context.read(|app| QuestionService::state(app, StatePart::default(), &|permission| permissions_on.contains(&permission)));

        // Assert
        let can_agent_give: Vec<Option<&Value>> =
            state.get("answers").and_then(Value::as_array).into_iter().flatten().map(|answer| answer.get("canAgentGive")).collect();
        assert_eq!(can_agent_give, expected.map(Value::Bool).iter().map(Some).collect::<Vec<_>>(), "case: {case}");
        assert_eq!(state.pointer("/answers/1/permissions"), Some(&json!(["Discard Unsaved Work", "Exit Rustide"])), "case: {case}");
    }
}
