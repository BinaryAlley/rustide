//! Unit tests for [`ReadDumpRequest`].

use proptest::prelude::*;

use crate::{ReadDumpRequest, RequestId};

/// The JSON of a request.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"dumpPath":"C:/T/a.dmp","heapPath":"C:/T/heap","contentsPath":"C:/T/contents","layoutsPath":"C:/T/layouts","#,
    r#""minimumFreeBytes":1024}"#,
);

/// Returns the request [`EXAMPLE`] is the JSON of.
fn example() -> ReadDumpRequest {
    ReadDumpRequest {
        request_id: RequestId::new(3),
        dump_path: "C:/T/a.dmp".to_owned(),
        heap_path: "C:/T/heap".to_owned(),
        contents_path: "C:/T/contents".to_owned(),
        layouts_path: "C:/T/layouts".to_owned(),
        minimum_free_bytes: 1024,
    }
}

/// Covers MEMPROF-113.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a request always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
}

/// Covers MEMPROF-113.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ReadDumpRequest>(&EXAMPLE.replace(r#"{"requestId""#, r#"{"extra":1,"requestId""#));

    // Assert
    let error = result.expect_err("an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    /// Covers MEMPROF-113.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        (request_id, minimum_free_bytes) in (0..=u64::MAX, 0..=u64::MAX),
        (dump_path, heap_path, contents_path, layouts_path) in ("\\PC{0,32}", "\\PC{0,32}", "\\PC{0,32}", "\\PC{0,32}"),
    ) {
        // Arrange
        let request_id = RequestId::new(request_id);
        let request = ReadDumpRequest { request_id, dump_path, heap_path, contents_path, layouts_path, minimum_free_bytes };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: ReadDumpRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
