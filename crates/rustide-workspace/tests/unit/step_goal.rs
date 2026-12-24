//! Unit tests for [`StepGoal`].

use rustide_debug_adapter::DebuggedThreadId;

use super::{StepCourse, StepGoal};
use crate::DebugStepKind::{Into, Out, Over};

/// Covers BREAKPOINT-082: a step that a breakpoint has interrupted goes back out of the calls that it had gone into, and ends where it would have ended.
#[test]
fn course_from_when_a_breakpoint_was_passed_should_lead_to_the_end_of_the_step() {
    // Arrange: the kind of the step, how deep it began, how deep it is now, and whether the program is at the start of a statement.
    let out = StepCourse::Take { kind: Out, is_way_back: true };
    let cases = [
        ((Over, 5, 7, true), out),
        ((Over, 5, 6, false), out),
        ((Over, 5, 5, true), StepCourse::Ended),
        ((Over, 5, 5, false), StepCourse::Take { kind: Over, is_way_back: false }),
        ((Over, 5, 4, true), StepCourse::Ended),
        ((Over, 5, 4, false), StepCourse::Ended),
        ((Into, 5, 6, true), out),
        ((Into, 5, 5, false), StepCourse::Take { kind: Into, is_way_back: false }),
        ((Into, 5, 5, true), StepCourse::Ended),
        ((Out, 5, 5, true), out),
        ((Out, 5, 6, false), out),
        ((Out, 5, 4, false), StepCourse::Ended),
        ((Out, 5, 4, true), StepCourse::Ended),
    ];

    for ((kind, begun_at, depth, is_at_statement), expected) in cases {
        let goal = StepGoal::new(kind, DebuggedThreadId::new(1), Some(begun_at));

        // Act
        let course = goal.course_from(Some(depth), is_at_statement);

        // Assert
        assert_eq!(course, expected, "kind: {kind:?}, begun at: {begun_at}, now at: {depth}, at a statement: {is_at_statement}");
    }
}

/// Covers BREAKPOINT-082: breakpoints are hit where a step ends at the start of a statement, but not where it has only come back to the caller.
#[test]
fn does_end_at_statement_when_the_step_has_come_back_to_the_caller_should_be_false() {
    // Arrange: the kind of the step, how deep it began, and how deep it has ended.
    let cases = [
        ((Over, Some(5), Some(5)), true),
        ((Into, Some(5), Some(6)), true),
        ((Over, Some(5), Some(4)), false),
        ((Out, Some(5), Some(4)), false),
        ((Out, None, None), false),
        ((Over, None, Some(4)), true),
    ];

    for ((kind, begun_at, depth), expected) in cases {
        // Act
        let is_at_statement = StepGoal::new(kind, DebuggedThreadId::new(1), begun_at).does_end_at_statement(depth);

        // Assert
        assert_eq!(is_at_statement, expected, "kind: {kind:?}, begun at: {begun_at:?}, ended at: {depth:?}");
    }
}

/// Covers BREAKPOINT-082: when it is not known how far the step had come, nothing is made up.
#[test]
fn course_from_when_a_depth_is_not_known_should_be_lost() {
    // Arrange
    let thread_id = DebuggedThreadId::new(1);

    // Act
    let courses = [StepGoal::new(Over, thread_id, None).course_from(Some(5), true), StepGoal::new(Over, thread_id, Some(5)).course_from(None, true)];

    // Assert
    assert_eq!(courses, [StepCourse::Lost, StepCourse::Lost]);
}
