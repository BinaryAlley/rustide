//! Unit tests for [`MessageToConsoleHost`].

use proptest::{option, prelude::*};

use crate::MessageToConsoleHost;

/// Returns a strategy for every kind of message.
fn message() -> impl Strategy<Value = MessageToConsoleHost> {
    prop_oneof![
        (0..=u32::MAX, "\\PC{0,64}").prop_map(|(version, title)| MessageToConsoleHost::Welcome { version, title }),
        (0..=u32::MAX).prop_map(|process_id| MessageToConsoleHost::Running { process_id }),
        (option::of(any::<i64>()), any::<bool>()).prop_map(|(exit_code, closes)| MessageToConsoleHost::Ended { exit_code, closes }),
    ]
}

/// Covers DEBUGRUN-147.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (MessageToConsoleHost::Welcome { version: 1, title: "C:\\Shop.exe".to_owned() }, r#"{"type":"welcome","version":1,"title":"C:\\Shop.exe"}"#),
        (MessageToConsoleHost::Ended { exit_code: Some(3), closes: false }, r#"{"type":"ended","exitCode":3,"closes":false}"#),
        (MessageToConsoleHost::Ended { exit_code: None, closes: true }, r#"{"type":"ended","exitCode":null,"closes":true}"#),
    ];

    for (message, expected) in cases {
        // Act
        let json = serde_json::to_string(&message).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers DEBUGRUN-147 and DEBUGRUN-149: an unknown field or type makes a message invalid, and there is none that types into the window.
#[test]
fn deserialize_when_json_has_an_unknown_field_or_type_should_fail() {
    // Arrange
    let cases = [
        r#"{"type":"welcome","version":1,"title":"Shop","extra":1}"#,
        r#"{"type":"ended","exitCode":3,"closes":false,"extra":1}"#,
        r#"{"type":"input","text":"yes"}"#,
        r#"{"type":"type","text":"yes"}"#,
    ];

    for json in cases {
        // Act
        let result = serde_json::from_str::<MessageToConsoleHost>(json);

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
        let round_tripped: MessageToConsoleHost = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, message);
    }
}
