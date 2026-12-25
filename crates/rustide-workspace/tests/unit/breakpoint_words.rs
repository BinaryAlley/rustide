//! Unit tests for the names of groups and the labels of breakpoints.

use super::{LONGEST, MOST_LABELS, add_label, breakpoint_labels, group_name};

/// Covers BREAKPOINT-067.
#[test]
fn group_name_when_called_should_take_one_line_within_the_limit() {
    // Arrange
    let (longest, too_long) = ("Ă".repeat(LONGEST), "a".repeat(LONGEST + 1));
    let cases = [
        ("Totals", Some("Totals")),
        ("  two words ", Some("two words")),
        (longest.as_str(), Some(longest.as_str())),
        (too_long.as_str(), None),
        ("", None),
        (" \t ", None),
        ("one\ntwo", None),
        ("one\u{2028}two", None),
        ("one\u{202e}two", None),
        ("one\0two", None),
    ];

    for (text, expected) in cases {
        // Act
        let name = group_name(text);

        // Assert
        assert_eq!(name, expected, "case: {text:?}");
    }
}

/// Covers BREAKPOINT-069.
#[test]
fn breakpoint_labels_when_called_should_take_each_label_once() {
    // Arrange
    let numbered = |count: usize| (0..count).map(|number| format!("label {number}")).collect::<Vec<_>>();

    // Act
    let labels = breakpoint_labels(" slow, to check ,,Slow, SLOW ,");
    let most = breakpoint_labels(&numbered(MOST_LABELS).join(","));
    let too_many = breakpoint_labels(&numbered(MOST_LABELS + 1).join(","));
    let too_long = breakpoint_labels(&"a".repeat(LONGEST + 1));

    // Assert
    assert_eq!(labels, Ok(vec!["slow".to_owned(), "to check".to_owned()]));
    assert_eq!(breakpoint_labels(" , "), Ok(Vec::new()));
    assert_eq!(most, Ok(numbered(MOST_LABELS)));
    assert!(too_many.is_err_and(|reason| reason.contains("at most 20 labels")));
    assert!(too_long.is_err_and(|reason| reason.contains("100")));
}

#[test]
fn add_label_when_a_label_cannot_be_added_should_leave_the_others() {
    // Arrange
    let mut labels = vec!["slow".to_owned()];

    // Act
    for label in ["Slow", "one,two", "", " new "] {
        add_label(&mut labels, label);
    }
    for number in 0..MOST_LABELS {
        add_label(&mut labels, &number.to_string());
    }

    // Assert
    assert_eq!(labels.iter().take(2).collect::<Vec<_>>(), ["slow", "new"]);
    assert_eq!(labels.len(), MOST_LABELS);
}
