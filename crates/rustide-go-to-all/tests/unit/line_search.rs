//! Unit tests for the lines that a file gives. The search through the files is tested with the box.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use regex::Regex;

use super::rows_in;
use crate::{
    MAXIMUM_ROW_COUNT,
    found_row::{FoundRow, RowKind},
    solution_files::SolutionFile,
};

/// Returns the rows for `pattern` in a file with `text`.
fn rows(text: &str, pattern: &str) -> Vec<FoundRow> {
    let file =
        SolutionFile { path: PathBuf::from("Shop/a.cs"), name: "a.cs".to_owned(), place: "a.cs".to_owned(), project: None, further_projects: Vec::new() };
    let expression = Regex::new(pattern).expect("the pattern is valid");
    rows_in(text, &expression, &file, &AtomicBool::new(false)).iter().map(|row| row.as_ref().clone()).collect()
}

/// Returns the bold part of `row`.
fn bold(row: &FoundRow) -> &str {
    row.title_marks.first().and_then(|mark| row.title.get(mark.clone())).unwrap_or_default()
}

/// Covers GOTOALL-010 and GOTOALL-011: a line without its indentation, twice when the text is in it twice, each time with another occurrence in bold.
#[test]
fn rows_in_when_a_line_has_two_matches_should_give_two_rows() {
    // Act
    let found = rows("first\r\n\t  one two one\r\nlast one", "one");

    // Assert
    let told: Vec<_> = found.iter().map(|row| (row.title.as_str(), row.detail.as_str(), row.position.and_then(|place| place.column), bold(row))).collect();
    assert_eq!(told, [("one two one", "ln 2", Some(4), "one"), ("one two one", "ln 2", Some(12), "one"), ("last one", "ln 3", Some(6), "one")]);
    let marks: Vec<Vec<_>> = found.iter().map(|row| row.title_marks.iter().map(|mark| (mark.start, mark.end)).collect()).collect();
    assert_eq!(marks, [[(0, 3)], [(8, 11)], [(5, 8)]]);
    assert!(found.iter().all(|row| row.kind == RowKind::Line && row.length == 3));
}

/// Columns count UTF-16 units, as everywhere in Rustide.
#[test]
fn rows_in_when_letters_take_several_units_should_count_them() {
    // Act
    let found = rows("\u{1f600}\u{e4} one\u{1f600}", "one\u{1f600}");

    // Assert
    let row = found.first().expect("the line matches");
    assert_eq!((row.position.and_then(|place| place.column), row.length, bold(row)), (Some(5), 5, "one\u{1f600}"));
}

/// A line of a generated file can be as long as the file. What a row shows of it is short, with the match in it.
#[test]
fn rows_in_when_a_line_is_very_long_should_show_a_part_with_the_match() {
    // Arrange
    let text = format!("{}one{}", "\u{e4}".repeat(100_000), "\u{e4}".repeat(100_000));

    // Act
    let found = rows(&text, "one");

    // Assert
    let row = found.first().expect("the line matches");
    assert!(row.title.len() < 1_000, "{} bytes", row.title.len());
    assert_eq!(bold(row), "one");
}

/// Matches of nothing, matches over several lines and matches in very many places neither fail nor go on for ever.
#[test]
fn rows_in_when_the_pattern_is_unusual_should_give_a_limited_number_of_rows() {
    let many = "a ".repeat(MAXIMUM_ROW_COUNT * 3);
    for (text, pattern, most) in [("abc", "x*", 0), ("one\ntwo\n", r"one\ntwo", 1), (many.as_str(), "a", MAXIMUM_ROW_COUNT + 1), ("", "a", 0)] {
        // Act
        let found = rows(text, pattern);

        // Assert
        assert_eq!(found.len(), most, "{pattern}");
        assert!(found.iter().all(|row| !bold(row).is_empty()), "{pattern}");
    }
}
