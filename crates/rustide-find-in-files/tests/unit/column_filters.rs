//! Unit tests for [`ColumnFilters`].

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use regex::Regex;
use rustide_platform::PathDestination;

use crate::{
    column_filters::{ColumnFilters, FilteredColumn},
    matching_lines::MatchingLines,
    path_key::PathKey,
    result_rows::ResultRows,
    searched_file::FoundFile,
};

/// Returns rows with a file for each of `names`, which has two results.
fn rows(names: &[&str]) -> ResultRows {
    let pattern = Regex::new("(?m)^.").expect("the expression is valid");
    let mut rows = ResultRows::new(1);
    for name in names {
        let lines = MatchingLines::find("a\nb", &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
        let destination = PathDestination::by_name(Path::new(name));
        rows.add(FoundFile { key: PathKey::new(Path::new(name)), path: PathBuf::from(name), destination, first_edit: None, lines }, 0);
    }
    rows
}

/// Covers FINDFILES-089: a value that is hidden or shown already is no change, so that nothing is looked at again for it.
#[test]
fn set_shown_when_nothing_changes_should_say_so() {
    // Arrange
    let rows = rows(&["App/a.cs", "App/b.CS"]);
    let mut filters = ColumnFilters::default();
    let mut set = |value, is_shown| filters.set_shown(FilteredColumn::Extension, value, is_shown, &rows);

    // Act
    let steps = [(Some(".cs"), true), (Some(".cs"), false), (Some(".CS"), false), (None, false), (None, true), (None, true)]
        .map(|(value, is_shown)| set(value, is_shown));

    // Assert
    assert_eq!(steps, [false, true, false, false, true, false].map(Ok));
}

/// Covers FINDFILES-089: a value that no result has is refused, and what was hidden stays.
#[test]
fn set_shown_when_no_result_has_the_value_should_return_an_error() {
    // Arrange
    let rows = rows(&["App/a.cs"]);
    let mut filters = ColumnFilters::default();

    // Act
    let outcomes = [(FilteredColumn::File, "a.cs"), (FilteredColumn::Path, "App/a.cs"), (FilteredColumn::Extension, "cs")]
        .map(|(column, value)| filters.set_shown(column, Some(value), false, &rows));

    // Assert
    assert!(outcomes.iter().all(|outcome| outcome.as_ref().is_err_and(|reason| reason.contains("No result"))), "{outcomes:?}");
    assert!(!filters.is_active());
}

/// Covers FINDFILES-089: the same file that two searches found is one value with the results of both.
#[test]
fn values_when_a_file_was_found_twice_should_have_it_once() {
    // Arrange
    let rows = rows(&["App/a.cs", "App/a.cs", "App/b"]);

    // Act
    let values = ColumnFilters::default().values(FilteredColumn::Extension, &rows);

    // Assert
    let listed: Vec<_> = values.iter().map(|value| (value.text.as_ref(), value.count, value.is_shown)).collect();
    assert_eq!(listed, [("", 2, true), (".cs", 4, true)]);
}
