//! Unit tests for [`FormatRequest`].

use proptest::{prelude::*, sample::select};

use crate::{FormatLineEnding, FormatRequest, FormatScope, FormatStyle, RequestId, Utf16Offset};

/// Every line ending, as it is on the wire.
const LINE_ENDINGS: [(FormatLineEnding, &str); 3] =
    [(FormatLineEnding::LineFeed, r#""\n""#), (FormatLineEnding::CarriageReturnLineFeed, r#""\r\n""#), (FormatLineEnding::CarriageReturn, r#""\r""#)];

/// Covers FORMAT-019.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let (start, end) = (Utf16Offset::new(3), Utf16Offset::new(9));
    let cases = [
        (FormatScope::Document, r#"{"kind":"document"}"#),
        (FormatScope::Range { start, end }, r#"{"kind":"range","start":3,"end":9}"#),
        (FormatScope::Pasted { start, end }, r#"{"kind":"pasted","start":3,"end":9}"#),
        (FormatScope::Typed { character: ';', end }, r#"{"kind":"typed","character":";","end":9}"#),
        (FormatScope::Typed { character: '\n', end }, r#"{"kind":"typed","character":"\n","end":9}"#),
    ];

    for (scope, expected) in cases {
        let style = FormatStyle { indent_size: 4, tab_size: 8, uses_tabs: true, line_ending: FormatLineEnding::CarriageReturnLineFeed };
        let request = FormatRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4, scope, style };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        let expected_style = r#"{"indentSize":4,"tabSize":8,"usesTabs":true,"lineEnding":"\r\n"}"#;
        assert_eq!(json, format!(r#"{{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"scope":{expected},"style":{expected_style}}}"#));
    }
}

/// Covers FORMAT-019.
#[test]
fn serialize_when_given_each_line_ending_should_write_its_characters() {
    for (line_ending, expected) in LINE_ENDINGS {
        // Act
        let json = serde_json::to_string(&line_ending).expect("a line ending always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<FormatLineEnding>(&json).expect("serialized output always deserializes"), line_ending);
    }
}

/// Covers FORMAT-019.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let well_formed = concat!(
        r#"{"requestId":9,"path":"C:/a.cs","version":4,"scope":{"kind":"range","start":3,"end":9},"#,
        r#""style":{"indentSize":4,"tabSize":4,"usesTabs":false,"lineEnding":"\n"}}"#,
    );
    let cases = [("in the request", r#""version":4"#), ("in the scope", r#""start":3"#), ("in the style", r#""tabSize":4"#)];

    for (case, field) in cases {
        let json = well_formed.replace(field, &format!(r#"{field},"extra":1"#));

        // Act
        let result = serde_json::from_str::<FormatRequest>(&json);

        // Assert
        let error = result.expect_err("a request with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any scope of a request to format.
fn scope() -> impl Strategy<Value = FormatScope> {
    let place = || (0..=u32::MAX).prop_map(Utf16Offset::new);
    prop_oneof![
        Just(FormatScope::Document),
        (place(), place()).prop_map(|(start, end)| FormatScope::Range { start, end }),
        (place(), place()).prop_map(|(start, end)| FormatScope::Pasted { start, end }),
        (any::<char>(), place()).prop_map(|(character, end)| FormatScope::Typed { character, end }),
    ]
}

/// Returns a strategy for any style of a request to format.
fn style() -> impl Strategy<Value = FormatStyle> {
    (0..=u32::MAX, 0..=u32::MAX, any::<bool>(), select(&LINE_ENDINGS)).prop_map(|(indent_size, tab_size, uses_tabs, (line_ending, _))| FormatStyle {
        indent_size,
        tab_size,
        uses_tabs,
        line_ending,
    })
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        scope in scope(),
        style in style(),
    ) {
        // Arrange
        let request = FormatRequest { request_id: RequestId::new(request_id), path, version, scope, style };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: FormatRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
