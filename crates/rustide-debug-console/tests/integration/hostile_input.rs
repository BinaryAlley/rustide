//! Hostile-input tests for [`rustide_debug_console::ConsoleConversation`]: messages that neither the console host nor the startup hook sends
//! (DEBUGRUN-146, DEBUGRUN-148).

use rustide_debug_console::{ConsoleConversation, ConsoleError, ConsoleEvent, ConsoleGate, ConsoleSecret, MAXIMUM_GREETING_LENGTH, MAXIMUM_MESSAGE_LENGTH};

/// The secret of the host.
const HOST_SECRET: &str = "host-0a1b";

/// The secret of the hook.
const HOOK_SECRET: &str = "hook-2c3d";

/// A screen that is in order.
const SCREEN: &[u8] = b"{\"type\":\"screen\",\"lines\":[\"Name?\"]}\n";

/// What the hook says when it has moved the program.
const MOVED: &[u8] = b"{\"type\":\"moved\"}\n";

/// Returns the gate of a window with the two secrets.
fn gate() -> ConsoleGate {
    ConsoleGate::new(ConsoleSecret::new(HOST_SECRET.to_owned()), ConsoleSecret::new(HOOK_SECRET.to_owned()))
}

/// Returns the greeting with `secret`.
fn greeting(secret: &str) -> Vec<u8> {
    format!("{{\"type\":\"hello\",\"version\":1,\"secret\":\"{secret}\"}}\n").into_bytes()
}

/// Returns a conversation in which whoever has `secret` has greeted.
fn greeted(gate: &ConsoleGate, secret: &str) -> (ConsoleConversation, Result<Vec<ConsoleEvent>, ConsoleError>) {
    let mut conversation = gate.connect();
    let events = conversation.receive(&greeting(secret));
    (conversation, events)
}

/// Covers DEBUGRUN-146 and DEBUGRUN-148: whoever does not greet as it should is not let in.
#[test]
fn receive_when_the_greeting_is_wrong_should_return_the_matching_error() {
    // Arrange
    let cases: [(&str, Vec<u8>, ConsoleError); 13] = [
        ("an unknown secret", greeting("guessed"), ConsoleError::NotExpected),
        ("an empty secret", greeting(""), ConsoleError::NotExpected),
        ("the beginning of a secret", greeting("host-0a1"), ConsoleError::NotExpected),
        ("a secret with something behind", greeting("host-0a1b "), ConsoleError::NotExpected),
        ("a secret in capitals", greeting("HOST-0A1B"), ConsoleError::NotExpected),
        ("version 0", b"{\"type\":\"hello\",\"version\":0,\"secret\":\"host-0a1b\"}\n".to_vec(), ConsoleError::WrongVersion { version: 0 }),
        ("version 2", b"{\"type\":\"hello\",\"version\":2,\"secret\":\"host-0a1b\"}\n".to_vec(), ConsoleError::WrongVersion { version: 2 }),
        ("no version", b"{\"type\":\"hello\",\"secret\":\"host-0a1b\"}\n".to_vec(), ConsoleError::InvalidMessage),
        ("a screen", SCREEN.to_vec(), ConsoleError::UnexpectedMessage),
        ("a move", MOVED.to_vec(), ConsoleError::UnexpectedMessage),
        ("an empty line", b"\n".to_vec(), ConsoleError::InvalidMessage),
        ("the secret alone", b"host-0a1b\n".to_vec(), ConsoleError::InvalidMessage),
        ("no UTF-8", b"{\"type\":\"hello\",\"version\":1,\"secret\":\"\xff\"}\n".to_vec(), ConsoleError::InvalidMessage),
    ];

    for (case, bytes, expected) in cases {
        let gate = gate();
        let mut conversation = gate.connect();

        // Act
        let result = conversation.receive(&bytes);

        // Assert
        assert_eq!(result, Err(expected), "case: {case}");
    }
}

