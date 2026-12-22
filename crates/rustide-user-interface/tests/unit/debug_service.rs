//! Unit tests for the words and values that [`DebugService`](crate::DebugService) makes of a session; the service itself is tested with the shell's
//! states in `tests/integration/debug_service.rs`.

use rustide_debug_adapter::PauseReason;
use rustide_workspace::DebugSessionEnd;
use serde_json::json;

use crate::debug_service::{as_clause, as_sentence, last_end_state, pause_reason_name};

#[test]
fn as_sentence_when_given_words_should_begin_with_a_capital_letter_and_end_with_a_full_stop() {
    // Arrange
    let cases = [
        ("the debugger's process ended", "The debugger's process ended."),
        ("  The debugger could not start the program: Shop.App.dll was not found.  ", "The debugger could not start the program: Shop.App.dll was not found."),
        ("is anybody there?", "Is anybody there?"),
        ("", "."),
    ];

    for (reason, expected) in cases {
        // Act
        let sentence = as_sentence(reason);

        // Assert
        assert_eq!(sentence, expected, "reason: {reason}");
    }
}

#[test]
fn as_clause_when_given_a_sentence_should_begin_with_a_small_letter_and_end_without_a_full_stop() {
    // Arrange
    let cases = [
        ("The debugger could not start the program: Shop.App.dll was not found.", "the debugger could not start the program: Shop.App.dll was not found"),
        ("no answer to the request launch within 20s", "no answer to the request launch within 20s"),
        ("", ""),
    ];

    for (reason, expected) in cases {
        // Act
        let clause = as_clause(reason);

        // Assert
        assert_eq!(clause, expected, "reason: {reason}");
    }
}

/// Covers DEBUGRUN-076: the reasons of a pause by the words of the state, of which `break` is the one that the debugger calls `pause`.
#[test]
fn pause_reason_name_when_called_should_return_the_word_of_the_state_for_each_reason() {
    // Arrange
    let cases = [
        (PauseReason::Step, "step"),
        (PauseReason::Breakpoint, "breakpoint"),
        (PauseReason::Exception, "exception"),
        (PauseReason::Requested, "break"),
        (PauseReason::Entry, "entry"),
    ];

    for (reason, expected) in cases {
        // Act
        let name = pause_reason_name(reason);

        // Assert
        assert_eq!(name, expected);
    }
}

/// Covers DEBUGRUN-076: `lastEnd` holds the exit code only for a program that ended by itself, and only when the debugger told one; the reason, as a
/// sentence, only for a debugger that failed; and there is none for a debugger that was never started.
#[test]
fn last_end_state_when_called_should_hold_the_fields_of_each_way_to_end() {
    // Arrange
    let cases = [
        (DebugSessionEnd::Exited { exit_code: Some(3) }, Some(json!({"startNumber": 5, "how": "exited", "exitCode": 3}))),
        (DebugSessionEnd::Exited { exit_code: None }, Some(json!({"startNumber": 5, "how": "exited"}))),
        (DebugSessionEnd::Stopped, Some(json!({"startNumber": 5, "how": "stopped"}))),
        (
            DebugSessionEnd::DebuggerFailed { reason: "the debugger's process ended".to_owned() },
            Some(json!({"startNumber": 5, "how": "debuggerFailed", "reason": "The debugger's process ended."})),
        ),
        (DebugSessionEnd::DebuggerNotStarted { reason: "the debugger could not be started".to_owned() }, None),
    ];

    for (end, expected) in cases {
        // Act
        let last_end = last_end_state(5, &end);

        // Assert
        assert_eq!(last_end, expected, "end: {end:?}");
    }
}
