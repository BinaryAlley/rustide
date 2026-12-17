//! Unit tests for [`Classification`].

use std::iter;

use crate::Classification;

#[test]
fn parent_when_the_name_has_several_parts_should_drop_the_last_part() {
    // Arrange
    let cases = [("two parts", "type.class", "type"), ("three parts", "a.b.c", "a.b"), ("a language's own kind", "macro.attribute", "macro")];

    for (case, name, expected) in cases {
        // Act
        let parent = Classification::new(name).parent();

        // Assert
        assert_eq!(parent, Some(Classification::new(expected)), "case: {case}");
    }
}

#[test]
fn parent_when_the_name_has_one_part_should_return_none() {
    // Act
    let parent = Classification::new("keyword").parent();

    // Assert
    assert_eq!(parent, None);
}

#[test]
fn parent_when_followed_repeatedly_should_climb_to_the_general_name() {
    // Arrange
    let classification = Classification::new("string.escape.unicode");

    // Act
    let ancestors: Vec<&str> = iter::successors(classification.parent(), |each| each.parent()).map(Classification::name).collect();

    // Assert
    assert_eq!(ancestors, ["string.escape", "string"]);
}

#[test]
fn name_when_called_should_return_the_full_name() {
    // Arrange
    let classification = Classification::new("keyword.control");

    // Act
    let name = classification.name();

    // Assert
    assert_eq!(name, "keyword.control");
}

#[test]
fn to_string_when_called_should_show_the_full_name() {
    // Arrange
    let classification = Classification::new("string.escape");

    // Act
    let shown = classification.to_string();

    // Assert
    assert_eq!(shown, "string.escape");
}
