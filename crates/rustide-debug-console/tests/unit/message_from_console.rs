//! Unit tests for [`MessageFromConsole`].

use proptest::{collection, option, prelude::*};

use crate::{ConsoleSecret, HookStep, MessageFromConsole};

/// Returns a strategy for every kind of message.
fn message() -> impl Strategy<Value = MessageFromConsole> {
    let step = prop_oneof![Just(HookStep::LeaveConsole), Just(HookStep::JoinConsole), Just(HookStep::OpenStreams), Just(HookStep::Other)];
    prop_oneof![
        (0..=u32::MAX, "\\PC{0,64}").prop_map(|(version, secret)| MessageFromConsole::Hello { version, secret: ConsoleSecret::new(secret) }),
        collection::vec("\\PC{0,32}", 0..=8).prop_map(|lines| MessageFromConsole::Screen { lines }),
        Just(MessageFromConsole::Moved {}),
        (step, option::of(0..=u32::MAX)).prop_map(|(step, system_error)| MessageFromConsole::NotMoved { step, system_error }),
    ]
}

/// Covers DEBUGRUN-147.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let not_moved = |step, system_error| MessageFromConsole::NotMoved { step, system_error };
    let cases = [
        (MessageFromConsole::Hello { version: 1, secret: ConsoleSecret::new("0a1b".to_owned()) }, r#"{"type":"hello","version":1,"secret":"0a1b"}"#),
        (MessageFromConsole::Screen { lines: vec!["Name?".to_owned(), "\"é\"".to_owned()] }, r#"{"type":"screen","lines":["Name?","\"é\""]}"#),
        (MessageFromConsole::Moved {}, r#"{"type":"moved"}"#),
        (not_moved(HookStep::LeaveConsole, None), r#"{"type":"notMoved","step":"leaveConsole","systemError":null}"#),
        (not_moved(HookStep::JoinConsole, Some(5)), r#"{"type":"notMoved","step":"joinConsole","systemError":5}"#),
        (not_moved(HookStep::OpenStreams, Some(2)), r#"{"type":"notMoved","step":"openStreams","systemError":2}"#),
        (not_moved(HookStep::Other, None), r#"{"type":"notMoved","step":"other","systemError":null}"#),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers DEBUGRUN-147: an unknown field or type makes a message invalid.
#[test]
fn deserialize_when_json_has_an_unknown_field_or_type_should_fail() {
    // Arrange
    let cases = [
        r#"{"type":"hello","version":1,"secret":"0a1b","extra":1}"#,
        r#"{"type":"screen","lines":[],"extra":1}"#,
        r#"{"type":"moved","extra":1}"#,
        r#"{"type":"notMoved","step":"other","systemError":null,"extra":1}"#,
        r#"{"type":"notMoved","step":"elsewhere","systemError":null}"#,
        r#"{"type":"typed","text":"yes"}"#,
        r#"{"version":1,"secret":"0a1b"}"#,
    ];

    for json in cases {
        // Act
        let result = serde_json::from_str::<MessageFromConsole>(json);

        // Assert
        assert!(result.is_err(), "taken: {json}");
    }
}

proptest! {
    #[test]
    fn deserialize_when_given_a_serialized_message_should_return_the_same_message(message in message()) {
        // Arrange
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Act
        let round_tripped: MessageFromConsole = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert!(!json.contains('\n'), "a message is one line: {}", json);
        prop_assert_eq!(round_tripped, message);
    }
}
