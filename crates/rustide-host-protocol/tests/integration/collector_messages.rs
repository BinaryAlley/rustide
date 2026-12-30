//! Tests for the messages about collectors that take part in a run of tests (TESTEXP-100 in specs/test/test-explorer.md) and for the name of an assembly
//! (COVERAGE-060 in specs/test/code-coverage.md), as lines of JSON: what is written on the wire is the contract with the language host.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::{Value, json};

/// A well-formed message that has a collector take part, with every field.
fn joining() -> Value {
    json!({ "type": "useTestCollectorsNotification", "body": { "requestId": 3, "collectors": [{
        "name": "Counter",
        "inProcessTypeName": "Counting.InProcess",
        "assemblyPath": "C:/tools/net8.0/counting.dll",
        "dotnetFrameworkAssemblyPath": "C:/tools/netstandard2.0/counting.dll",
        "settings": [{ "name": "Format", "value": "json" }],
        "filesFolder": "C:/results/7/files",
        "keptFolder": "C:/results/7/kept",
        "keptAssemblyNames": ["Shop.Core"],
    }] } })
}

/// A well-formed message that says what a collector left, with every field.
fn collected() -> Value {
    json!({ "type": "testsCollectedNotification", "body": {
        "requestId": 3,
        "collectorName": "Counter",
        "projectPath": "C:/Shop/Shop.Tests.csproj",
        "targetFramework": "net11.0",
        "filePaths": ["C:/results/7/files/0-0-counts.json"],
        "messages": [{ "severity": "warning", "text": "no symbols" }],
    } })
}

/// A well-formed message about an evaluated project whose assembly has a name.
fn evaluated() -> Value {
    json!({ "type": "projectEvaluatedNotification", "body": { "requestId": 1, "projectPath": "C:/Shop/Shop.csproj", "outcome": { "kind": "evaluated", "project": {
        "isWebProject": false, "isTestProject": false, "isSdkStyle": true, "propertiesFolder": null, "targetFrameworks": [], "rootNamespace": null,
        "languageVersion": null, "items": [], "itemPatterns": [], "packageReferences": [], "projectReferences": [], "frameworkReferences": [], "analyzers": [],
        "startTarget": null, "restore": null, "assemblyName": "Shop.Core",
    } } } })
}

/// Returns `message` with `value` in the place of what is at `pointer`.
fn with(message: &Value, pointer: &str, value: Value) -> Value {
    let mut changed = message.clone();
    let place = changed.pointer_mut(pointer);
    assert!(place.is_some(), "the message has no {pointer}");
    if let Some(found) = place {
        *found = value;
    }
    changed
}

/// Returns `message` once without each field of the object at `pointer`, and once for each value that the field cannot have. `may_be_null` names the fields
/// that need not have a value.
fn spoiled(message: &Value, pointer: &str, may_be_null: &[&str]) -> Vec<(String, Value)> {
    let fields = message.pointer(pointer).and_then(Value::as_object).cloned().unwrap_or_default();
    assert!(!fields.is_empty(), "the message has no object with fields at {pointer}");
    let mut with_another = fields.clone();
    with_another.insert("extra".to_owned(), json!(1));
    let mut cases = vec![(format!("{pointer} with a field that the protocol does not define"), with(message, pointer, Value::Object(with_another)))];
    for field in fields.keys() {
        let place = format!("{pointer}/{field}");
        if !may_be_null.contains(&field.as_str()) {
            let mut without = fields.clone();
            without.remove(field);
            cases.push((format!("without {place}"), with(message, pointer, Value::Object(without))));
            cases.push((format!("{place} is null"), with(message, &place, Value::Null)));
        }
        // No field of these messages is a boolean, a number with a fraction or an object.
        for value in [json!(true), json!(1.5), json!({ "a": 1 }), json!([1.5]), json!([null])] {
            cases.push((format!("{place} is {value}"), with(message, &place, value)));
        }
    }
    cases
}

/// Covers TESTEXP-100: every value that a collector and its host can say is read, and written again the same.
#[test]
fn decode_message_from_host_when_line_says_what_was_collected_should_keep_every_value() {
    // Arrange
    let many: Vec<String> = (0..10_000).map(|number| format!("C:/results/7/files/{number}.json")).collect();
    let cases = [
        ("one file", collected()),
        ("no file and no message", with(&with(&collected(), "/body/filePaths", json!([])), "/body/messages", json!([]))),
        ("the largest number", with(&collected(), "/body/requestId", json!(u64::MAX))),
        ("other characters", with(&collected(), "/body/projectPath", json!("C:/É𝄞/\0\r\n\u{202E}.csproj"))),
        ("empty names", with(&with(&collected(), "/body/collectorName", json!("")), "/body/targetFramework", json!(""))),
        ("many files", with(&collected(), "/body/filePaths", json!(many))),
        ("a text of 16 MB", with(&collected(), "/body/messages/0/text", json!("a".repeat(16 * 1024 * 1024)))),
    ];

    for (case, sent) in cases {
        // Act
        let decoded = decode_message_from_host(&sent.to_string());

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        assert!(written.is_ok_and(|message| message == sent), "case: {case}");
    }
}

