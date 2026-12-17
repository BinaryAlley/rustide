//! Unit tests for [`TabLayout`].

use crate::TabLayout;

#[test]
fn from_name_when_given_each_layout_name_should_return_that_layout() {
    // Arrange
    let layouts = [TabLayout::SingleRow, TabLayout::MultipleRows];

    for layout in layouts {
        // Act
        let parsed = TabLayout::from_name(layout.name());

        // Assert
        assert_eq!(parsed, Some(layout), "case: {}", layout.name());
    }
}

#[test]
fn from_name_when_the_name_is_unknown_should_return_none() {
    // Arrange
    let cases = ["", "Single-Row", "rows", "multiple-rows "];

    for name in cases {
        // Act
        let parsed = TabLayout::from_name(name);

        // Assert
        assert_eq!(parsed, None, "case: {name:?}");
    }
}

#[test]
fn default_when_called_should_lay_the_tabs_out_in_one_row() {
    // Act
    let layout = TabLayout::default();

    // Assert
    assert_eq!(layout, TabLayout::SingleRow);
}
