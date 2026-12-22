//! Hostile-input tests for [`rustide_host_protocol::decode_message_from_host`]: lines that no well-behaved host writes.

use rustide_host_protocol::{
    CompletionOutcome, MessageFromHost, ProtocolError, SymbolLocationOutcome, TestOutcome, TestOutputSeverity, decode_message_from_host,
};

/// A well-formed line that names one test, with everything the protocol can say about it.
const TESTS_DISCOVERED_LINE: &str = concat!(
    r#"{"type":"testsDiscoveredNotification","body":{"requestId":1,"projectPath":"a.csproj","targetFramework":"net10.0","tests":[{"identifier":"a|1","#,
    r#""fullyQualifiedName":"A.B.C","name":"C","namespaceName":"A","className":"B","methodName":"C","sourcePath":"B.cs","sourceLine":7,"#,
    r#""traits":[{"name":"Category","value":"Fast"}]}],"isLast":true}}"#,
);

/// A well-formed line that says a run of two tests begins.
const TEST_RUN_STARTED_LINE: &str = r#"{"type":"testRunStartedNotification","body":{"requestId":1,"testCount":2}}"#;

/// A well-formed line in which one test began and one failed.
const TEST_RESULTS_LINE: &str = concat!(
    r#"{"type":"testResultsNotification","body":{"requestId":1,"startedTestIdentifiers":["a|2"],"results":[{"testIdentifier":"a|1","outcome":"failed","#,
    r#""durationMicroseconds":12,"message":"m","stackTrace":"s","standardOutput":"o","isTextCut":false}]}}"#,
);

/// A well-formed line with one warning for the "Tests" output.
const TEST_OUTPUT_LINE: &str = r#"{"type":"testOutputNotification","body":{"requestId":1,"outputs":[{"severity":"warning","text":"t"}]}}"#;

/// A well-formed line that ends a request to find tests.
const DISCOVER_TESTS_RESPONSE_LINE: &str = concat!(
    r#"{"type":"discoverTestsResponse","body":{"requestId":1,"outcome":"completed","testProjectCount":2,"notBuiltProjectPaths":["b.csproj"],"#,
    r#""durationMilliseconds":5}}"#,
);

/// A well-formed line that ends a request to run tests.
const RUN_TESTS_RESPONSE_LINE: &str = concat!(
    r#"{"type":"runTestsResponse","body":{"requestId":1,"outcome":"completed","missingTestCount":2,"notBuiltProjectPaths":["b.csproj"],"#,
    r#""durationMilliseconds":5}}"#,
);

