//! Unit tests for the dates of commits.

use crate::commit_date::{iso_date_text, local_minute_text};

/// Covers GITHISTORY-036.
#[test]
fn local_minute_text_when_the_seconds_are_a_date_should_write_it_to_the_minute() {
    // Act
    let text = local_minute_text("1700000000");

    // Assert
    assert!(text.starts_with("2023-11-1") && text.len() == "2023-11-14 22:13".len(), "{text}");
}

/// Covers GITBASE-097: numbers that are no date, such as what Git tells of a date before 1970.
#[test]
fn local_minute_text_when_the_seconds_are_no_date_should_be_empty() {
    for seconds in ["", "none", "-5", "18446744073709551611", "9223372036854775807", "99999999999999999999"] {
        // Act
        let text = local_minute_text(seconds);

        // Assert
        assert_eq!(text, "", "{seconds}");
    }
}

/// Covers GITBRANCH-071 and GITBASE-097: the time zone is that of the author, unless there is no such zone.
#[test]
fn iso_date_text_when_git_tells_numbers_should_write_them_in_the_zone_of_the_author() {
    let cases = [
        ("1700000000 +0000", "2023-11-14T22:13:20Z"),
        ("1700000000 +0130", "2023-11-14T23:43:20+01:30"),
        ("1700000000 -0500", "2023-11-14T17:13:20-05:00"),
        ("1700000000 +9999", "2023-11-14T22:13:20Z"),
        ("1700000000 east", "2023-11-14T22:13:20Z"),
        ("18446744073709551611 +0000", ""),
        ("9223372036854775807 +0000", ""),
        ("2026-12-19T10:30:00+00:00", "2026-12-19T10:30:00+00:00"),
        ("", ""),
    ];
    for (raw, expected) in cases {
        // Act
        let text = iso_date_text(raw);

        // Assert
        assert_eq!(text, expected, "{raw}");
    }
}
