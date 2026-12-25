//! Unit tests for the messages of the runtime's diagnostics protocol.

use crate::{
    diagnostics_message::{DiagnosticsAnswer, collect_request, exceptions_request, parse_answer, stop_request},
    trace_end::TraceEnd,
};

/// Returns the header of a message of `size` bytes with the command `set` and `id`.
fn header(size: u16, set: u8, id: u8) -> [u8; 20] {
    let mut bytes = *b"DOTNET_IPC_V1\0\0\0\0\0\0\0";
    bytes[14..16].copy_from_slice(&size.to_le_bytes());
    bytes[16..18].copy_from_slice(&[set, id]);
    bytes
}

/// Covers DIAGTOOLS-043: only the events of garbage collections are asked for.
#[test]
fn collect_request_when_called_should_be_the_documented_message() {
    // Act
    let request = collect_request();

    // Assert
    let name: Vec<u8> = "Microsoft-Windows-DotNETRuntime\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let (start, rest) = request.split_at(20);
    assert_eq!(start, header(u16::try_from(request.len()).expect("the request is short"), 2, 3));
    assert_eq!(rest[4..8], 1_u32.to_le_bytes(), "the format");
    assert_eq!(rest[8], 0, "no rundown");
    assert_eq!(rest[9..13], 1_u32.to_le_bytes(), "one provider");
    assert_eq!(rest[13..21], 1_u64.to_le_bytes(), "the keyword for garbage collections");
    assert_eq!(rest[21..25], 4_u32.to_le_bytes(), "the level");
    assert_eq!(rest[25..29], 32_u32.to_le_bytes(), "the length of the name");
    assert_eq!(rest[29..93], name);
    assert_eq!(rest[93..], 0_u32.to_le_bytes(), "no arguments");
}

/// Covers DIAGTOOLS-144: a request of its own asks for the exceptions that are thrown, and leaves out how they are handled.
#[test]
fn exceptions_request_when_called_should_differ_from_that_for_collections_only_in_keyword_and_level() {
    // Act
    let request = exceptions_request();

    // Assert
    let mut expected = collect_request();
    expected[33..41].copy_from_slice(&0x8000_u64.to_le_bytes());
    expected[41..45].copy_from_slice(&2_u32.to_le_bytes());
    assert_eq!(request, expected);
}

#[test]
fn stop_request_when_called_should_name_the_session() {
    // Act
    let request = stop_request(0x0102_0304_0506_0708);

    // Assert
    assert_eq!(request[..20], header(28, 2, 1));
    assert_eq!(request[20..], [8, 7, 6, 5, 4, 3, 2, 1]);
}

#[test]
fn parse_answer_when_the_message_is_well_formed_should_return_what_it_says() {
    // Arrange
    let cases = [
        ("a session", header(28, 0xFF, 0), 77_u64.to_le_bytes().to_vec(), DiagnosticsAnswer::Collecting { session: 77 }),
        ("an error", header(24, 0xFF, 0xFF), 0x8013_1385_u32.to_le_bytes().to_vec(), DiagnosticsAnswer::Refused { code: 0x8013_1385 }),
        ("an error with room behind it", header(28, 0xFF, 0xFF), [0x5B, 0x13, 0x13, 0x80, 0, 0, 0, 0].to_vec(), DiagnosticsAnswer::NotReady),
    ];

    for (case, start, payload, expected) in cases {
        let mut bytes = [start.as_slice(), &payload].concat().into_iter();

        // Act
        let answer = parse_answer(|count| Ok(bytes.by_ref().take(count).collect()));

        // Assert
        assert_eq!(answer, Ok(expected), "case: {case}");
    }
}

#[test]
fn parse_answer_when_the_message_makes_no_sense_should_return_unreadable() {
    // Arrange
    let mut other_magic = header(28, 0xFF, 0);
    other_magic[12] = b'2';
    let cases = [
        ("another protocol", other_magic, vec![0; 8]),
        ("smaller than its own header", header(19, 0xFF, 0), Vec::new()),
        ("a session without a number", header(24, 0xFF, 0), vec![0; 4]),
        ("an error without a code", header(20, 0xFF, 0xFF), Vec::new()),
        ("another command", header(28, 2, 2), vec![0; 8]),
    ];

    for (case, start, payload) in cases {
        let mut bytes = [start.as_slice(), &payload].concat().into_iter();

        // Act
        let answer = parse_answer(|count| Ok(bytes.by_ref().take(count).collect()));

        // Assert
        assert!(matches!(answer, Err(TraceEnd::Unreadable(_))), "case: {case}, {answer:?}");
    }
}

#[test]
fn parse_answer_when_the_connection_ends_should_say_so() {
    // Act
    let answer = parse_answer(|_| Err(TraceEnd::Closed));

    // Assert
    assert_eq!(answer, Err(TraceEnd::Closed));
}