#[test]
fn decode_message_from_host_when_line_is_malformed_should_return_invalid_message() {
    // Arrange
    let one_megabyte_string = format!(r#"{{"type":"hostReadyNotification","body":{{"protocolVersion":"{}"}}}}"#, "a".repeat(1_048_576));
    let deep_nesting = format!("{}{}", "[".repeat(1_000), "]".repeat(1_000));
    let cases = [
        ("truncated", r#"{"type":"hostReadyNotification","body":{"protocolVer"#.to_owned()),
        ("wrong type", r#"{"type":"hostReadyNotification","body":{"protocolVersion":"one"}}"#.to_owned()),
        ("missing field", r#"{"type":"projectEvaluatedNotification","body":{"requestId":1}}"#.to_owned()),
        ("duplicate key", r#"{"type":"hostReadyNotification","body":{"protocolVersion":1,"protocolVersion":2}}"#.to_owned()),
        ("negative number", r#"{"type":"hostReadyNotification","body":{"protocolVersion":-1}}"#.to_owned()),
        ("NUL character", "\0".to_owned()),
        ("byte-order mark", "\u{FEFF}{}".to_owned()),
        ("1 MB value of the wrong type", one_megabyte_string),
        ("1,000 levels of nesting", deep_nesting),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

#[test]
fn decode_message_from_host_when_completion_answer_is_malformed_should_return_invalid_message() {
    // Arrange
    let entry_with = |id: &str, kind: &str, insertion_text: &str| {
        format!(
            concat!(
                r#"{{"type":"completionResponse","body":{{"requestId":1,"outcome":{{"kind":"completed","start":0,"end":0,"entries":[{{"id":{},"#,
                r#""displayText":"a","displaySuffix":"","secondaryText":"","filterText":"a","sortText":"a","kind":{},"accessibility":"public","#,
                r#""isFromUnimportedNamespace":false,"isPreselected":false,"insertionText":{}}}],"isSuggestionModeRequired":false}}}}}}"#,
            ),
            id, kind, insertion_text
        )
    };
    let cases = [
        ("a negative entry id", entry_with("-1", r#""field""#, "null")),
        ("an entry id past 32 bits", entry_with("4294967296", r#""field""#, "null")),
        ("an entry kind that is a number", entry_with("1", "3", "null")),
        ("an entry kind the protocol does not define", entry_with("1", r#""operator""#, "null")),
        ("an insertion text that is a number", entry_with("1", r#""field""#, "7")),
        ("a negative span start", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":-1,"end":0,"entries":[],"isSuggestionModeRequired":false}}}"#.to_owned()),
        ("a span end past 32 bits", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":0,"end":4294967296,"entries":[],"isSuggestionModeRequired":false}}}"#.to_owned()),
        ("entries that are not a list", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":0,"end":0,"entries":{},"isSuggestionModeRequired":false}}}"#.to_owned()),
        ("a description part classified by a number", r#"{"type":"completionDescriptionResponse","body":{"requestId":1,"outcome":{"kind":"described","parts":[{"text":"a","classification":1}]}}}"#.to_owned()),
        ("a negative commit caret", r#"{"type":"completionCommitResponse","body":{"requestId":1,"outcome":{"kind":"committed","edits":[],"caret":-1}}}"#.to_owned()),
        ("a commit edit without its text", r#"{"type":"completionCommitResponse","body":{"requestId":1,"outcome":{"kind":"committed","edits":[{"start":0,"end":0}],"caret":null}}}"#.to_owned()),
        ("a truncated completion response", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":0,"end":0,"entries":[{"id":1,"displ"#.to_owned()),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers GODEF-010, GODEF-012 and GODEF-015.
#[test]
fn decode_message_from_host_when_a_symbol_location_answer_is_malformed_should_return_invalid_message() {
    // Arrange
    let cases = [
        (
            "a negative line",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":-1,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}}"#,
        ),
        (
            "a line past 32 bits",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":4294967296,"code":[]}]}}}"#,
        ),
        (
            "a location without a path",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}}"#,
        ),
        (
            "a location without a code",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1}]}}}"#,
        ),
        ("a completed outcome without a symbol", r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","locations":[]}}}"#),
        (
            "an unknown relation in a request",
            r#"{"type":"symbolLocationRequest","body":{"requestId":1,"path":"a","version":1,"position":0,"relation":"resolve"}}"#,
        ),
        (
            "a location list that is not a list",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":{}}}}"#,
        ),
        (
            "a truncated location answer",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","sta"#,
        ),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers GODEF-015.
#[test]
fn decode_message_from_host_when_the_code_of_a_symbol_location_is_malformed_should_return_invalid_message() {
    // Arrange
    let cases = [
        (
            "a code that is a string, as in version 13",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}}"#,
        ),
        (
            "a code that is null",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":null}]}}}"#,
        ),
        (
            "a part that is a string",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":["class Shelf"]}]}}}"#,
        ),
        (
            "a part without any field",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{}]}]}}}"#,
        ),
        (
            "a part without its text",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"classification":"keyword"}]}]}}}"#,
        ),
        (
            "a part without its classification",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class"}]}]}}}"#,
        ),
        (
            "a part with a field the protocol does not define",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classification":"keyword","start":0}]}]}}}"#,
        ),
        (
            "a part with its text twice",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","text":"struct","classification":"keyword"}]}]}}}"#,
        ),
        (
            "a text that is a number",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":1,"classification":"keyword"}]}]}}}"#,
        ),
        (
            "a text that is half a character",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"\uD834","classification":null}]}]}}}"#,
        ),
        (
            "a classification that is a number",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classification":1}]}]}}}"#,
        ),
        (
            "a code cut off inside a part",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classi"#,
        ),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers GODEF-010.
#[test]
fn decode_message_from_host_when_a_symbol_location_answer_is_empty_should_decode_no_locations() {
    // Act
    let result =
        decode_message_from_host(r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"","locations":[]}}}"#);

    // Assert
    let Ok(MessageFromHost::SymbolLocationResponse(response)) = result else {
        panic!("a well-formed answer decodes: {:?}", result.as_ref().map(|_| ()));
    };
    assert!(matches!(&response.outcome, SymbolLocationOutcome::Completed { symbol, locations } if symbol.is_empty() && locations.is_empty()));
}

