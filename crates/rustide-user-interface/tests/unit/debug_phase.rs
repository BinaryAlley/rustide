//! Unit tests for [`DebugPhase`].

use super::DebugPhase;

/// Covers DEBUGRUN-076: each phase has the word of the state `debug.session`, and only `stopped` is no session.
#[test]
fn name_and_is_session_when_asked_of_each_phase_should_tell_its_word_and_whether_there_is_a_session() {
    // Arrange
    let phases = [DebugPhase::Stopped, DebugPhase::Starting, DebugPhase::Running, DebugPhase::Paused];

    // Act
    let told = phases.map(|phase| (phase.name(), phase.is_session()));

    // Assert
    assert_eq!(told, [("stopped", false), ("starting", true), ("running", true), ("paused", true)]);
}
