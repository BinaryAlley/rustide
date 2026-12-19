//! Unit tests for what a setting allows.

use serde::Deserialize;

use super::*;

/// A type with fewer numbers than the integer inside it.
#[derive(Debug, Deserialize)]
#[serde(try_from = "i64")]
struct Percentage;

impl TryFrom<i64> for Percentage {
    type Error = &'static str;

    fn try_from(number: i64) -> Result<Self, Self::Error> {
        if (0..=100).contains(&number) { Ok(Self) } else { Err("not a percentage") }
    }
}

/// A type with a name for each value.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Pace {
    /// The first.
    VerySlow,
    /// The second.
    Fast,
}

/// A name around another type.
#[derive(Debug, Deserialize)]
struct Wrapped(#[expect(dead_code, reason = "only the type of the value counts")] bool);

/// Returns what `T` allows, whose default is `default`.
fn allowed_by<T: DeserializeOwned>(default: &Value) -> AllowedValues {
    AllowedValues::of::<T>(default, &|value| serde_json::from_value::<T>(value.clone()).is_ok())
}

#[test]
fn of_when_called_should_tell_the_kinds_of_types_apart() {
    // Arrange
    let words = Value::from("words");

    // Act
    let found = [
        allowed_by::<bool>(&Value::from(true)),
        allowed_by::<Wrapped>(&Value::from(true)),
        allowed_by::<Pace>(&Value::from("fast")),
        allowed_by::<String>(&words),
        allowed_by::<Vec<u8>>(&json!([])),
        allowed_by::<Value>(&words),
    ];

    // Assert
    let names = AllowedValues::Choice(&["very-slow", "fast"]);
    assert_eq!(found, [AllowedValues::Boolean, AllowedValues::Boolean, names, AllowedValues::Text, AllowedValues::Text, AllowedValues::Text]);
}

#[test]
fn of_when_the_type_is_a_number_should_find_its_limits() {
    // Arrange
    let inside = Value::from(40);

    // Act
    let found =
        [allowed_by::<u8>(&inside), allowed_by::<i16>(&inside), allowed_by::<i64>(&inside), allowed_by::<u64>(&inside), allowed_by::<Percentage>(&inside)];

    // Assert
    let limits = [(0, 255), (-32_768, 32_767), (i64::MIN, i64::MAX), (0, i64::MAX), (0, 100)];
    assert_eq!(found, limits.map(|(minimum, maximum)| AllowedValues::Number { minimum, maximum }));
}

#[test]
fn of_when_the_default_is_a_limit_itself_should_find_both() {
    for default in [0, 100] {
        // Act
        let found = allowed_by::<Percentage>(&Value::from(default));

        // Assert
        assert_eq!(found, AllowedValues::Number { minimum: 0, maximum: 100 }, "{default}");
    }
}

#[test]
fn to_json_when_called_should_name_the_kind_and_its_limits() {
    // Arrange
    let allowed = [AllowedValues::Boolean, AllowedValues::Number { minimum: 1, maximum: 2 }, AllowedValues::Choice(&["a", "b"]), AllowedValues::Text];

    // Act
    let written = allowed.map(|values| values.to_json());

    // Assert
    let number = json!({ "kind": "number", "minimum": 1, "maximum": 2 });
    assert_eq!(written, [json!({ "kind": "boolean" }), number, json!({ "kind": "choice", "values": ["a", "b"] }), json!({ "kind": "text" })]);
}
