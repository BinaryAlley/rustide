//! Unit tests for [`TestsDiscoveredNotification`].

use proptest::{collection, option, prelude::*};

use crate::{DiscoveredTest, RequestId, TestTrait, TestsDiscoveredNotification};

/// The JSON of a notification that names a test method with everything the protocol can say about it, and a test of which only its names are known.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","tests":["#,
    r#"{"identifier":"shop-tests|net10.0|1","fullyQualifiedName":"Shop.Tests.CartTests.Adds_the_price","name":"Adds_the_price(price: 3)","#,
    r#""namespaceName":"Shop.Tests","className":"CartTests","methodName":"Adds_the_price","sourcePath":"C:/Shop/Shop.Tests/CartTests.cs","sourceLine":12,"#,
    r#""traits":[{"name":"Category","value":"Fast"},{"name":"é𝄞","value":""}]},"#,
    r#"{"identifier":"shop-tests|net10.0|2","fullyQualifiedName":"A loose test","name":"A loose test","namespaceName":null,"className":null,"#,
    r#""methodName":null,"sourcePath":null,"sourceLine":null,"traits":[]}],"isLast":true}"#,
);

/// Returns the notification [`EXAMPLE`] is the JSON of.
fn example() -> TestsDiscoveredNotification {
    TestsDiscoveredNotification {
        request_id: RequestId::new(3),
        project_path: "C:/Shop/Shop.Tests/Shop.Tests.csproj".to_owned(),
        target_framework: "net10.0".to_owned(),
        tests: vec![
            DiscoveredTest {
                identifier: "shop-tests|net10.0|1".to_owned(),
                fully_qualified_name: "Shop.Tests.CartTests.Adds_the_price".to_owned(),
                name: "Adds_the_price(price: 3)".to_owned(),
                namespace_name: Some("Shop.Tests".to_owned()),
                class_name: Some("CartTests".to_owned()),
                method_name: Some("Adds_the_price".to_owned()),
                source_path: Some("C:/Shop/Shop.Tests/CartTests.cs".to_owned()),
                source_line: Some(12),
                traits: vec![TestTrait { name: "Category".to_owned(), value: "Fast".to_owned() }, TestTrait { name: "é𝄞".to_owned(), value: String::new() }],
            },
            DiscoveredTest {
                identifier: "shop-tests|net10.0|2".to_owned(),
                fully_qualified_name: "A loose test".to_owned(),
                name: "A loose test".to_owned(),
                namespace_name: None,
                class_name: None,
                method_name: None,
                source_path: None,
                source_line: None,
                traits: Vec::new(),
            },
        ],
        is_last: true,
    }
}

/// Covers TESTEXP-123: the fields of the notification, of each test and of each trait in the order of the tables, and each `null` written.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a notification always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
}

/// Covers TESTEXP-123.
#[test]
fn deserialize_when_given_the_wire_format_should_return_the_notification() {
    // Act
    let notification: TestsDiscoveredNotification = serde_json::from_str(EXAMPLE).expect("the example is the wire format");

    // Assert
    assert_eq!(notification, example());
}

/// Covers TESTEXP-123: the list of tests may be empty, and a notification that is not the last one says so.
#[test]
fn serialize_when_no_test_is_named_should_write_an_empty_list() {
    // Arrange
    let notification = TestsDiscoveredNotification { tests: Vec::new(), is_last: false, ..example() };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","tests":[],"isLast":false}"#);
    assert_eq!(serde_json::from_str::<TestsDiscoveredNotification>(&json).expect("serialized output always deserializes"), notification);
}

