//! Unit tests for [`DebugPhase`].

use crate::DebugPhase;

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

/// Covers DEBUGRUN-002: the title says that the program runs from the beginning of a session, and that it is being debugged while it is paused.
#[test]
fn title_words_when_asked_of_each_phase_should_tell_running_until_the_program_is_paused() {
    // Arrange
    let phases = [DebugPhase::Stopped, DebugPhase::Starting, DebugPhase::Running, DebugPhase::Paused];

    // Act
    let words = phases.map(DebugPhase::title_words);

    // Assert
    assert_eq!(words, [None, Some("Running"), Some("Running"), Some("Debugging")]);
}
