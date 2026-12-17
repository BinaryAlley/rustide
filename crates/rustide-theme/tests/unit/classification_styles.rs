//! Unit tests for [`ClassificationStyles`].

use crate::{ClassificationStyle, ClassificationStyles, ThemeColor};

/// A style in red, not underlined.
const RED: ClassificationStyle = ClassificationStyle { color: ThemeColor::rgb(0xFF, 0x00, 0x00), is_underlined: false };

/// A style in green, not underlined.
const GREEN: ClassificationStyle = ClassificationStyle { color: ThemeColor::rgb(0x00, 0xFF, 0x00), is_underlined: false };

/// A style in blue, underlined.
const BLUE_UNDERLINED: ClassificationStyle = ClassificationStyle { color: ThemeColor::rgb(0x00, 0x00, 0xFF), is_underlined: true };

#[test]
fn style_for_when_the_name_is_styled_should_return_its_style() {
    // Arrange
    let styles = ClassificationStyles::new(vec![("keyword", RED), ("type.class", GREEN), ("link", BLUE_UNDERLINED)]);

    // Act
    let found = ["keyword", "type.class", "link"].map(|name| styles.style_for(name));

    // Assert
    assert_eq!(found, [Some(RED), Some(GREEN), Some(BLUE_UNDERLINED)]);
}

#[test]
fn style_for_when_only_the_parent_is_styled_should_return_the_parents_style() {
    // Arrange
    let styles = ClassificationStyles::new(vec![("type", GREEN)]);

    // Act
    let found = styles.style_for("type.class");

    // Assert
    assert_eq!(found, Some(GREEN));
}

#[test]
fn style_for_when_ancestors_are_styled_should_return_the_nearest_ones_style() {
    // Arrange
    let cases = [
        ("the parent and the grandparent are styled", vec![("a", RED), ("a.b", GREEN)], Some(GREEN)),
        ("only the grandparent is styled", vec![("a", RED)], Some(RED)),
        ("the grandparent is styled after the parent", vec![("a.b", GREEN), ("a", RED)], Some(GREEN)),
        ("the name itself and its ancestors are styled", vec![("a", RED), ("a.b", GREEN), ("a.b.c", BLUE_UNDERLINED)], Some(BLUE_UNDERLINED)),
    ];

    for (case, entries, expected) in cases {
        let styles = ClassificationStyles::new(entries);

        // Act
        let found = styles.style_for("a.b.c");

        // Assert
        assert_eq!(found, expected, "case: {case}");
    }
}

#[test]
fn style_for_when_neither_the_name_nor_an_ancestor_is_styled_should_return_none() {
    // Arrange
    let styles = ClassificationStyles::new(vec![("keyword", RED), ("type.class", GREEN), ("type", BLUE_UNDERLINED)]);
    let cases = [
        ("an unrelated name", "comment"),
        ("an unrelated dotted name", "comment.documentation"),
        ("the parent of a styled name", "string"),
        ("a name that only starts with a styled name", "keywords"),
        ("a name whose first part only starts with a styled name", "typewriter.ribbon"),
        ("the empty name", ""),
    ];

    for (case, name) in cases {
        // Act
        let found = styles.style_for(name);

        // Assert
        assert_eq!(found, None, "case: {case}");
    }
}

#[test]
fn style_for_when_a_child_is_styled_should_not_style_its_parent() {
    // Arrange
    let styles = ClassificationStyles::new(vec![("type.class", GREEN)]);

    // Act
    let found = styles.style_for("type");

    // Assert
    assert_eq!(found, None);
}

#[test]
fn style_for_when_a_name_is_repeated_should_return_the_last_entrys_style() {
    // Arrange
    let styles = ClassificationStyles::new(vec![("keyword", RED), ("comment", BLUE_UNDERLINED), ("keyword", GREEN)]);

    // Act
    let found = styles.style_for("keyword");

    // Assert
    assert_eq!(found, Some(GREEN));
}

#[test]
fn style_for_when_a_repeated_name_is_reached_through_its_child_should_return_the_last_entrys_style() {
    // Arrange
    let styles = ClassificationStyles::new(vec![("type", RED), ("type", GREEN)]);

    // Act
    let found = styles.style_for("type.struct");

    // Assert
    assert_eq!(found, Some(GREEN));
}

#[test]
fn style_for_when_nothing_is_styled_should_return_none() {
    // Arrange
    let styles = ClassificationStyles::default();

    // Act
    let found = styles.style_for("keyword");

    // Assert
    assert_eq!(found, None);
}
