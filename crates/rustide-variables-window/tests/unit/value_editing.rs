//! Unit tests for [`is_other_value`] and [`reason_of`].

use rustide_debug_adapter::EvaluatedValue;
use rustide_text::ByteOffset;
use rustide_user_interface::ExpressionEnd;

use super::{is_other_value, reason_of};

/// Returns the value `text` of the type `type_name`.
fn value(text: &str, type_name: &str) -> EvaluatedValue {
    EvaluatedValue { text: text.to_owned(), type_name: Some(type_name.to_owned()), members: None, named_count: None }
}

/// Covers VARIABLES-092: a value counts as not taken only when it is surely another one, not when it was converted on the way.
#[test]
fn is_other_value_when_types_differ_should_compare_only_numbers() {
    // Arrange
    let cases = [
        (value("5", "int"), value("4", "int"), true),
        (value("5", "int"), value("4", "long"), true),
        (value("\"b\"", "string"), value("\"a\"", "string"), true),
        (value("4", "int"), value("4", "long"), false),
        (value("97 'a'", "char"), value("97", "ushort"), false),
        (value("0", "int"), value("Red", "Shop.Color"), false),
    ];

    for (wanted, now, expected) in cases {
        // Act
        let is_other = is_other_value(&wanted, &now);

        // Assert
        assert_eq!(is_other, expected, "{wanted:?} {now:?}");
    }
}

/// Covers VARIABLES-092: the message of the compiler has its number, and an end that comes with the pause says nothing.
#[test]
fn reason_of_when_the_value_is_wrong_should_have_the_number_of_the_message() {
    // Arrange
    let range = ByteOffset::new(0)..ByteOffset::new(3);
    let wrong = ExpressionEnd::Wrong { message: "Unknown name".to_owned(), code: "CS0103".to_owned(), range, is_in_value: true };

    // Act
    let reasons = [wrong, ExpressionEnd::NeedsLanguageService, ExpressionEnd::RanOn].map(|end| reason_of(&end));

    // Assert
    assert_eq!(reasons[0].as_deref(), Some("error CS0103: Unknown name"));
    assert!(reasons[1].is_some() && reasons[2].is_none(), "{reasons:?}");
}
