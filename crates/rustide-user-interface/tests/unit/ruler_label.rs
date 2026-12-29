use super::*;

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
        assert_eq!(ruler_label(SessionTime::from_milliseconds(time), distance), expected);
    }
}

/// Covers DIAGTOOLS-023: minutes are followed by two digits of seconds, however many minutes there are.
#[test]
fn minutes_text_when_called_should_have_two_digits_of_seconds() {
    for (milliseconds, expected) in [(0, "0:00"), (65_999, "1:05"), (3_725_000, "62:05")] {
        assert_eq!(minutes_text(milliseconds), expected);
    }
}