/// Covers GODEF-015.
#[test]
fn decode_message_from_host_when_a_symbol_location_answer_has_a_code_should_decode_its_parts_in_order() {
    // Act
    let result = decode_message_from_host(concat!(
        r#"{"type":"symbolLocationResponse","body":{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"#,
        r#""code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}}"#,
    ));

    // Assert
    let Ok(MessageFromHost::SymbolLocationResponse(response)) = result else {
        panic!("a well-formed answer decodes: {:?}", result.as_ref().map(|_| ()));
    };
    let SymbolLocationOutcome::Completed { locations, .. } = &response.outcome else {
        panic!("the outcome is the completed one sent: {:?}", response.outcome);
    };
    let parts: Vec<(&str, Option<&str>)> =
        locations.iter().flat_map(|location| &location.code).map(|part| (part.text.as_str(), part.classification.as_deref())).collect();
    assert_eq!(parts, [("class", Some("keyword")), (" ", None), ("Shelf", Some("type.class"))]);
}

/// Covers GODEF-015.
#[test]
fn decode_message_from_host_when_a_symbol_location_code_is_huge_should_decode_every_part() {
    // Arrange
    let part_count = 20_000_usize;
    let part_texts: Vec<String> = (0..part_count).map(|number| format!(r#"{{"text":"é𝄞\u0000{number}","classification":null}}"#)).collect();
    let line = format!(
        r#"{{"type":"symbolLocationResponse","body":{{"requestId":1,"outcome":{{"kind":"completed","symbol":"ValueObject","locations":[{{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{}]}}]}}}}}}"#,
        part_texts.join(",")
    );

    // Act
    let result = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::SymbolLocationResponse(response)) = result else {
        panic!("a huge but well-formed code decodes: {:?}", result.as_ref().map(|_| ()));
    };
    let SymbolLocationOutcome::Completed { locations, .. } = &response.outcome else {
        panic!("the outcome is the completed one sent: {:?}", response.outcome);
    };
    let parts: Vec<&str> = locations.iter().flat_map(|location| &location.code).map(|part| part.text.as_str()).collect();
    assert_eq!(parts.len(), part_count);
    assert!(parts.iter().all(|text| text.starts_with("é𝄞\0")), "every part keeps its multi-byte and NUL characters");
}

#[test]
fn decode_message_from_host_when_a_build_message_is_malformed_should_return_invalid_message() {
    // Arrange
    let output_with = |project_number: &str, text: &str, diagnostic: &str| {
        format!(
            r#"{{"type":"buildOutputNotification","body":{{"requestId":1,"omittedOutputCount":0,"outputs":[{{"projectNumber":{project_number},"text":{text},"diagnostic":{diagnostic}}}]}}}}"#
        )
    };
    let diagnostic_at = |line: &str| {
        format!(
            r#"{{"severity":"error","code":null,"text":"a","tool":null,"file":null,"line":{line},"column":null,"endLine":null,"endColumn":null,"targetFramework":null,"helpAddress":null}}"#
        )
    };
    let response_with = |outcome: &str, count: &str| {
        format!(
            r#"{{"type":"buildSolutionResponse","body":{{"requestId":1,"outcome":{outcome},"succeededCount":{count},"failedCount":0,"upToDateCount":0,"skippedCount":0,"errorCount":0,"warningCount":0,"durationMilliseconds":0}}}}"#
        )
    };
    let cases = [
        ("a negative project number", output_with("-1", r#""a""#, "null")),
        ("a project number past 32 bits", output_with("4294967296", r#""a""#, "null")),
        ("an output without its text", output_with("1", "null", "null")),
        ("a text that is half a character", output_with("1", r#""\uD834""#, "null")),
        ("a diagnostic that is text", output_with("1", r#""a""#, r#""error CS0103""#)),
        ("a negative line", output_with("1", r#""a""#, &diagnostic_at("-1"))),
        ("a line that is not whole", output_with("1", r#""a""#, &diagnostic_at("1.5"))),
        ("an outcome that is a number", response_with("1", "0")),
        ("an outcome the protocol does not define", response_with(r#""crashed""#, "0")),
        ("a negative count", response_with(r#""failed""#, "-1")),
        ("outputs that are not a list", r#"{"type":"buildOutputNotification","body":{"requestId":1,"omittedOutputCount":0,"outputs":{}}}"#.to_owned()),
        ("a truncated batch", r#"{"type":"buildOutputNotification","body":{"requestId":1,"omittedOutputCount":0,"outputs":[{"projectNumber":1,"te"#.to_owned()),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

#[test]
fn decode_message_from_host_when_completion_list_is_huge_should_decode_every_entry() {
    // Arrange
    let entry_count = 20_000_usize;
    let entry = concat!(
        r#"{"id":ID,"displayText":"é𝄞\u0000ID","displaySuffix":"<>","secondaryText":"System.Text","filterText":"é𝄞ID","sortText":"é𝄞ID","#,
        r#""kind":"class","accessibility":"internal","isFromUnimportedNamespace":true,"isPreselected":false,"insertionText":null}"#,
    );
    let entry_texts: Vec<String> = (0..entry_count).map(|id| entry.replace("ID", &id.to_string())).collect();
    let line = format!(
        r#"{{"type":"completionResponse","body":{{"requestId":1,"outcome":{{"kind":"completed","start":0,"end":3,"entries":[{}],"isSuggestionModeRequired":false}}}}}}"#,
        entry_texts.join(",")
    );

    // Act
    let result = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::CompletionResponse(response)) = result else {
        panic!("a huge but well-formed completion list decodes: {:?}", result.as_ref().map(|_| ()));
    };
    let CompletionOutcome::Completed { entries, .. } = response.outcome else {
        panic!("the outcome is the completed one sent: {:?}", response.outcome);
    };
    assert_eq!(entries.len(), entry_count);
    assert!(entries.iter().all(|decoded| decoded.display_text.starts_with("é𝄞\0")), "every entry keeps its multi-byte and NUL characters");
}

/// Covers TESTEXP-124 and TESTEXP-130: a line about tests that is not a message of this version is refused whole, whatever is wrong with it. Each case is a
/// well-formed line with one thing changed, so that nothing but the change can be what is refused.
#[test]
fn decode_message_from_host_when_the_start_of_a_test_run_is_malformed_should_return_invalid_message() {
    // Arrange
    let one_megabyte_number = "7".repeat(1_048_576);
    let long_test_count = format!(r#""testCount":{one_megabyte_number}"#);
    let two_messages = format!(r#""testCount":2}}}}{TEST_RUN_STARTED_LINE}"#);
    let cases = [
        ("a negative request", r#""requestId":1"#, r#""requestId":-1"#),
        ("a request that is text", r#""requestId":1"#, r#""requestId":"1""#),
        ("a request past 64 bits", r#""requestId":1"#, r#""requestId":18446744073709551616"#),
        ("no request", r#""requestId":1,"#, ""),
        ("a request named twice", r#""requestId":1,"#, r#""requestId":1,"requestId":2,"#),
        ("a negative test count", r#""testCount":2"#, r#""testCount":-2"#),
        ("a test count past 32 bits", r#""testCount":2"#, r#""testCount":4294967296"#),
        ("a test count of a megabyte of digits", r#""testCount":2"#, &long_test_count),
        ("a body that is a text", r#"{"requestId":1,"testCount":2}"#, r#""requestId=1 testCount=2""#),
        ("a body that is null", r#"{"requestId":1,"testCount":2}"#, "null"),
        ("a body of another message", r#"{"requestId":1,"testCount":2}"#, r#"{"requestId":1,"outputs":[]}"#),
        ("two messages on one line", r#""testCount":2}}"#, &two_messages),
        ("a byte-order mark before the message", r#"{"type""#, "\u{FEFF}{\"type\""),
        ("a type in other letters", "testRunStartedNotification", "TestRunStartedNotification"),
    ];

    for (case, from, to) in cases {
        let line = TEST_RUN_STARTED_LINE.replace(from, to);

        // Act
        let unchanged = decode_message_from_host(TEST_RUN_STARTED_LINE);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, TEST_RUN_STARTED_LINE, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line decodes before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers TESTEXP-123 and TESTEXP-130: a list of tests with one thing wrong in it is refused whole. Each case is a well-formed line with one thing changed.
#[test]
fn decode_message_from_host_when_a_list_of_discovered_tests_is_malformed_should_return_invalid_message() {
    // Arrange
    let deep_nesting = format!("{}{}", "[".repeat(1_000), "]".repeat(1_000));
    let nested_tests = format!(r#""tests":[{deep_nesting},{{"#);
    let cases = [
        ("tests that are an object", r#""tests":[{"#, r#""tests":{"a":{"#),
        ("a test that is null", r#""tests":[{"#, r#""tests":[null,{"#),
        ("tests nested 1,000 levels deep", r#""tests":[{"#, &nested_tests),
        ("a name that is half a character", r#""name":"C""#, r#""name":"\uD834""#),
        ("a name with a raw control character", r#""name":"C""#, "\"name\":\"C\u{0}\""),
        ("a negative source line", r#""sourceLine":7"#, r#""sourceLine":-7"#),
        ("a source line past 32 bits", r#""sourceLine":7"#, r#""sourceLine":4294967296"#),
        ("a source line that is not whole", r#""sourceLine":7"#, r#""sourceLine":7.5"#),
        ("a trait without its value", r#","value":"Fast""#, ""),
        ("a trait with a field of its own", r#","value":"Fast""#, r#","value":"Fast","kind":1"#),
        ("traits that are one text", r#"[{"name":"Category","value":"Fast"}]"#, r#""Category=Fast""#),
        ("a last mark that is a number", r#""isLast":true"#, r#""isLast":1"#),
        ("a truncated list of tests", r#","value":"Fast"}]}],"isLast":true}}"#, r#","val"#),
    ];

    for (case, from, to) in cases {
        let line = TESTS_DISCOVERED_LINE.replace(from, to);

        // Act
        let unchanged = decode_message_from_host(TESTS_DISCOVERED_LINE);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, TESTS_DISCOVERED_LINE, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line decodes before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers TESTEXP-125 to TESTEXP-128 and TESTEXP-130: results, outputs and the two responses with one thing wrong in them are refused whole. Each case is a
/// well-formed line with one thing changed.
#[test]
fn decode_message_from_host_when_results_outputs_or_a_response_about_tests_are_malformed_should_return_invalid_message() {
    // Arrange
    let results = TEST_RESULTS_LINE
        .strip_suffix("}}")
        .and_then(|line| line.split_once(r#""results":"#))
        .map(|(_, results)| results)
        .expect("the line of results ends with its results");
    let cases = [
        ("an outcome the protocol does not define", TEST_RESULTS_LINE, r#""outcome":"failed""#, r#""outcome":"crashed""#),
        ("an outcome that is a number", TEST_RESULTS_LINE, r#""outcome":"failed""#, r#""outcome":1"#),
        ("an outcome that is a list", TEST_RESULTS_LINE, r#""outcome":"failed""#, r#""outcome":["failed","passed"]"#),
        ("a negative duration", TEST_RESULTS_LINE, r#""durationMicroseconds":12"#, r#""durationMicroseconds":-12"#),
        ("a duration past 64 bits", TEST_RESULTS_LINE, r#""durationMicroseconds":12"#, r#""durationMicroseconds":18446744073709551616"#),
        ("a message that is a number", TEST_RESULTS_LINE, r#""message":"m""#, r#""message":7"#),
        ("a stack trace that is half a character", TEST_RESULTS_LINE, r#""stackTrace":"s""#, r#""stackTrace":"\uDD1E""#),
        ("a result without its test", TEST_RESULTS_LINE, r#""testIdentifier":"a|1","#, ""),
        ("a started test that is an object", TEST_RESULTS_LINE, r#"["a|2"]"#, r#"[{"testIdentifier":"a|2"}]"#),
        ("results that are a count", TEST_RESULTS_LINE, results, "1"),
        ("a result that is its test", TEST_RESULTS_LINE, results, r#"["a|1"]"#),
        ("a severity the protocol does not define", TEST_OUTPUT_LINE, r#""severity":"warning""#, r#""severity":"fatal""#),
        ("an output without its text", TEST_OUTPUT_LINE, r#""text":"t""#, r#""text":null"#),
        ("outputs that are an object", TEST_OUTPUT_LINE, r#"[{"severity":"warning","text":"t"}]"#, r#"{"severity":"warning","text":"t"}"#),
        ("an outcome of a build", DISCOVER_TESTS_RESPONSE_LINE, r#""outcome":"completed""#, r#""outcome":"succeeded""#),
        ("a negative project count", DISCOVER_TESTS_RESPONSE_LINE, r#""testProjectCount":2"#, r#""testProjectCount":-2"#),
        ("a project path that is a number", DISCOVER_TESTS_RESPONSE_LINE, r#"["b.csproj"]"#, "[7]"),
        ("a response of the other request", DISCOVER_TESTS_RESPONSE_LINE, "testProjectCount", "missingTestCount"),
        ("an outcome of a test", RUN_TESTS_RESPONSE_LINE, r#""outcome":"completed""#, r#""outcome":"passed""#),
        ("a negative missing count", RUN_TESTS_RESPONSE_LINE, r#""missingTestCount":2"#, r#""missingTestCount":-2"#),
        ("a duration that is text", RUN_TESTS_RESPONSE_LINE, r#""durationMilliseconds":5"#, r#""durationMilliseconds":"5""#),
        ("a response without its paths", RUN_TESTS_RESPONSE_LINE, r#""notBuiltProjectPaths":["b.csproj"],"#, ""),
    ];

    for (case, well_formed, from, to) in cases {
        let line = well_formed.replace(from, to);

        // Act
        let unchanged = decode_message_from_host(well_formed);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line decodes before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers TESTEXP-125 and TESTEXP-130: far more results than a well-behaved host puts in one notification, each with long texts, decode one by one.
#[test]
fn decode_message_from_host_when_a_batch_of_test_results_is_huge_should_decode_every_result() {
    // Arrange
    let result_count = 20_000_usize;
    let result_text = concat!(
        r#"{"testIdentifier":"é𝄞|ID","outcome":"processEnded","durationMicroseconds":ID,"message":"é𝄞\u0000ID","stackTrace":"   at A.B()\r\n   at A.C()","#,
        r#""standardOutput":"\u001B[31mID\u001B[0m","isTextCut":true}"#,
    );
    let result_texts: Vec<String> = (0..result_count).map(|number| result_text.replace("ID", &number.to_string())).collect();
    let started_texts: Vec<String> = (0..result_count).map(|number| format!(r#""é𝄞|{number}""#)).collect();
    let line = format!(
        r#"{{"type":"testResultsNotification","body":{{"requestId":1,"startedTestIdentifiers":[{}],"results":[{}]}}}}"#,
        started_texts.join(","),
        result_texts.join(",")
    );

    // Act
    let decoded = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::TestResultsNotification(notification)) = decoded else {
        panic!("a huge but well-formed batch of results decodes: {:?}", decoded.as_ref().map(|_| ()));
    };
    assert_eq!(notification.started_test_identifiers.len(), result_count);
    assert_eq!(notification.results.len(), result_count);
    assert!(notification.results.iter().all(|result| result.outcome == TestOutcome::ProcessEnded && result.is_text_cut), "every result keeps how it ended");
    assert!(
        notification.results.iter().all(|result| result.message.as_deref().is_some_and(|message| message.starts_with("é𝄞\0"))),
        "every message keeps its multi-byte and NUL characters"
    );
    assert!(
        notification.results.iter().all(|result| result.standard_output.as_deref().is_some_and(|output| output.starts_with('\u{1B}'))),
        "every output keeps its control characters"
    );
}

/// Covers TESTEXP-123 and TESTEXP-130: a list of tests as long as a large solution has decodes test by test, with every trait.
#[test]
fn decode_message_from_host_when_a_list_of_discovered_tests_is_huge_should_decode_every_test() {
    // Arrange
    let test_count = 20_000_usize;
    let test_text = concat!(
        r#"{"identifier":"a|ID","fullyQualifiedName":"Shop.Tests.CartTests.Adds_ID","name":"Adds_ID(text: \"é𝄞\\n\u0000\")","namespaceName":"Shop.Tests","#,
        r#""className":"CartTests","methodName":"Adds_ID","sourcePath":null,"sourceLine":null,"#,
        r#""traits":[{"name":"Category","value":"ID"},{"name":"Category","value":"ID"},{"name":"","value":""}]}"#,
    );
    let test_texts: Vec<String> = (0..test_count).map(|number| test_text.replace("ID", &number.to_string())).collect();
    let line = format!(
        r#"{{"type":"testsDiscoveredNotification","body":{{"requestId":1,"projectPath":"a.csproj","targetFramework":"net10.0","tests":[{}],"isLast":false}}}}"#,
        test_texts.join(",")
    );

    // Act
    let decoded = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::TestsDiscoveredNotification(notification)) = decoded else {
        panic!("a huge but well-formed list of tests decodes: {:?}", decoded.as_ref().map(|_| ()));
    };
    assert_eq!(notification.tests.len(), test_count);
    assert!(notification.tests.iter().all(|test| test.traits.len() == 3 && test.name.ends_with("\\n\0\")")), "every test keeps its traits and its characters");
    assert!(!notification.is_last);
}

/// Covers TESTEXP-126 and TESTEXP-130: a text of any length, with any characters, arrives as it was written.
#[test]
fn decode_message_from_host_when_a_test_output_is_very_long_should_keep_every_character() {
    // Arrange
    let repeat_count = 262_144_usize;
    let escaped_piece = r#"é𝄞\u0000\u001B[0m\r\n\t\"\\</script>"#;
    let piece = "é𝄞\0\u{1B}[0m\r\n\t\"\\</script>";
    let line = format!(
        r#"{{"type":"testOutputNotification","body":{{"requestId":1,"outputs":[{{"severity":"error","text":"{}"}},{{"severity":"information","text":""}}]}}}}"#,
        escaped_piece.repeat(repeat_count)
    );

    // Act
    let decoded = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::TestOutputNotification(notification)) = decoded else {
        panic!("a very long but well-formed output decodes: {:?}", decoded.as_ref().map(|_| ()));
    };
    let [long_output, empty_output] = notification.outputs.as_slice() else {
        panic!("both outputs decode: {} outputs", notification.outputs.len());
    };
    assert_eq!(long_output.severity, TestOutputSeverity::Error);
    assert_eq!(long_output.text.len(), piece.len() * repeat_count);
    assert!(long_output.text.starts_with(piece) && long_output.text.ends_with(piece), "the text keeps its characters from its first to its last");
    assert_eq!((empty_output.severity, empty_output.text.as_str()), (TestOutputSeverity::Information, ""));
}
