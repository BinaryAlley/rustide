//! Unit tests for [`HeadingTone`].

use rustide_theme::Theme;

use crate::HeadingTone;

/// Covers THEMEDARK-722: dimmed headings have the faded text of lists, and others their usual one.
#[test]
fn color_when_headings_are_dimmed_should_be_that_of_faded_text() {
    // Arrange
    let colors = Theme::dark().colors;

    for (tone, expected) in [(HeadingTone::Usual, colors.column_heading_text), (HeadingTone::Dimmed, colors.list_faded_text)] {
        // Act
        let color = tone.color(&colors);

        // Assert
        assert_eq!(color, expected, "case: {tone:?}");
    }
}
