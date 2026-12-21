//! Unit tests for [`OperationProgress`] and how Git's progress lines are read (GITBASE-031).

use crate::operation_progress::{OperationProgress, progress_percent};

/// Covers GITBASE-031: the percentages that Git writes into its progress lines are read, and the last one of a line counts.
#[test]
fn progress_percent_when_a_line_reports_percentages_should_return_the_last() {
    // Arrange
    let cases = [
        ("Receiving objects:  45% (9/20), 1.20 MiB | 500.00 KiB/s", Some(45)),
        ("remote: Counting objects: 100% (5/5), done.", Some(100)),
        ("Writing objects:   7% (1/14)", Some(7)),
        ("remote: Compressing objects:  12% (1/8)\r", Some(12)),
        ("Total 5 (delta 1), reused 0 (delta 0)", None),
        ("", None),
        ("100% then 3%", Some(3)),
        ("over 150%", Some(100)),
    ];

    for (line, expected) in cases {
        // Act
        let percent = progress_percent(line);

        // Assert
        assert_eq!(percent, expected, "case: {line:?}");
    }
}

/// Covers GITBASE-031: a progress text names what goes on and how far it is, or only what goes on while Git has not said.
#[test]
fn text_when_percent_is_known_should_name_the_activity_and_the_percent() {
    // Arrange
    let with_percent = OperationProgress { activity: "Fetching from origin".to_owned(), percent: Some(45), is_cancellable: true };
    let without_percent = OperationProgress { activity: "Fetching from origin".to_owned(), percent: None, is_cancellable: true };

    // Act
    let (shown, early) = (with_percent.text(), without_percent.text());

    // Assert
    assert_eq!(shown, "Fetching from origin: 45%");
    assert_eq!(early, "Fetching from origin...");
}
