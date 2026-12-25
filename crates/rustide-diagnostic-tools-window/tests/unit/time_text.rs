use super::*;

/// Returns a time in milliseconds.
fn at(milliseconds: f64) -> SessionTime {
    SessionTime::from_milliseconds(milliseconds)
}

/// Covers DIAGTOOLS-015: the line counts whole seconds, and minutes from one minute on.
#[test]
fn session_text_when_nothing_is_selected_should_count_seconds_and_then_minutes() {
    let cases = [
        (0.0, "Diagnostics session: 0 seconds"),
        (1_000.0, "Diagnostics session: 1 second"),
        (25_999.0, "Diagnostics session: 25 seconds"),
        (60_000.0, "Diagnostics session: 1:00 minutes"),
        (61_000.0, "Diagnostics session: 1:01 minutes"),
        (3_725_000.0, "Diagnostics session: 62:05 minutes"),
    ];
    for (time, expected) in cases {
        assert_eq!(session_text(at(time), None), expected);
    }
}

/// Covers DIAGTOOLS-015: the length of the selection stands behind it in the unit that fits.
#[test]
fn session_text_when_something_is_selected_should_say_how_long_that_is() {
    for (length, expected) in [(1.0, "(1 ms selected)"), (999.0, "(999 ms selected)"), (7_151.0, "(7.151 s selected)"), (336_000.0, "(5:36 min selected)")] {
        // Act
        let text = session_text(at(400_000.0), Some(TimeSpan::new(at(0.0), at(length))));

        // Assert
        assert_eq!(text, format!("Diagnostics session: 6:40 minutes {expected}"));
    }
}

/// Covers DIAGTOOLS-023: a label has as many digits as the distance of the labels needs, and minutes from one minute on.
#[test]
fn ruler_label_when_called_should_have_the_digits_that_the_scale_needs() {
    let cases = [
        (40_000.0, 10_000.0, "40s"),
        (60_000.0, 10_000.0, "1:00min"),
        (70_000.0, 10_000.0, "1:10min"),
        (15_285.0, 5.0, "15.285s"),
        (490_885.0, 5.0, "8:10.885min"),
        (1_200.0, 200.0, "1.2s"),
        (1_250.0, 50.0, "1.25s"),
        (59_999.9, 1_000.0, "1:00min"),
    ];
    for (time, distance, expected) in cases {
        assert_eq!(ruler_label(at(time), distance), expected);
    }
}

/// Covers DIAGTOOLS-047, DIAGTOOLS-051, DIAGTOOLS-070: the boxes and the list write times and durations as observed.
#[test]
fn times_and_durations_when_written_should_have_the_form_of_their_place() {
    assert_eq!(list_time(at(485_720.0)), "485.72s");
    assert_eq!(exact_time(at(44_022.0)), "44.022s");
    assert_eq!(long_time(at(490_890.0)), "490.89 seconds");
    assert_eq!(list_duration(5_167.0), "5,167ms");
    assert_eq!(list_duration(0.4), "0ms");
    assert_eq!(long_duration(6_001.0), "6,001 milliseconds elapsed");
}

/// Covers DIAGTOOLS-070: every third digit is set off, from the right.
#[test]
fn grouped_when_a_number_is_long_should_set_off_each_three_digits() {
    for (number, expected) in [(0.0, "0"), (999.0, "999"), (1_000.0, "1,000"), (12_345.0, "12,345"), (1_234_567.0, "1,234,567")] {
        assert_eq!(grouped(number), expected);
    }
}
