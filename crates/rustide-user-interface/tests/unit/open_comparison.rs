//! Unit tests for [`OpenComparison`](crate::open_comparison::OpenComparison).

use std::{path::PathBuf, time::SystemTime};

use rustide_text::{TextEncoding, TextSnapshot, TextVersion};

use crate::{
    ComparedContent, ComparedVersion, VersionComparison,
    open_comparison::{compare, line_ends_of},
};

/// Returns a version with the text `text`.
fn version(text: &str) -> ComparedVersion {
    let content = ComparedContent::Text { text: TextSnapshot::new(text, TextVersion::default()), encoding: TextEncoding::Utf8 };
    ComparedVersion { heading: "The file".into(), modified: SystemTime::UNIX_EPOCH, size: 0, content }
}

/// Covers FILECMD-043: what the lines end with is told also when a text has several kinds.
#[test]
fn line_ends_of_when_called_should_name_what_the_lines_end_with() {
    let mixed = "mixed line ends";
    for (text, expected) in [("a", "no line ends"), ("a\nb\n", "LF"), ("a\r\nb\r\n", "CRLF"), ("a\rb\r", "CR"), ("a\nb\r\n", mixed), ("a\r\nb\n", mixed)] {
        // Act
        let name = line_ends_of(&TextSnapshot::new(text, TextVersion::default()));

        // Assert
        assert_eq!(name, expected, "{text:?}");
    }
}

/// Covers FILECMD-043: the headings have the date and time, and how the text is written only when nothing else differs.
#[test]
fn compare_when_lines_differ_should_leave_out_what_the_text_is_written_in() {
    for (right, is_named) in [("a\r\n", true), ("b\r\n", false)] {
        // Act
        let compared = compare(&VersionComparison { path: PathBuf::from("a.txt"), number: 1, count: 1, left: version("a\n"), right: version(right) });

        // Assert
        let [left_heading, right_heading] = &compared.headings;
        let year = left_heading.strip_prefix("The file, ").and_then(|rest| rest.split_once('-')).map(|(year, _)| year);
        assert!(matches!(year, Some("1969" | "1970")), "{left_heading}");
        assert_eq!((left_heading.ends_with(", LF"), right_heading.ends_with(", CRLF")), (is_named, is_named), "{:?}", compared.headings);
    }
}
