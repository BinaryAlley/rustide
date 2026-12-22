//! Unit tests for [`DebugSessionState`].

use rustide_debug_adapter::PauseReason;

use crate::{DebugSessionEnd, DebugSessionState};

/// Covers DEBUGRUN-076: the words for the states, and that an ended session is called stopped, as no session is.
#[test]
fn name_when_called_should_return_the_word_for_each_state() {
    // Arrange
    let cases = [
        (DebugSessionState::Starting, "starting"),
        (DebugSessionState::Running, "running"),
        (DebugSessionState::Paused { reason: PauseReason::Step, thread_id: None, text: None }, "paused"),
        (DebugSessionState::Ended(DebugSessionEnd::Stopped), "stopped"),
        (DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(0) }), "stopped"),
        (DebugSessionState::Ended(DebugSessionEnd::DebuggerNotStarted { reason: "the debugger is not installed".to_owned() }), "stopped"),
    ];

    for (state, expected) in cases {
        // Act
        let name = state.name();

        // Assert
        assert_eq!(name, expected, "state: {state:?}");
    }
}
