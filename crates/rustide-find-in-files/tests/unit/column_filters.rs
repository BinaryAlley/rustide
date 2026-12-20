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

    // Act
    let steps = [(".cs", true), (".cs", false), (".CS", false), (".cs", true)]
        .map(|(value, is_shown)| filters.set_shown(FilteredColumn::Extension, value, is_shown, &rows));

    // Assert
    assert_eq!(steps, [false, true, false, true].map(Ok));
    assert!(!filters.is_active());
}

/// Covers FINDFILES-089: after all values were hidden together each can be shown and hidden again, and one that comes later is shown.
#[test]
fn hide_all_when_called_should_hide_the_values_that_there_are() {
    // Arrange
    let (some, more) = (rows(&["App/a.cs", "App/b.txt"]), rows(&["App/a.cs", "App/b.txt", "App/c.md"]));
    let mut filters = ColumnFilters::default();
    let column = FilteredColumn::Extension;
    let shown = |filtered: &ColumnFilters| -> Vec<String> {
        filtered.values(column, &more).into_iter().filter(|value| value.is_shown).map(|value| value.text.to_string()).collect()
    };

    // Act
    filters.hide_all(column, &some);
    let after_hiding = (shown(&filters), filters.is_active());
    let steps = [(".cs", true), (".txt", true), (".cs", false)].map(|(value, is_shown)| {
        let is_changed = filters.set_shown(column, value, is_shown, &some);
        (is_changed, shown(&filters), filters.is_active())
    });
    filters.hide_all(column, &more);

    // Assert
    let names = |texts: &[&str]| -> Vec<String> { texts.iter().map(|text| (*text).to_owned()).collect() };
    assert_eq!(after_hiding, (names(&[".md"]), true));
    assert_eq!(steps, [(Ok(true), names(&[".cs", ".md"]), true), (Ok(true), names(&[".cs", ".md", ".txt"]), false), (Ok(true), names(&[".md", ".txt"]), true)]);
    assert_eq!((shown(&filters), filters.show_all(column), filters.show_all(column)), (Vec::new(), true, false));
}

/// Covers FINDFILES-089: a value that no result has is refused, and what was hidden stays.
#[test]
fn set_shown_when_no_result_has_the_value_should_return_an_error() {
    // Arrange
    let rows = rows(&["App/a.cs"]);
    let mut filters = ColumnFilters::default();

    // Act
    let outcomes = [(FilteredColumn::File, "a.cs"), (FilteredColumn::Path, "App/a.cs"), (FilteredColumn::Extension, "cs")]
        .map(|(column, value)| filters.set_shown(column, value, false, &rows));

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

/// Covers FINDFILES-089: a folder counts only when a file lies in it itself, whatever is below it or beside it, and the same for each of several searches.
#[test]
fn set_shown_when_a_folder_is_named_should_find_only_those_with_files_of_their_own() {
    // Arrange
    let rows = rows(&["App/Deep/Inner/a.cs", "App/Deep/z.cs", "App/Deeper/b.cs", "App/y.txt"]);
    let folders = ["App", "App/Deep", "App/Deep/Inner", "App/Deeper", "App/Dee", "App/Deep/In", "App/Empty", "Z"];

    // Act
    let found = folders.map(|folder| ColumnFilters::default().set_shown(FilteredColumn::Path, folder, false, &rows).is_ok());

    // Assert
    assert_eq!(found, [true, true, true, true, false, false, false, false]);
}
