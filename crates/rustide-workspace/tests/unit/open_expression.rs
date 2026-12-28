//! Unit tests for [`OpenExpression`] (specs/debugger/immediate.md, IMMEDIATE-005).

use rustide_debug_adapter::{AdapterResponse, DebugAdapterError, DebuggedVariable, EvaluatedValue, VariableSetId};

use super::{ExpressionProgress, OpenExpression, is_of_the_request_alone};
use crate::ExpressionAnswer;

/// Returns an evaluation that waits for its first answer, or for the members of `value`.
fn open(value: Option<EvaluatedValue>) -> OpenExpression {
    OpenExpression { number: 1, evaluation: 1, sequence: 7, value }
}

/// Returns a value called `gates` that says it has `named_count` members.
fn gates(named_count: Option<u64>) -> EvaluatedValue {
    EvaluatedValue { text: "Count = 3".to_owned(), type_name: None, members: VariableSetId::from_reference(4), named_count }
}

/// Returns `count` members.
fn members(count: usize) -> Vec<DebuggedVariable> {
    let member = |index: usize| DebuggedVariable {
        name: format!("[{index}]"),
        value: "3".to_owned(),
        type_name: "int".to_owned(),
        evaluate_name: format!("gates[{index}]"),
        members: None,
        named_count: None,
    };
    (0..count).map(member).collect()
}

/// Returns the refusal of the debugger that says `message`.
fn refusal(message: &str) -> DebugAdapterError {
    DebugAdapterError::RequestRefused { command: "evaluate".to_owned(), message: message.to_owned() }
}

/// Covers IMMEDIATE-005: a value without members is there at once, for one with members these are asked for, and the words of a refusal stay as they are.
#[test]
fn take_when_the_first_answer_comes_should_end_the_evaluation_or_need_the_members() {
    // Arrange
    let plain = EvaluatedValue { text: "4".to_owned(), type_name: None, members: None, named_count: None };
    let words = "error CS0103: The name 'x'\r\n\tdoes not exist";
    let unreadable = |reason: &str| ExpressionProgress::Done(ExpressionAnswer::Unreadable { reason: reason.to_owned() });
    let cases = [
        (
            Ok(AdapterResponse::Value(plain)),
            ExpressionProgress::Done(ExpressionAnswer::Value { text: "4".to_owned(), members: Ok(Vec::new()), other_count: 0 }),
        ),
        (Ok(AdapterResponse::Value(gates(Some(3)))), ExpressionProgress::NeedsMembers(VariableSetId::from_reference(4).expect("four is a reference"))),
        (Ok(AdapterResponse::Done), unreadable("The debugger gave no value.")),
        (Err(refusal(words)), ExpressionProgress::Done(ExpressionAnswer::Refused { words: words.to_owned() })),
        (Err(DebugAdapterError::MessageTooLarge { length: 17_000_000, maximum: 16_777_216 }), unreadable("The answer of the debugger is too long to show.")),
        (Err(DebugAdapterError::MessageNestedTooDeeply { maximum: 128 }), unreadable("The answer of the debugger is nested too deeply to show.")),
        (Err(DebugAdapterError::RequestCancelled), unreadable("The debugger gave no answer: the request was cancelled because its answer is no longer wanted")),
    ];

    for (result, expected) in cases {
        // Act
        let progress = open(None).take(result);

        // Assert
        assert_eq!(progress, expected);
    }
}

/// Covers IMMEDIATE-005: at most 100 members are kept, and the number of the others is that of all the others, whether the debugger says how many there are or
/// lists more than it was asked for. Without members the value stands with the reason.
#[test]
fn take_when_the_members_come_should_keep_a_hundred_and_count_the_others() {
    // Arrange
    let cases = [
        (gates(Some(3)), members(3), 3, 0),
        (gates(Some(250)), members(100), 100, 150),
        (gates(None), members(130), 100, 30),
        (gates(Some(1)), members(2), 2, 0),
    ];

    for (value, listed, shown, others) in cases {
        // Act
        let progress = open(Some(value)).take(Ok(AdapterResponse::Variables(listed)));

        // Assert
        let expected = ExpressionAnswer::Value { text: "Count = 3".to_owned(), members: Ok(members(shown)), other_count: others };
        assert_eq!(progress, ExpressionProgress::Done(expected));
    }
    for (result, reason) in [
        (Err(refusal("no\npears")), "The debugger could not list the members: no pears"),
        (Ok(AdapterResponse::Done), "The debugger did not list the members."),
    ] {
        let progress = open(Some(gates(None))).take(result);
        let expected = ExpressionAnswer::Value { text: "Count = 3".to_owned(), members: Err(reason.to_owned()), other_count: 0 };
        assert_eq!(progress, ExpressionProgress::Done(expected));
    }
}

/// Covers IMMEDIATE-005 with AGENTS.md rule 30: as many members as were asked for, of a value whose debugger does not say how many it has, can be all or not.
/// With one less they are all, and so are they when the debugger says so.
#[test]
fn take_when_the_number_of_members_is_not_told_should_leave_open_whether_there_are_more() {
    // Arrange
    let text = || "Count = 3".to_owned();
    let all = |count: usize| ExpressionAnswer::Value { text: text(), members: Ok(members(count)), other_count: 0 };
    let cases = [(None, 99, all(99)), (None, 100, ExpressionAnswer::ValueWithMore { text: text(), members: members(100) }), (Some(100), 100, all(100))];

    for (told, listed, expected) in cases {
        // Act
        let progress = open(Some(gates(told))).take(Ok(AdapterResponse::Variables(members(listed))));

        // Assert
        assert_eq!(progress, ExpressionProgress::Done(expected), "{told:?}, {listed}");
    }
}

/// Covers DEBUGRUN-026: a refusal and an answer that cannot be read say something of the request alone, a debugger that stopped does not.
#[test]
fn is_of_the_request_alone_when_the_debugger_stopped_should_return_false() {
    // Arrange
    let stopped = Err(DebugAdapterError::AdapterStopped { reason: "gone".to_owned() });

    // Act
    let told =
        [Ok(AdapterResponse::Done), Err(refusal("no")), stopped, Err(DebugAdapterError::RequestCancelled)].map(|result| is_of_the_request_alone(&result));

    // Assert
    assert_eq!(told, [true, true, false, false]);
}