/// Covers DEBUGRUN-148 with DEBUGRUN-147: after the greeting each side says only what is its own, in its order.
#[test]
fn receive_when_a_later_message_is_wrong_should_return_the_matching_error() {
    // Arrange
    let not_moved = b"{\"type\":\"notMoved\",\"step\":\"other\",\"systemError\":null}\n".to_vec();
    let cases: [(&str, &str, Vec<u8>, ConsoleError); 13] = [
        ("a second greeting", HOST_SECRET, greeting(HOST_SECRET), ConsoleError::UnexpectedMessage),
        ("the greeting of the other", HOST_SECRET, greeting(HOOK_SECRET), ConsoleError::UnexpectedMessage),
        ("a move told by the host", HOST_SECRET, MOVED.to_vec(), ConsoleError::UnexpectedMessage),
        ("no move told by the host", HOST_SECRET, not_moved.clone(), ConsoleError::UnexpectedMessage),
        ("a screen told by the hook", HOOK_SECRET, SCREEN.to_vec(), ConsoleError::UnexpectedMessage),
        ("a second move", HOOK_SECRET, [MOVED, MOVED].concat(), ConsoleError::UnexpectedMessage),
        ("moved and not moved", HOOK_SECRET, [MOVED, &not_moved].concat(), ConsoleError::UnexpectedMessage),
        ("a message of Rustide", HOST_SECRET, b"{\"type\":\"ended\",\"exitCode\":0,\"closes\":true}\n".to_vec(), ConsoleError::InvalidMessage),
        ("the process, which Rustide tells", HOST_SECRET, b"{\"type\":\"running\",\"processId\":4711}\n".to_vec(), ConsoleError::InvalidMessage),
        ("an unknown field", HOST_SECRET, b"{\"type\":\"screen\",\"lines\":[],\"title\":\"x\"}\n".to_vec(), ConsoleError::InvalidMessage),
        ("a wrong type", HOST_SECRET, b"{\"type\":\"screen\",\"lines\":\"Name?\"}\n".to_vec(), ConsoleError::InvalidMessage),
        ("two messages in one line", HOOK_SECRET, b"{\"type\":\"moved\"}{\"type\":\"moved\"}\n".to_vec(), ConsoleError::InvalidMessage),
        ("no UTF-8", HOST_SECRET, b"{\"type\":\"screen\",\"lines\":[\"\xc3\x28\"]}\n".to_vec(), ConsoleError::InvalidMessage),
    ];

    for (case, secret, bytes, expected) in cases {
        let gate = gate();
        let (mut conversation, greeted_events) = greeted(&gate, secret);

        // Act
        let result = conversation.receive(&bytes);

        // Assert
        assert_eq!(greeted_events.map(|events| events.len()), Ok(1), "case: {case}: the greeting was not taken");
        assert_eq!(result, Err(expected), "case: {case}");
    }
}

/// Covers DEBUGRUN-148: a line that does not end is given up as soon as it is too long, not when it ends, so that it cannot fill the memory. A stranger gets
/// far less than the host.
#[test]
fn receive_when_a_line_never_ends_should_give_up_at_the_limit() {
    // Arrange
    let piece = [b'x'; 512];
    let cases = [("before the greeting", None, MAXIMUM_GREETING_LENGTH), ("after it", Some(HOST_SECRET), MAXIMUM_MESSAGE_LENGTH)];

    for (case, secret, limit) in cases {
        let gate = gate();
        let mut conversation = secret.map_or_else(|| gate.connect(), |shown| greeted(&gate, shown).0);
        let mut given = 0;

        // Act
        let error = loop {
            let result = conversation.receive(&piece);
            given += piece.len();
            if result.is_err() || given > limit + piece.len() {
                break result;
            }
        };

        // Assert
        assert_eq!(error, Err(ConsoleError::TooLong { limit }), "case: {case}, after {given} bytes");
        assert!(given > limit, "case: {case}: given up after {given} bytes already");
    }
}

/// Covers DEBUGRUN-148: the longest screen that is allowed is taken.
#[test]
fn receive_when_a_message_is_as_long_as_it_may_be_should_take_it() {
    // Arrange
    let gate = gate();
    let (mut conversation, _) = greeted(&gate, HOST_SECRET);
    let (before, after) = ("{\"type\":\"screen\",\"lines\":[\"", "\"]}");
    let text = "x".repeat(MAXIMUM_MESSAGE_LENGTH - before.len() - after.len());

    // Act
    let result = conversation.receive(format!("{before}{text}{after}\n").as_bytes());

    // Assert
    assert!(matches!(result.as_deref(), Ok([ConsoleEvent::ScreenChanged(_)])), "not taken: {:?}", result.map(|events| events.len()));
}

