//! Unit tests for [`ResultFilters`].

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use regex::Regex;
use rustide_platform::PathDestination;

use crate::{
    file_filter::FileFilter,
    matching_lines::MatchingLines,
    path_key::PathKey,
    result_filters::{ResultFilters, ShownResults},
    searched_file::FoundFile,
};

/// Returns the file `name` with a result for each line of `text`.
fn found(name: &str, text: &[&str]) -> FoundFile {
    let pattern = Regex::new("(?m)^.").expect("the expression is valid");
    let lines = MatchingLines::find(&text.join("\n"), &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
    FoundFile { key: PathKey::new(Path::new(name)), path: PathBuf::from(name), destination: PathDestination::by_name(Path::new(name)), first_edit: None, lines }
}

/// Covers FINDFILES-072: a text in the path shows every result of the file, and one in some lines only these.
#[test]
fn shown_in_when_a_text_is_given_should_return_the_results_that_have_it() {
    // Arrange
    let file = found("Cart.cs", &["int Total", "Total", "INT other"]);
    let only = |indexes: &[usize]| Some(ShownResults::Only(indexes.into()));
    let cases = [("", Some(ShownResults::All)), ("cart.", Some(ShownResults::All)), ("int", only(&[0, 2])), ("t", Some(ShownResults::All)), ("nowhere", None)];

    for (text, expected) in cases {
        let mut filters = ResultFilters::default();

        // Act
        let outcome = filters.set_text(text);

        // Assert
        assert_eq!((outcome, filters.is_active()), (Ok(()), !text.is_empty()), "{text:?}");
        assert_eq!(filters.shown_in(&file, &AtomicBool::new(false)), expected, "{text:?}");
    }
}

/// Covers FINDFILES-072: only the files that the filter names are shown, and the same files again are no change.
#[test]
fn set_files_when_called_should_show_only_those_and_say_whether_they_changed() {
    // Arrange
    let (cart, price) = (found("Cart.cs", &["Total"]), found("Price.cs", &["Total"]));
    let mut filters = ResultFilters::default();
    let keys = Some(HashSet::from([price.key.clone()]));

    // Act
    let is_changed = [keys.clone(), keys, Some(HashSet::new())].map(|files| filters.set_files(FileFilter::OpenDocuments, files));
    let shown_when_empty = filters.shown_in(&price, &AtomicBool::new(false));
    filters.set_files(FileFilter::OpenDocuments, Some(HashSet::from([price.key.clone()])));

    // Assert
    assert_eq!(is_changed, [true, false, true]);
    let shown = [&cart, &price].map(|file| filters.shown_in(file, &AtomicBool::new(false)));
    assert_eq!((shown_when_empty, shown), (None, [None, Some(ShownResults::All)]));
}

/// Covers AGENTS.md rule 24: a text that would take long is refused, and the one before stays.
#[test]
fn set_text_when_it_is_too_long_should_return_an_error() {
    // Arrange
    let mut filters = ResultFilters::default();
    filters.set_text("Total").expect("the text is short");

    // Act
    let outcomes = [1_000, 1_001].map(|length| filters.set_text(&"a".repeat(length)).is_ok());

    // Assert
    assert_eq!((outcomes, filters.text().len()), ([true, false], 1_000));
}

/// Covers AGENTS.md rule 24: nothing more is looked at once it is stopped.
#[test]
fn shown_in_when_it_is_stopped_should_look_at_no_result() {
    // Arrange
    let mut filters = ResultFilters::default();
    filters.set_text("Total").expect("the text is short");

    // Act
    let shown = filters.shown_in(&found("Cart.cs", &["Total"]), &AtomicBool::new(true));

    // Assert
    assert_eq!(shown, None);
}
