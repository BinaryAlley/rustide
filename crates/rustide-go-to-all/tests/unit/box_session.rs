//! Unit tests for [`BoxSession`] and [`PartOfSearch`].

use std::{path::Path, sync::Arc};

use gpui::{Task, TestAppContext};
use rustide_user_interface::FileAccess;

use super::{BoxOwner, BoxSession, PartOfSearch};
use crate::{
    MAXIMUM_ROW_COUNT,
    box_choices::BoxChoices,
    found_row::RowKind,
    name_search::{FoundRows, recent_or_file_row},
    solution_files::SolutionFiles,
};

/// Returns rows for the files `names`.
fn rows(names: &[&str]) -> FoundRows {
    let row = |name: &&str| Arc::new(recent_or_file_row(Path::new(name), RowKind::File, &SolutionFiles::default()));
    FoundRows { rows: names.iter().map(row).collect(), has_more: false }
}

/// Returns the titles of the rows that `part` has.
fn titles(part: &PartOfSearch) -> Vec<&str> {
    part.found.rows.iter().map(|row| row.title.as_str()).collect()
}

/// Returns a box that a person has open, without anything in it.
fn session() -> BoxSession {
    TestAppContext::single().update(|app| BoxSession::new((BoxOwner::Person, FileAccess::now(app)), "".into(), BoxChoices::chosen_last(app)))
}

/// Covers GOTOALL-012: the rows from before stay until there are new ones, so that the list does not flicker with every key.
#[test]
fn add_when_a_search_has_begun_should_replace_the_earlier_rows_once() {
    // Arrange
    let mut part = PartOfSearch { found: rows(&["old"]), ..PartOfSearch::default() };
    part.begin(Some(Task::ready(())));
    let shown_meanwhile = titles(&part).len();

    // Act
    part.add(rows(&["a"]));
    part.add(rows(&["b"]));
    part.finish();

    // Assert
    assert_eq!((shown_meanwhile, titles(&part)), (1, vec!["a", "b"]));
    assert!(part.task.is_none());
}

#[test]
fn finish_when_nothing_was_found_should_drop_the_earlier_rows() {
    // Arrange
    let mut part = PartOfSearch { found: rows(&["old"]), ..PartOfSearch::default() };
    part.begin(Some(Task::ready(())));

    // Act
    part.finish();

    // Assert
    assert_eq!(titles(&part), Vec::<&str>::new());
}

/// Covers GOTOALL-012: rows that come in before the chosen one do not take the selection away, and without a choice the first row is selected.
#[test]
fn join_rows_when_rows_come_in_should_keep_the_chosen_row_selected() {
    // Arrange
    let mut session = session();
    session.lines.found = rows(&["b", "c"]);
    session.join_rows();
    let at_first = session.selected;
    session.choose(1);

    // Act
    session.names.found = rows(&["a"]);
    session.join_rows();

    // Assert
    assert_eq!((at_first, session.selected), (0, 2));
    assert_eq!(session.selected_row().map(|row| row.title.as_str()), Some("c"));
}

#[test]
fn join_rows_when_the_chosen_row_is_gone_should_select_one_that_exists() {
    // Arrange
    let mut session = session();
    session.names.found = rows(&["a", "b", "c"]);
    session.join_rows();
    session.choose(usize::MAX);
    session.names.found = rows(&["a"]);

    // Act
    session.join_rows();

    // Assert
    assert_eq!(session.selected_row().map(|row| row.title.as_str()), Some("a"));
}

/// Covers the edge case "very many results" of the spec.
#[test]
fn join_rows_when_there_are_more_than_are_kept_should_say_so() {
    // Arrange
    let mut session = session();
    let names: Vec<String> = (0..MAXIMUM_ROW_COUNT).map(|number| number.to_string()).collect();
    session.names.found = rows(&names.iter().map(String::as_str).collect::<Vec<_>>());
    session.join_rows();
    let has_more_at_first = session.has_more;

    // Act
    session.lines.found = rows(&["one more"]);
    session.join_rows();

    // Assert
    assert_eq!((has_more_at_first, session.has_more, session.rows.len()), (false, true, MAXIMUM_ROW_COUNT));
}