/// Covers DEBUGRUN-148: nothing is read any more after something wrong, neither behind it in the same piece nor later.
#[test]
fn receive_when_something_was_wrong_before_should_take_nothing_any_more() {
    // Arrange
    let gate = gate();
    let (mut conversation, _) = greeted(&gate, HOST_SECRET);

    // Act
    let wrong = conversation.receive(&[b"nonsense\n", SCREEN].concat());
    let later = conversation.receive(SCREEN);
    let end = conversation.finish();

    // Assert
    assert_eq!(wrong, Err(ConsoleError::InvalidMessage));
    assert_eq!(later, Err(ConsoleError::InvalidMessage));
    assert_eq!(end, Err(ConsoleError::InvalidMessage));
}

/// Covers DEBUGRUN-148: a connection that ends in the middle of a line has told nothing with it.
#[test]
fn finish_when_a_message_was_cut_off_should_return_cut_off() {
    // Arrange
    let whole = greeting(HOST_SECRET);
    let without_line_feed = whole.len() - 1;
    let gate = gate();

    for length in [1, without_line_feed] {
        let mut conversation = gate.connect();
        let (cut, _) = whole.split_at(length);
        let told = conversation.receive(cut);

        // Act
        let end = conversation.finish();

        // Assert
        assert_eq!(told, Ok(Vec::new()), "{length} bytes");
        assert_eq!(end, Err(ConsoleError::CutOff), "{length} bytes");
    }
}

/// Covers DEBUGRUN-146: each secret counts once, for one connection, and a stranger who guesses wrong uses up neither.
#[test]
fn receive_when_a_secret_was_used_should_let_nobody_in_with_it_again() {
    for secret in [HOST_SECRET, HOOK_SECRET] {
        // Arrange
        let gate = gate();
        let (_, strange) = greeted(&gate, "guessed");
        let (_first, let_in) = greeted(&gate, secret);

        // Act
        let (_, again) = greeted(&gate, secret);

        // Assert
        assert_eq!(strange, Err(ConsoleError::NotExpected), "{secret}");
        assert_eq!(let_in.map(|events| events.len()), Ok(1), "{secret}");
        assert_eq!(again, Err(ConsoleError::NotExpected), "{secret}");
    }
}

/// Covers DEBUGRUN-146: when the hook was given up or the session has ended, the secret of the hook is worth nothing any more. The host goes on, because its
/// window may still wait for Enter.
#[test]
fn receive_when_the_gate_is_closed_to_the_hook_should_let_no_hook_in_and_keep_the_host() {
    // Arrange
    let gate = gate();
    let (mut host, _) = greeted(&gate, HOST_SECRET);

    // Act
    gate.close_to_hook();
    let (_, hook) = greeted(&gate, HOOK_SECRET);
    let shown = host.receive(SCREEN);

    // Assert
    assert_eq!(hook, Err(ConsoleError::NotExpected));
    assert_eq!(shown.map(|events| events.len()), Ok(1));
}

/// Covers DEBUGRUN-146 and DEBUGRUN-149: why a connection was closed goes into logs, the Output and a state that needs no permission, so it repeats nothing of
/// what was sent.
#[test]
fn receive_when_a_message_is_wrong_should_repeat_nothing_of_it_in_the_error() {
    // Arrange
    let word = "password-7413";
    let messages = [
        greeting(word),
        format!("{{\"type\":\"{word}\"}}\n").into_bytes(),
        format!("{{\"type\":\"hello\",\"version\":\"{word}\",\"secret\":\"x\"}}\n").into_bytes(),
        format!("{{\"type\":\"screen\",\"lines\":[],\"{word}\":1}}\n").into_bytes(),
    ];

    for message in messages {
        let gate = gate();

        // Act
        let result = gate.connect().receive(&message);

        // Assert
        let error = result.expect_err("none of the messages is a greeting that is let in");
        assert!(!format!("{error} {error:?}").contains(word), "repeated: {error:?}");
    }
}
