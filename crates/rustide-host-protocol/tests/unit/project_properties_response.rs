//! Unit tests for [`ProjectPropertiesResponse`].

use proptest::{collection, option, prelude::*};

use crate::{
    ConfigurationPair, EvaluatedConfiguration, EvaluatedProperty, EvaluatedUsing, MessageFromHost, ProjectPropertiesOutcome, ProjectPropertiesResponse,
    RequestId, decode_message_from_host,
};

/// Covers PROJPROP-022 and PROJPROP-043: the value, how it is written and where come over as the host has them, and so do the global usings.
#[test]
fn decode_message_from_host_when_the_project_was_evaluated_should_return_its_properties() {
    // Arrange
    let line = concat!(
        r#"{"type":"projectPropertiesResponse","body":{"requestId":7,"outcome":{"kind":"evaluated","configurations":[{"pair":{"configuration":"Debug","#,
        r#""platform":"AnyCPU"},"properties":[{"name":"AssemblyName","value":"River.Gate","written":"$(MSBuildProjectName)","#,
        r#""sourcePath":"C:/sdk/Common.targets"},{"name":"Configuration","value":"Debug","written":"Debug","sourcePath":null}]}],"#,
        r#""startupObjects":["River.Gate.Program"],"globalUsings":[{"name":"System.Math","alias":null,"isStatic":true,"sourcePath":"C:/sdk/Sdk.props"},"#,
        r#"{"name":"River.Depth","alias":"Depth","isStatic":false,"sourcePath":"C:/River/River.Gate.csproj"}]}}}"#,
    );

    // Act
    let message = decode_message_from_host(line).expect("the line is valid");

    // Assert
    let property = |name: &str, value: &str, written: &str, source_path: Option<&str>| EvaluatedProperty {
        name: name.to_owned(),
        value: value.to_owned(),
        written: written.to_owned(),
        source_path: source_path.map(str::to_owned),
    };
    let properties =
        vec![property("AssemblyName", "River.Gate", "$(MSBuildProjectName)", Some("C:/sdk/Common.targets")), property("Configuration", "Debug", "Debug", None)];
    let pair = ConfigurationPair { configuration: "Debug".to_owned(), platform: "AnyCPU".to_owned() };
    let configurations = vec![EvaluatedConfiguration { pair, properties }];
    let using = |name: &str, alias: Option<&str>, is_static: bool, source_path: &str| EvaluatedUsing {
        name: name.to_owned(),
        alias: alias.map(str::to_owned),
        is_static,
        source_path: source_path.to_owned(),
    };
    let global_usings = vec![using("System.Math", None, true, "C:/sdk/Sdk.props"), using("River.Depth", Some("Depth"), false, "C:/River/River.Gate.csproj")];
    let outcome = ProjectPropertiesOutcome::Evaluated { configurations, startup_objects: vec!["River.Gate.Program".to_owned()], global_usings };
    assert_eq!(message, MessageFromHost::ProjectPropertiesResponse(ProjectPropertiesResponse { request_id: RequestId::new(7), outcome }));
}

/// Covers PROJPROP-021: the other two ends of a request.
#[test]
fn deserialize_when_there_is_no_result_should_say_why() {
    let cases = [
        (r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#, ProjectPropertiesOutcome::Cancelled),
        (r#"{"requestId":7,"outcome":{"kind":"failed","message":"no SDK"}}"#, ProjectPropertiesOutcome::Failed { message: "no SDK".to_owned() }),
    ];
    for (json, expected) in cases {
        // Act
        let response: ProjectPropertiesResponse = serde_json::from_str(json).expect("the response is valid");

        // Assert
        assert_eq!(response.outcome, expected, "case: {json}");
    }
}

/// Covers PROJPROP-021.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ProjectPropertiesResponse>(r#"{"requestId":7,"outcome":{"kind":"cancelled"},"extra":1}"#);

    // Assert
    let error = result.expect_err("a response with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers PROJPROP-043.
#[test]
fn deserialize_when_a_using_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<EvaluatedUsing>(r#"{"name":"A","alias":null,"isStatic":false,"sourcePath":"C:/a.props","extra":1}"#);

    // Assert
    let error = result.expect_err("a using with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    /// Covers PROJPROP-021 and PROJPROP-043.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(
        request_id in 0..=u64::MAX,
        properties in collection::vec(("\\PC{0,16}", "\\PC{0,16}", "\\PC{0,16}", option::of("\\PC{0,16}")), 0..=4),
        startup_objects in collection::vec("\\PC{0,16}", 0..=3),
        usings in collection::vec(("\\PC{0,16}", option::of("\\PC{0,16}"), any::<bool>(), "\\PC{0,16}"), 0..=3),
    ) {
        // Arrange
        let properties = properties.into_iter().map(|(name, value, written, source_path)| EvaluatedProperty { name, value, written, source_path }).collect();
        let pair = ConfigurationPair { configuration: "Debug".to_owned(), platform: "AnyCPU".to_owned() };
        let global_usings = usings.into_iter().map(|(name, alias, is_static, source_path)| EvaluatedUsing { name, alias, is_static, source_path }).collect();
        let configurations = vec![EvaluatedConfiguration { pair, properties }];
        let outcome = ProjectPropertiesOutcome::Evaluated { configurations, startup_objects, global_usings };
        let response = ProjectPropertiesResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: ProjectPropertiesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