/// Covers TESTEXP-123: a notification, a test or a trait with a field that is not listed is rejected.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("on the notification", EXAMPLE.replace("{\"requestId\"", "{\"extra\":1,\"requestId\"")),
        ("on a test", EXAMPLE.replace("{\"identifier\":\"shop-tests|net10.0|2\"", "{\"extra\":1,\"identifier\":\"shop-tests|net10.0|2\"")),
        ("on a trait", EXAMPLE.replace("{\"name\":\"Category\"", "{\"extra\":1,\"name\":\"Category\"")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<TestsDiscoveredNotification>(&json);

        // Assert
        let error = result.expect_err("a notification the protocol does not define must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-123.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", EXAMPLE.replace(r#""requestId":3,"#, "")),
        ("projectPath", EXAMPLE.replace(r#""projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","#, "")),
        ("targetFramework", EXAMPLE.replace(r#""targetFramework":"net10.0","#, "")),
        ("isLast", EXAMPLE.replace(r#","isLast":true"#, "")),
        ("identifier", EXAMPLE.replace(r#""identifier":"shop-tests|net10.0|2","#, "")),
        ("fullyQualifiedName", EXAMPLE.replace(r#""fullyQualifiedName":"A loose test","#, "")),
        ("name", EXAMPLE.replace(r#""name":"A loose test","#, "")),
        ("traits", EXAMPLE.replace(r#","traits":[]"#, "")),
        ("value", EXAMPLE.replace(r#","value":"Fast""#, "")),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<TestsDiscoveredNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {field}: the example does not hold what the case leaves out");
        let error = result.expect_err("a notification without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-123: each field holds what the tables say and nothing else.
#[test]
fn deserialize_when_a_field_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("no target framework", r#""targetFramework":"net10.0""#, r#""targetFramework":null"#),
        ("a last mark that is text", r#""isLast":true"#, r#""isLast":"true""#),
        ("a last mark that is a number", r#""isLast":true"#, r#""isLast":1"#),
        ("an identifier that is a number", r#""identifier":"shop-tests|net10.0|2""#, r#""identifier":2"#),
        ("no name", r#""name":"A loose test""#, r#""name":null"#),
        ("a class name that is a list", r#""className":"CartTests""#, r#""className":["CartTests"]"#),
        ("a source line that is text", r#""sourceLine":12"#, r#""sourceLine":"12""#),
        ("a negative source line", r#""sourceLine":12"#, r#""sourceLine":-12"#),
        ("a source line with a fraction", r#""sourceLine":12"#, r#""sourceLine":12.5"#),
        ("a source line past 32 bits", r#""sourceLine":12"#, r#""sourceLine":4294967296"#),
        ("traits that are null", r#""traits":[]"#, r#""traits":null"#),
        ("a trait that is text", r#"{"name":"Category","value":"Fast"}"#, r#""Category=Fast""#),
        ("a trait without a value", r#""value":"Fast""#, r#""value":null"#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<TestsDiscoveredNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers TESTEXP-123: a list is a list, also when it is empty.
#[test]
fn deserialize_when_the_tests_are_not_a_list_should_fail() {
    // Arrange
    let cases =
        [("null", "null"), ("an object", "{}"), ("a text", r#""none""#), ("a list of null", "[null]"), ("a list of texts", r#"["shop-tests|net10.0|1"]"#)];

    for (case, tests) in cases {
        let json = format!(r#"{{"requestId":3,"projectPath":"a.csproj","targetFramework":"net10.0","tests":{tests},"isLast":true}}"#);

        // Act
        let result = serde_json::from_str::<TestsDiscoveredNotification>(&json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for one trait.
fn test_trait() -> impl Strategy<Value = TestTrait> {
    ("\\PC{0,16}", "\\PC{0,16}").prop_map(|(name, value)| TestTrait { name, value })
}

/// Returns a strategy for one test.
fn discovered_test() -> impl Strategy<Value = DiscoveredTest> {
    (
        ("\\PC{0,32}", "\\PC{0,32}", "\\PC{0,32}"),
        (option::of("\\PC{0,16}"), option::of("\\PC{0,16}"), option::of("\\PC{0,16}")),
        option::of(("\\PC{0,32}", 0..=u32::MAX)),
        collection::vec(test_trait(), 0..=3),
    )
        .prop_map(|((identifier, fully_qualified_name, name), (namespace_name, class_name, method_name), source, traits)| {
            let (source_path, source_line) = source.unzip();
            DiscoveredTest { identifier, fully_qualified_name, name, namespace_name, class_name, method_name, source_path, source_line, traits }
        })
}

proptest! {
    /// Covers TESTEXP-123.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        project_path in "\\PC{0,32}",
        target_framework in "\\PC{0,16}",
        tests in collection::vec(discovered_test(), 0..=3),
        is_last in any::<bool>(),
    ) {
        // Arrange
        let notification = TestsDiscoveredNotification { request_id: RequestId::new(request_id), project_path, target_framework, tests, is_last };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: TestsDiscoveredNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
