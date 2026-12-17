//! Unit tests for shortening names in the middle.

use super::shorten_in_middle;

/// Measures text as 10 pixels a character.
#[expect(clippy::cast_precision_loss, reason = "test names are a few dozen characters long")]
fn ten_per_character(text: &str) -> f32 {
    text.chars().count() as f32 * 10.0
}

#[test]
fn shorten_in_middle_when_the_text_fits_should_keep_it() {
    // Act
    let shortened = shorten_in_middle("Program.cs", 100.0, ten_per_character);

    // Assert
    assert_eq!(shortened, "Program.cs");
}

#[test]
fn shorten_in_middle_when_the_text_is_too_wide_should_keep_its_start_and_end_around_an_ellipsis() {
    // Act
    let shortened = shorten_in_middle("CustomerOrderFixture.cs*", 150.0, ten_per_character);

    // Assert
    assert_eq!(shortened, "Custom...re.cs*");
    assert!(ten_per_character(&shortened) <= 150.0);
}

#[test]
fn shorten_in_middle_when_nothing_but_the_ellipsis_fits_should_return_the_ellipsis() {
    // Act
    let shortened = shorten_in_middle("Program.cs", 35.0, ten_per_character);

    // Assert
    assert_eq!(shortened, "...");
}
