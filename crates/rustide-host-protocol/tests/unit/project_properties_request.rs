//! Unit tests for [`ProjectPropertiesRequest`].

use proptest::{collection, prelude::*};

use crate::{ConfigurationPair, MessageToHost, ProjectPropertiesRequest, RequestId, encode_message_line};

/// Covers PROJPROP-021.
#[test]
fn encode_message_line_when_given_a_request_should_produce_the_wire_format() {
    // Arrange
    let request = ProjectPropertiesRequest {
        request_id: RequestId::new(7),
        solution_path: "C:/River/River.slnx".to_owned(),
        project_path: "C:/River/River.Gate.csproj".to_owned(),
        pairs: vec![ConfigurationPair { configuration: "Debug".to_owned(), platform: "AnyCPU".to_owned() }],
        names: vec!["Nullable".to_owned(), "OutputType".to_owned()],
    };

    // Act
    let line = encode_message_line(&MessageToHost::ProjectPropertiesRequest(request)).expect("a request always serializes");

    // Assert
    let expected = concat!(
        r#"{"type":"projectPropertiesRequest","body":{"requestId":7,"solutionPath":"C:/River/River.slnx","projectPath":"C:/River/River.Gate.csproj","#,
        r#""pairs":[{"configuration":"Debug","platform":"AnyCPU"}],"names":["Nullable","OutputType"]}}"#,
    );
    assert_eq!(line.trim_end(), expected);
}

/// Covers PROJPROP-021.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    for json in [
        r#"{"requestId":7,"solutionPath":"a","projectPath":"b","pairs":[],"names":[],"extra":1}"#,
        r#"{"requestId":7,"solutionPath":"a","projectPath":"b","pairs":[{"configuration":"Debug","platform":"AnyCPU","extra":1}],"names":[]}"#,
    ] {
        // Act
        let result = serde_json::from_str::<ProjectPropertiesRequest>(json);

        // Assert
        let error = result.expect_err("a request with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {json}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers PROJPROP-021.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        paths in ("\\PC{0,32}", "\\PC{0,32}"),
        pairs in collection::vec(("\\PC{0,16}", "\\PC{0,16}"), 0..=4),
        names in collection::vec("\\PC{0,16}", 0..=4),
    ) {
        // Arrange
        let (solution_path, project_path) = paths;
        let pairs = pairs.into_iter().map(|(configuration, platform)| ConfigurationPair { configuration, platform }).collect();
        let request = ProjectPropertiesRequest { request_id: RequestId::new(request_id), solution_path, project_path, pairs, names };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: ProjectPropertiesRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
