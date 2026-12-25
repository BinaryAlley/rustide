//! Integration tests for the texts of values: [`group_digits`] and [`local_time_text`].

use std::time::{Duration, SystemTime};

use rustide_user_interface::{group_digits, local_time_text};

#[test]
fn group_digits_when_a_number_is_long_should_set_off_each_three_digits() {
    for (digits, expected) in [("", ""), ("7", "7"), ("999", "999"), ("1000", "1,000"), ("1234567", "1,234,567")] {
        // Act
        let text = group_digits(digits);

        // Assert
        assert_eq!(text, expected);
    }
}

/// The text depends on the time zone of the computer, but not its form, and a later time comes later in the order of texts within a day.
#[test]
fn local_time_text_when_given_a_time_should_have_the_date_and_the_time() {
    // Arrange
    let noon = SystemTime::UNIX_EPOCH + Duration::from_hours(12);

    // Act
    let text = local_time_text(noon);
    let later = local_time_text(noon + Duration::from_secs(1));

    // Assert
    let form = text.as_ref().map(|shown| shown.chars().map(|character| if character.is_ascii_digit() { '0' } else { character }).collect::<String>());
    assert_eq!(form.as_deref(), Some("0000-00-00 00:00:00"));
    assert!(text < later, "{text:?} is not before {later:?}");
}
