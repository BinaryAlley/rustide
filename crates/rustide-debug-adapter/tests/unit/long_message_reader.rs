//! Unit tests for [`LongMessageReader`].

use proptest::{collection::vec, prelude::*};
use serde_json::{Map, Value, json};

use crate::{DebugAdapterError, long_message::LongMessage, long_message_reader::LongMessageReader};

/// Returns what a reader makes of `message` when it comes in pieces of `piece_length` bytes.
fn read_in_pieces(message: &[u8], piece_length: usize) -> Result<LongMessage, DebugAdapterError> {
    let mut reader = LongMessageReader::new();
    for piece in message.chunks(piece_length) {
        reader.take(piece)?;
    }
    reader.finish()
}

/// Covers DEBUGRUN-026: only the top level of the message counts, wherever its fields stand there and wherever a piece ends.
#[test]
fn finish_when_the_message_tells_what_it_is_should_return_it() {
    // Arrange
    let answer = LongMessage::Answer { request_sequence: 7 };
    let event = |name: &str| LongMessage::Event { name: Some(name.to_owned()) };
    let cases = [
        ("an answer", r#"{"seq":1,"type":"response","request_seq":7,"body":{}}"#, answer.clone()),
        ("the number at the very end", r#"{"type":"response","request_seq":7}"#, answer.clone()),
        ("white space", "\r\n\t { \"type\" : \"response\" , \"request_seq\" : 7 } \n", answer.clone()),
        ("a text that looks like fields", r#"{"body":"\",\"type\":\"event\",\\","type":"response","request_seq":7}"#, answer.clone()),
        ("nested fields", r#"{"body":[{"type":"event","x":"]}\"","y":[[]]}],"type":"response","request_seq":7}"#, answer.clone()),
        ("other values", r#"{"a":null,"b":-1.5e3,"c":true,"d":[],"e":{},"f":"","type":"response","request_seq":7}"#, answer.clone()),
        ("another name with an escape", r#"{"typ\u0065s":"event","type":"response","request_seq":7}"#, answer),
        ("an event", r#"{"type":"event","event":"stopped"}"#, event("stopped")),
        ("an event whose name has an escape", r#"{"event":"sto\u0070ped","type":"event"}"#, event("stopped")),
        ("an event without a name", r#"{"type":"event"}"#, LongMessage::Event { name: None }),
        ("an event with a number for a name", r#"{"type":"event","event":7}"#, LongMessage::Event { name: None }),
    ];

    for (case, message, expected) in cases {
        for piece_length in 1..=message.len() {
            // Act
            let read = read_in_pieces(message.as_bytes(), piece_length);

            // Assert
            assert_eq!(read, Ok(expected.clone()), "case: {case}, pieces of {piece_length}");
        }
    }
}

/// Covers DEBUGRUN-026: a very long name of an event is not kept.
#[test]
fn finish_when_the_name_of_the_event_is_very_long_should_return_the_event_without_it() {
    // Arrange
    let message = json!({"type": "event", "event": "a".repeat(1_000_000)}).to_string();

    // Act
    let read = read_in_pieces(message.as_bytes(), 8_192);

    // Assert
    assert_eq!(read, Ok(LongMessage::Event { name: None }));
}

/// Covers DEBUGRUN-026: what lies behind the kind and the number is not checked for being valid.
#[test]
fn finish_when_the_message_is_not_valid_behind_its_kind_should_return_what_it_told() {
    // Arrange
    let cases = [
        ("nothing more", r#"{"type":"response","request_seq":7,"#),
        ("no name", r#"{"type":"response","request_seq":7,nonsense"#),
        ("no colon", r#"{"type":"response","request_seq":7,"body" "text"}"#),
        ("no value", r#"{"type":"response","request_seq":7,"body":}"#),
        ("a text without an end", r#"{"type":"response","request_seq":7,"body":"text"#),
        ("another message behind it", r#"{"type":"response","request_seq":7}{"type":"event","request_seq":8}"#),
    ];

    for (case, message) in cases {
        // Act
        let read = read_in_pieces(message.as_bytes(), 3);

        // Assert
        assert_eq!(read, Ok(LongMessage::Answer { request_sequence: 7 }), "case: {case}");
    }
}

/// Covers DEBUGRUN-026: a message that does not tell plainly what it is, tells it twice, or is a request, is the debugger breaking down.
#[test]
fn finish_when_the_message_does_not_tell_plainly_what_it_is_should_return_malformed_message() {
    let cases = [
        ("nothing", ""),
        ("no message", "7"),
        ("no fields", "{}"),
        ("a request", r#"{"type":"request","command":"runInTerminal"}"#),
        ("an unknown kind", r#"{"type":"greeting"}"#),
        ("a kind that is not plain", r#"{"type":"\u0065vent"}"#),
        ("a name of the kind that is not plain", r#"{"\u0074ype":"event"}"#),
        ("a name of the number that is not plain", r#"{"type":"response","request\u005fseq":7}"#),
        ("the kind twice", r#"{"type":"response","request_seq":7,"type":"response"}"#),
        ("the kind twice, once not plain", r#"{"type":"response","request_seq":7,"typ\u0065":"response"}"#),
        ("the number twice", r#"{"type":"response","request_seq":7,"request_seq":7}"#),
        ("the name of the event twice", r#"{"type":"event","event":"output","event":"stopped"}"#),
        ("the name of the event twice, once as a number", r#"{"event":7,"event":"stopped","type":"event"}"#),
        ("no kind", r#"{"kind":null}"#),
        ("a kind that is nothing", r#"{"type":null}"#),
        ("a kind that is a list", r#"{"type":["event"]}"#),
        ("a kind without a value", r#"{"type":,"x":1}"#),
        ("a number that is a text", r#"{"type":"response","request_seq":"7"}"#),
        ("a number that is nested", r#"{"type":"response","request_seq":[7]}"#),
        ("a number with a fraction", r#"{"type":"response","request_seq":7.0}"#),
        ("a number with a zero before it", r#"{"type":"response","request_seq":07}"#),
        ("a number that is too large", r#"{"type":"response","request_seq":18446744073709551616}"#),
        ("a number that is cut off", r#"{"type":"response","request_seq":7"#),
    ];

    for (case, message) in cases {
        for piece_length in [1, 1_000] {
            // Act
            let read = read_in_pieces(message.as_bytes(), piece_length);

            // Assert
            assert!(matches!(read, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected result: {read:?}");
        }
    }
}

/// Returns a strategy for any JSON value, nested up to three deep, with the names and values of the fields that count among its texts.
fn any_value() -> impl Strategy<Value = Value> {
    let text = prop_oneof![Just("type".to_owned()), Just("request_seq".to_owned()), Just("event".to_owned()), "[\"\\\\{}\\[\\]:, a\u{e9}\n]{0,12}"];
    let leaf = prop_oneof![Just(Value::Null), any::<bool>().prop_map(Value::from), any::<i64>().prop_map(Value::from), text.clone().prop_map(Value::from)];
    leaf.prop_recursive(3, 24, 4, move |inner| {
        prop_oneof![
            vec(inner.clone(), 0..=4).prop_map(Value::from),
            vec((text.clone(), inner), 0..=4).prop_map(|fields| Value::Object(fields.into_iter().collect::<Map<_, _>>())),
        ]
    })
}

proptest! {
    #[test]
    fn finish_when_any_values_stand_around_the_fields_should_return_the_answer(before in any_value(), behind in any_value(), number in 0..=u64::MAX, piece_length in 1..=64_usize) {
        // Arrange
        let message = format!(r#"{{"before":{before},"request_seq":{number},"between":{before:#},"type":"response","behind":{behind}}}"#);

        // Act
        let read = read_in_pieces(message.as_bytes(), piece_length);

        // Assert
        prop_assert_eq!(read, Ok(LongMessage::Answer { request_sequence: number }));
    }

    #[test]
    fn take_when_the_bytes_are_anything_should_not_panic(bytes in vec(any::<u8>(), 0..=256), piece_length in 1..=64_usize) {
        // Act
        let read = read_in_pieces(&bytes, piece_length);

        // Assert
        prop_assert!(matches!(read, Ok(_) | Err(DebugAdapterError::MalformedMessage { .. })), "unexpected result: {:?}", read);
    }
}