/// Covers TESTEXP-100: a message that lacks something, has a wrong type or says more than the protocol defines is none.
#[test]
fn decode_message_from_host_when_what_was_collected_is_malformed_should_return_invalid_message() {
    // Arrange
    let message = collected();
    let mut cases = spoiled(&message, "/body", &[]);
    cases.extend(spoiled(&message, "/body/messages/0", &[]));
    cases.extend([
        ("a negative number".to_owned(), with(&message, "/body/requestId", json!(-1))),
        ("a number that is a text".to_owned(), with(&message, "/body/requestId", json!("3"))),
        ("a severity that is not defined".to_owned(), with(&message, "/body/messages/0/severity", json!("fatal"))),
        ("a severity in other letters".to_owned(), with(&message, "/body/messages/0/severity", json!("Warning"))),
        ("one path instead of a list".to_owned(), with(&message, "/body/filePaths", json!("C:/results/7/files/0.json"))),
        ("the message to the host".to_owned(), joining()),
    ]);

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line.to_string());

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}: unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers TESTEXP-100: a line that is cut off anywhere, or has a field twice, is no message.
#[test]
fn decode_message_from_host_when_what_was_collected_is_cut_off_should_return_invalid_message() {
    // Arrange
    let line = collected().to_string();
    let mut lines: Vec<String> = (0..line.len()).filter_map(|end| line.get(..end)).map(str::to_owned).collect();
    lines.push(line.replacen("\"requestId\":3", "\"requestId\":3,\"requestId\":4", 1));

    for changed in lines {
        // Act
        let result = decode_message_from_host(&changed);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "{changed}");
    }
}

/// Covers TESTEXP-100: the message to the host is read as it is written, also without a collector and without an assembly for the .NET Framework.
#[test]
fn message_to_host_when_line_has_collectors_take_part_should_keep_every_value() {
    // Arrange
    let collector = joining().pointer("/body/collectors/0").cloned().unwrap_or_default();
    let twice = json!([{ "name": "Include", "value": "a" }, { "name": "Include", "value": "" }]);
    let cases = [
        ("one collector", joining()),
        ("no collector", with(&joining(), "/body/collectors", json!([]))),
        ("many collectors", with(&joining(), "/body/collectors", json!(vec![collector; 100]))),
        ("none for the .NET Framework", with(&joining(), "/body/collectors/0/dotnetFrameworkAssemblyPath", Value::Null)),
        ("a setting that is there twice", with(&joining(), "/body/collectors/0/settings", twice)),
        ("no names", with(&joining(), "/body/collectors/0/keptAssemblyNames", json!([]))),
        ("the largest number", with(&joining(), "/body/requestId", json!(u64::MAX))),
    ];

    for (case, sent) in cases {
        // Act
        let decoded = serde_json::from_value::<MessageToHost>(sent.clone());

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers TESTEXP-100: a message to the host that lacks something, has a wrong type or says more than the protocol defines is none.
#[test]
fn message_to_host_when_collectors_are_malformed_should_be_refused() {
    // Arrange
    let message = joining();
    let mut cases = spoiled(&message, "/body", &[]);
    cases.extend(spoiled(&message, "/body/collectors/0", &["dotnetFrameworkAssemblyPath"]));
    cases.extend(spoiled(&message, "/body/collectors/0/settings/0", &[]));
    cases.extend([
        ("a negative number".to_owned(), with(&message, "/body/requestId", json!(-1))),
        ("a setting that is a text".to_owned(), with(&message, "/body/collectors/0/settings/0", json!("Format=json"))),
    ]);

    for (case, line) in cases {
        // Act
        let result = serde_json::from_value::<MessageToHost>(line);

        // Assert
        assert!(result.is_err(), "case: {case}: the message was read");
    }
}

/// Covers COVERAGE-060: the name of an assembly is a text or not there, and nothing else is taken for one.
#[test]
fn decode_message_from_host_when_the_name_of_an_assembly_is_no_text_should_return_invalid_message() {
    // Arrange
    let place = "/body/outcome/project/assemblyName";
    let long = "a".repeat(1_048_576);
    let valid = ["", "Shop.Core", "É𝄞\0", &long].map(|name| with(&evaluated(), place, json!(name)));
    let malformed = [json!(1), json!(true), json!(["Shop.Core"]), json!({ "name": "Shop.Core" })].map(|value| with(&evaluated(), place, value));

    // Act
    let read = valid.each_ref().map(|line| decode_message_from_host(&line.to_string()).ok().and_then(|message| serde_json::to_value(&message).ok()));
    let refused = malformed.each_ref().map(|line| decode_message_from_host(&line.to_string()));

    // Assert
    for (written, sent) in read.iter().zip(&valid) {
        assert_eq!(written.as_ref().and_then(|message| message.pointer(place)), sent.pointer(place));
    }
    for (result, line) in refused.iter().zip(&malformed) {
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "{:?}", line.pointer(place));
    }
}
