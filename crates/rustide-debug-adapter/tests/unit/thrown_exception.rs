//! Unit tests for [`ThrownException`]. The wire formats are those that netcoredbg 3.2.0 wrote for a small program of our own.

use crate::{ExceptionBreakMode, ExceptionDetails, ThrownException};

/// Returns the details of an exception of the type `System.<type_name>` with `message`, thrown in `Shop.App`, with `inner` inside it.
fn details(type_name: &str, message: Option<&str>, inner: Vec<ExceptionDetails>) -> ExceptionDetails {
    ExceptionDetails {
        type_name: type_name.to_owned(),
        full_type_name: format!("System.{type_name}"),
        message: message.map(str::to_owned),
        stack_trace: "   at Shop.App.Program.Main(String[] arguments)".to_owned(),
        source: "Shop.App".to_owned(),
        formatted_description: format!("**System.{type_name}**"),
        evaluate_name: "$exception".to_owned(),
        inner,
    }
}

/// Returns the wire format of [`details`] with `more` fields at its end.
fn details_json(type_name: &str, more: &str) -> String {
    format!(
        r#"{{"evaluateName":"$exception","formattedDescription":"**System.{type_name}**","fullTypeName":"System.{type_name}","source":"Shop.App","stackTrace":"   at Shop.App.Program.Main(String[] arguments)","typeName":"{type_name}"{more}}}"#
    )
}

#[test]
fn deserialize_when_the_exception_is_as_the_debugger_writes_it_should_return_it_with_its_details() {
    // Arrange
    let inner = details_json("ArgumentException", "");
    let outer = details_json("InvalidOperationException", &format!(r#","message":"the cart is empty","innerException":[{inner}]"#));
    let json =
        format!(r#"{{"breakMode":"unhandled","description":"An unhandled exception","details":{outer},"exceptionId":"CLR/System.InvalidOperationException"}}"#);

    // Act
    let exception = serde_json::from_str::<ThrownException>(&json);

    // Assert
    let expected = ThrownException {
        id: "CLR/System.InvalidOperationException".to_owned(),
        description: "An unhandled exception".to_owned(),
        break_mode: ExceptionBreakMode::Unhandled,
        details: details("InvalidOperationException", Some("the cart is empty"), vec![details("ArgumentException", None, Vec::new())]),
    };
    assert_eq!(exception.ok(), Some(expected));
}

#[test]
fn deserialize_when_the_break_mode_is_each_of_the_protocol_should_return_it() {
    // Arrange
    let cases = [
        ("never", ExceptionBreakMode::Never),
        ("always", ExceptionBreakMode::Always),
        ("unhandled", ExceptionBreakMode::Unhandled),
        ("userUnhandled", ExceptionBreakMode::UserUnhandled),
    ];

    for (name, expected) in cases {
        // Act
        let break_mode = serde_json::from_str::<ExceptionBreakMode>(&format!("\"{name}\""));

        // Assert
        assert_eq!(break_mode.ok(), Some(expected), "case: {name}");
    }
}

#[test]
fn deserialize_when_the_exception_is_not_as_the_debugger_writes_it_should_fail() {
    // Arrange
    let whole = details_json("InvalidOperationException", "");
    let cases = [
        ("no details", r#"{"breakMode":"unhandled","description":"d","exceptionId":"CLR/E"}"#.to_owned(), "details"),
        (
            "a break mode that the protocol does not have",
            format!(r#"{{"breakMode":"sometimes","description":"d","details":{whole},"exceptionId":"CLR/E"}}"#),
            "sometimes",
        ),
        ("an unknown field", format!(r#"{{"breakMode":"unhandled","description":"d","details":{whole},"exceptionId":"CLR/E","code":1}}"#), "code"),
        (
            "details with an unknown field",
            format!(r#"{{"breakMode":"unhandled","description":"d","details":{},"exceptionId":"CLR/E"}}"#, details_json("E", r#","hresult":1"#)),
            "hresult",
        ),
    ];

    for (case, json, expected) in cases {
        // Act
        let result = serde_json::from_str::<ThrownException>(&json);

        // Assert
        let error = result.expect_err("an exception that is not as the debugger writes it must be rejected");
        assert!(error.to_string().contains(expected), "case: {case}, unexpected error: {error}");
    }
}
