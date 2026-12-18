//! Unit tests for [`BuildOutputNotification`].

use crate::{BuildDiagnostic, BuildOutput, BuildOutputNotification, BuildSeverity, ProjectNumber, RequestId};

/// The JSON of a batch with a plain line of no project and an error of project 1 with everything the protocol can say about it.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"omittedOutputCount":7,"outputs":[{"projectNumber":null,"text":"restored","diagnostic":null},"#,
    r#"{"projectNumber":1,"text":"C:/Code.cs(3,23): error CS0103: é𝄞","diagnostic":{"severity":"error","code":"CS0103","text":"é𝄞","tool":"Csc","#,
    r#""file":"C:/Code.cs","line":3,"column":23,"endLine":3,"endColumn":30,"targetFramework":"net11.0","helpAddress":"https://example.com/"}}]}"#,
);

/// Returns the batch [`EXAMPLE`] is the JSON of.
fn example() -> BuildOutputNotification {
    let diagnostic = BuildDiagnostic {
        severity: BuildSeverity::Error,
        code: Some("CS0103".to_owned()),
        text: "é𝄞".to_owned(),
        tool: Some("Csc".to_owned()),
        file: Some("C:/Code.cs".to_owned()),
        line: Some(3),
        column: Some(23),
        end_line: Some(3),
        end_column: Some(30),
        target_framework: Some("net11.0".to_owned()),
        help_address: Some("https://example.com/".to_owned()),
    };
    BuildOutputNotification {
        request_id: RequestId::new(3),
        omitted_output_count: 7,
        outputs: vec![
            BuildOutput { project_number: None, text: "restored".to_owned(), diagnostic: None },
            BuildOutput {
                project_number: Some(ProjectNumber::new(1)), text: "C:/Code.cs(3,23): error CS0103: é𝄞".to_owned(), diagnostic: Some(diagnostic)
            },
        ],
    }
}

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a notification always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
}

#[test]
fn deserialize_when_given_the_wire_format_should_return_the_notification() {
    // Act
    let notification: BuildOutputNotification = serde_json::from_str(EXAMPLE).expect("the example is the wire format");

    // Assert
    assert_eq!(notification, example());
}

#[test]
fn serialize_when_called_for_each_severity_should_name_it() {
    // Arrange
    let cases = [(BuildSeverity::Error, r#""error""#), (BuildSeverity::Warning, r#""warning""#), (BuildSeverity::Message, r#""message""#)];

    for (severity, expected) in cases {
        // Act
        let json = serde_json::to_string(&severity).expect("a severity always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_or_severity_should_fail() {
    // Arrange
    let cases = [
        ("on the notification", EXAMPLE.replace("{\"requestId\"", "{\"extra\":1,\"requestId\"")),
        ("on an output", EXAMPLE.replace("{\"projectNumber\":null", "{\"extra\":1,\"projectNumber\":null")),
        ("on a diagnostic", EXAMPLE.replace("{\"severity\"", "{\"extra\":1,\"severity\"")),
        ("an unknown severity", EXAMPLE.replace("\"error\"", "\"extra\"")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<BuildOutputNotification>(&json);

        // Assert
        let error = result.expect_err("a batch the protocol does not define must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}
