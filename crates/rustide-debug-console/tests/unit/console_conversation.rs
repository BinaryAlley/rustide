//! Unit tests for [`ConsoleConversation`].

use crate::{ConsoleEvent, ConsoleGate, ConsoleScreen, ConsoleSecret, HookStep};

/// The secret of the host.
const HOST_SECRET: &str = "host-0a1b";

/// The secret of the hook.
const HOOK_SECRET: &str = "hook-2c3d";

/// What the host says: the greeting and two screens.
const HOST_LINES: &str = "{\"type\":\"hello\",\"version\":1,\"secret\":\"host-0a1b\"}\n{\"type\":\"screen\",\"lines\":[\"Name?\"]}\n{\"type\":\"screen\",\"lines\":[\"Name?\",\"Zoë\"]}\n";

/// Returns the gate of a window with the two secrets.
fn gate() -> ConsoleGate {
    ConsoleGate::new(ConsoleSecret::new(HOST_SECRET.to_owned()), ConsoleSecret::new(HOOK_SECRET.to_owned()))
}

/// Returns the screen that shows `lines`.
fn screen(lines: &[&str]) -> ConsoleEvent {
    ConsoleEvent::ScreenChanged(ConsoleScreen::from_lines(lines.iter().copied().map(str::to_owned).collect()))
}

/// Covers DEBUGRUN-147: the bytes tell the same wherever they are cut, also in the middle of a character.
#[test]
fn receive_when_the_host_speaks_should_tell_the_same_however_the_bytes_are_cut() {
    for piece_length in [1, 2, 7, HOST_LINES.len()] {
        // Arrange
        let gate = gate();
        let mut conversation = gate.connect();

        // Act
        let received: Result<Vec<_>, _> = HOST_LINES.as_bytes().chunks(piece_length).map(|piece| conversation.receive(piece)).collect();
        let end = conversation.finish();

        // Assert
        let events: Vec<ConsoleEvent> = received.expect("everything is in order").into_iter().flatten().collect();
        assert_eq!(events, [ConsoleEvent::HostGreeted, screen(&["Name?"]), screen(&["Name?", "Zoë"])], "pieces of {piece_length}");
        assert_eq!(end, Ok(()), "pieces of {piece_length}");
    }
}

/// Covers DEBUGRUN-147: the hook says one thing after its greeting.
#[test]
fn receive_when_the_hook_speaks_should_tell_whether_the_program_was_moved() {
    // Arrange
    let not_moved = ConsoleEvent::ProgramNotMoved { step: HookStep::JoinConsole, system_error: Some(5) };
    let cases = [(r#"{"type":"moved"}"#, ConsoleEvent::ProgramMoved), (r#"{"type":"notMoved","step":"joinConsole","systemError":5}"#, not_moved)];

    for (line, expected) in cases {
        let gate = gate();
        let mut conversation = gate.connect();
        let bytes = format!("{{\"type\":\"hello\",\"version\":1,\"secret\":\"{HOOK_SECRET}\"}}\n{line}\n");

        // Act
        let events = conversation.receive(bytes.as_bytes());

        // Assert
        assert_eq!(events, Ok(vec![ConsoleEvent::HookGreeted, expected]));
        assert_eq!(conversation.finish(), Ok(()));
    }
}
