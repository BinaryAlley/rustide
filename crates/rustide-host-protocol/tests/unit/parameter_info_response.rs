//! Unit tests for [`ParameterInfoResponse`].

use proptest::{collection, option, prelude::*};

use crate::{DescribedCall, DescribedOverload, DescribedParameter, DescriptionPart, ParameterInfoOutcome, ParameterInfoResponse, RequestId, Utf16Offset};

/// Covers PARAMINFO-014.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let part = |text: &str, classification: Option<&str>| DescriptionPart { text: text.to_owned(), classification: classification.map(str::to_owned) };
    let parameter =
        DescribedParameter { name: "label".to_owned(), parts: vec![part("string label", None)], takes_rest: true, documentation: vec![part("A name.", None)] };
    let overload = DescribedOverload {
        before_parameters: vec![part("Add", Some("method")), part("(", None)],
        parameters: vec![parameter],
        after_parameters: vec![part(")", None)],
        documentation: Vec::new(),
    };
    let call = DescribedCall { start: Utf16Offset::new(4), open: Utf16Offset::new(10), is_attribute: false, called: Some(0), overloads: vec![overload] };
    let cases = [
        (
            "described",
            ParameterInfoOutcome::Described { call: Some(call) },
            concat!(
                r#"{"requestId":6,"outcome":{"kind":"described","call":{"start":4,"open":10,"isAttribute":false,"called":0,"overloads":["#,
                r#"{"beforeParameters":[{"text":"Add","classification":"method"},{"text":"(","classification":null}],"#,
                r#""parameters":[{"name":"label","parts":[{"text":"string label","classification":null}],"takesRest":true,"#,
                r#""documentation":[{"text":"A name.","classification":null}]}],"#,
                r#""afterParameters":[{"text":")","classification":null}],"documentation":[]}]}}}"#,
            ),
        ),
        ("nothing", ParameterInfoOutcome::Described { call: None }, r#"{"requestId":6,"outcome":{"kind":"described","call":null}}"#),
        ("cancelled", ParameterInfoOutcome::Cancelled, r#"{"requestId":6,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            ParameterInfoOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":6,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = ParameterInfoResponse { request_id: RequestId::new(6), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers PARAMINFO-014.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    // Arrange: each case with a part of the message that names what is wrong.
    let with_call = |call: &str| format!(r#"{{"requestId":6,"outcome":{{"kind":"described","call":{call}}}}}"#);
    let with_overload = |overload: &str| with_call(&format!(r#"{{"start":1,"open":2,"isAttribute":false,"called":null,"overloads":[{overload}]}}"#));
    let cases = [
        ("unknown field", "extra", r#"{"requestId":6,"outcome":{"kind":"cancelled"},"extra":1}"#.to_owned()),
        ("unknown outcome", "partial", r#"{"requestId":6,"outcome":{"kind":"partial"}}"#.to_owned()),
        ("no overloads", "overloads", with_call(r#"{"start":1,"open":2,"isAttribute":false,"called":null}"#)),
        ("negative index", "-1", with_call(r#"{"start":1,"open":2,"isAttribute":false,"called":-1,"overloads":[]}"#)),
        ("unknown field in a call", "extra", with_call(r#"{"start":1,"open":2,"isAttribute":false,"called":null,"overloads":[],"extra":1}"#)),
        ("no parameters", "parameters", with_overload(r#"{"beforeParameters":[],"afterParameters":[],"documentation":[]}"#)),
        (
            "unknown field in a parameter",
            "extra",
            with_overload(
                r#"{"beforeParameters":[],"parameters":[{"name":"a","parts":[],"takesRest":false,"documentation":[],"extra":1}],"afterParameters":[],"documentation":[]}"#,
            ),
        ),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<ParameterInfoResponse>(&json);

        // Assert
        let error = result.expect_err("a response that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any call.
fn call() -> impl Strategy<Value = DescribedCall> {
    let parts = || collection::vec(("\\PC{0,8}", option::of("[a-z.]{1,8}")).prop_map(|(text, classification)| DescriptionPart { text, classification }), 0..3);
    let parameter = ("[a-z]{1,8}", parts(), any::<bool>(), parts()).prop_map(|(name, parts, takes_rest, documentation)| DescribedParameter {
        name,
        parts,
        takes_rest,
        documentation,
    });
    let overload =
        (parts(), collection::vec(parameter, 0..3), parts(), parts()).prop_map(|(before_parameters, parameters, after_parameters, documentation)| {
            DescribedOverload { before_parameters, parameters, after_parameters, documentation }
        });
    (0..=u32::MAX, 0..=u32::MAX, any::<bool>(), option::of(0..=u32::MAX), collection::vec(overload, 0..3)).prop_map(
        |(start, open, is_attribute, called, overloads)| DescribedCall {
            start: Utf16Offset::new(start),
            open: Utf16Offset::new(open),
            is_attribute,
            called,
            overloads,
        },
    )
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, call in option::of(call())) {
        // Arrange
        let response = ParameterInfoResponse { request_id: RequestId::new(request_id), outcome: ParameterInfoOutcome::Described { call } };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: ParameterInfoResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
