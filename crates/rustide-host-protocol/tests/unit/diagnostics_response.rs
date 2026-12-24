//! Unit tests for [`DiagnosticsResponse`].

use proptest::{collection, option, prelude::*, sample::select};

use crate::{CodeDiagnostic, CodeDiagnosticSeverity, DiagnosticsOutcome, DiagnosticsResponse, RequestId, Utf16Offset};

/// Every severity, with its name on the wire.
const SEVERITIES: [(CodeDiagnosticSeverity, &str); 3] =
    [(CodeDiagnosticSeverity::Error, "error"), (CodeDiagnosticSeverity::Warning, "warning"), (CodeDiagnosticSeverity::Message, "message")];

/// Covers DIAG-041: a missing address is written as null, not left out.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let diagnostic = CodeDiagnostic {
        start: Utf16Offset::new(3),
        length: 13,
        id: "CS0103".to_owned(),
        severity: CodeDiagnosticSeverity::Error,
        message: "no such name".to_owned(),
        help_address: None,
    };
    let cases = [
        (
            "completed",
            DiagnosticsOutcome::Completed { diagnostics: vec![diagnostic], omitted_count: 2, is_syntax_only: true },
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"completed","diagnostics":[{"start":3,"length":13,"id":"CS0103","severity":"error","#,
                r#""message":"no such name","helpAddress":null}],"omittedCount":2,"isSyntaxOnly":true}}"#,
            ),
        ),
        (
            "completed without diagnostics",
            DiagnosticsOutcome::Completed { diagnostics: Vec::new(), omitted_count: 0, is_syntax_only: false },
            r#"{"requestId":9,"outcome":{"kind":"completed","diagnostics":[],"omittedCount":0,"isSyntaxOnly":false}}"#,
        ),
        ("cancelled", DiagnosticsOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        ("failed", DiagnosticsOutcome::Failed { message: "no analysis".to_owned() }, r#"{"requestId":9,"outcome":{"kind":"failed","message":"no analysis"}}"#),
    ];

    for (case, outcome, expected) in cases {
        let response = DiagnosticsResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers DIAG-041.
#[test]
fn serialize_when_given_each_severity_should_write_its_name() {
    for (severity, name) in SEVERITIES {
        // Act
        let json = serde_json::to_string(&severity).expect("a severity always serializes");

        // Assert
        assert_eq!(json, format!(r#""{name}""#));
        assert_eq!(serde_json::from_str::<CodeDiagnosticSeverity>(&json).expect("serialized output always deserializes"), severity);
    }
}

/// Returns a strategy for any outcome of a request for diagnostics.
fn outcome() -> impl Strategy<Value = DiagnosticsOutcome> {
    let diagnostic = (0..=u32::MAX, 0..=u32::MAX, "\\PC{0,8}", select(&SEVERITIES), "\\PC{0,32}", option::of("\\PC{0,32}")).prop_map(
        |(start, length, id, (severity, _), message, help_address)| CodeDiagnostic {
            start: Utf16Offset::new(start),
            length,
            id,
            severity,
            message,
            help_address,
        },
    );
    prop_oneof![
        (collection::vec(diagnostic, 0..=4), 0..=u32::MAX, any::<bool>())
            .prop_map(|(diagnostics, omitted_count, is_syntax_only)| DiagnosticsOutcome::Completed { diagnostics, omitted_count, is_syntax_only }),
        Just(DiagnosticsOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| DiagnosticsOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = DiagnosticsResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: DiagnosticsResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
