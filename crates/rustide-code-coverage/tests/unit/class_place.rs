//! Unit tests for [`class_place`].

use rustide_workspace::SourcePosition;

use crate::class_place::class_place;

/// A file with three types, one inside another, and words that only look like a declaration.
const TEXT: &str = "namespace Shop;\n// class Cart is below\npublic sealed class Cart\n{\n    record struct Line(int Count)\n    {\n        int half => Count / 2;\n    }\n\n    int count = 1;\n}\nclass CartList<T>\n{\n    T first = Get();\n}\n";

/// Covers COVERAGE-056: the place is the name where the class is declared, before its first line with results.
#[test]
fn class_place_when_the_class_is_declared_should_be_at_its_name() {
    // Arrange
    let classes = [("Shop.Cart", 10), ("Shop.Cart/Line", 7), ("Shop.CartList`1", 14)];

    // Act
    let places = classes.map(|(class, line)| class_place(TEXT, class, line));

    // Assert
    let expected = [(3, 21), (5, 19), (12, 7)].map(|(line, column)| SourcePosition { line, column: Some(column) });
    assert_eq!(places, expected);
}

/// Covers COVERAGE-056: without a declaration, and in a text that is shorter now, the place is the first line with results.
#[test]
fn class_place_when_nothing_declares_the_class_should_be_the_first_line_with_results() {
    // Act
    let places = [(TEXT, "Shop.Basket"), ("", "Shop.Cart"), (TEXT, "")].map(|(text, class)| class_place(text, class, 10));

    // Assert
    assert_eq!(places, [SourcePosition { line: 10, column: None }; 3]);
}

/// Covers COVERAGE-056: the column counts in UTF-16 units, as those of other tools do.
#[test]
fn class_place_when_other_characters_stand_before_the_name_should_count_utf16_units() {
    // Act
    let place = class_place("/* \u{1F6D2} */ class Cart { }", "Cart", 1);

    // Assert
    assert_eq!(place, SourcePosition { line: 1, column: Some(16) });
}
