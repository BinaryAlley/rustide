//! Unit tests for [`ReadDumpResponse`].

use proptest::prelude::*;

use crate::{DumpFigures, DumpLimit, DumpRefusal, ReadDumpOutcome, ReadDumpResponse, RequestId};

/// Returns the response with `outcome`.
fn response(outcome: ReadDumpOutcome) -> ReadDumpResponse {
    ReadDumpResponse { request_id: RequestId::new(3), outcome }
}

/// Returns every outcome with its JSON.
fn cases() -> Vec<(ReadDumpOutcome, &'static str)> {
    let figures =
        DumpFigures { address_length: 8, object_count: 1, reference_count: 2, heap_length: 3, contents_length: 4, layouts_length: 5, missing_byte_count: 6 };
    let refused = |reason| ReadDumpOutcome::Refused { reason };
    vec![
        (
            ReadDumpOutcome::Read(figures),
            r#"{"kind":"read","addressLength":8,"objectCount":1,"referenceCount":2,"heapLength":3,"contentsLength":4,"layoutsLength":5,"missingByteCount":6}"#,
        ),
        (ReadDumpOutcome::Cancelled {}, r#"{"kind":"cancelled"}"#),
        (refused(DumpRefusal::Unreadable {}), r#"{"kind":"refused","reason":{"kind":"unreadable"}}"#),
        (refused(DumpRefusal::NoRuntime {}), r#"{"kind":"refused","reason":{"kind":"noRuntime"}}"#),
        (refused(DumpRefusal::NoHeap {}), r#"{"kind":"refused","reason":{"kind":"noHeap"}}"#),
        (
            refused(DumpRefusal::MissingRuntimePart { runtime_version: "8.0.7".to_owned() }),
            r#"{"kind":"refused","reason":{"kind":"missingRuntimePart","runtimeVersion":"8.0.7"}}"#,
        ),
        (
            refused(DumpRefusal::OtherComputer { system: "linux arm64".to_owned() }),
            r#"{"kind":"refused","reason":{"kind":"otherComputer","system":"linux arm64"}}"#,
        ),
        (refused(DumpRefusal::TooLarge { limit: DumpLimit::Contents }), r#"{"kind":"refused","reason":{"kind":"tooLarge","limit":"contents"}}"#),
        (refused(DumpRefusal::TooLittleSpace {}), r#"{"kind":"refused","reason":{"kind":"tooLittleSpace"}}"#),
        (refused(DumpRefusal::NotWritable {}), r#"{"kind":"refused","reason":{"kind":"notWritable"}}"#),
    ]
}

/// Covers MEMPROF-104, MEMPROF-113 and MEMPROF-114.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (outcome, expected) in cases() {
        // Act
        let json = serde_json::to_string(&response(outcome.clone())).expect("a response always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"requestId":3,"outcome":{expected}}}"#));
        assert_eq!(serde_json::from_str::<ReadDumpResponse>(&json).expect("serialized output always deserializes"), response(outcome));
    }
}

/// Covers MEMPROF-124: an unknown field is rejected in the response and in everything it holds.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    for (_, outcome) in cases() {
        for (place, _) in outcome.match_indices('{') {
            // Arrange
            let (before, after) = outcome.split_at(place + 1);

            // Act
            let result = serde_json::from_str::<ReadDumpResponse>(&format!(r#"{{"requestId":3,"outcome":{before}"extra":1,{after}}}"#));

            // Assert
            assert!(result.is_err(), "an unknown field was taken in {outcome}");
        }
    }
}

proptest! {
    /// Covers MEMPROF-113.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(
        request_id in 0..=u64::MAX,
        (address_length, object_count, reference_count) in (0..=u32::MAX, 0..=u64::MAX, 0..=u64::MAX),
        (heap_length, contents_length, layouts_length, missing_byte_count) in (0..=u64::MAX, 0..=u64::MAX, 0..=u64::MAX, 0..=u64::MAX),
    ) {
        // Arrange
        let figures = DumpFigures { address_length, object_count, reference_count, heap_length, contents_length, layouts_length, missing_byte_count };
        let told = ReadDumpResponse { request_id: RequestId::new(request_id), outcome: ReadDumpOutcome::Read(figures) };
        let json = serde_json::to_string(&told).expect("a response always serializes");

        // Act
        let round_tripped: ReadDumpResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, told);
    }
}
