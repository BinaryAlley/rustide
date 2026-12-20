//! Unit tests for [`ResultList`].

use std::{collections::BTreeSet, path::PathBuf, sync::atomic::AtomicBool};

use regex::Regex;
use rustide_platform::PathDestination;
use rustide_user_interface::{ListSelection, StatePart};
use rustide_workspace::{DocumentEdit, EditLog, SourcePosition};
use serde_json::Value;

use crate::{
    matching_lines::MatchingLines,
    path_key::PathKey,
    result_filters::ResultFilters,
    result_list::{PlacesToMove, ResultList},
    search_progress::{SearchBatch, SearchCounts},
    searched_file::FoundFile,
};

/// Returns a batch with the files `names`, each with a match in each of its three lines.
fn batch(names: &[&str]) -> SearchBatch {
    let pattern = Regex::new("Total").expect("the expression is valid");
    let file = |name: &&str| {
        let path = PathBuf::from(name);
        let lines = MatchingLines::find("Total\nTotal\nTotal", &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
        FoundFile { key: PathKey::new(&path), destination: PathDestination::by_name(&path), path, first_edit: None, lines }
    };
    SearchBatch { files: names.iter().map(file).collect(), counts: SearchCounts::default(), unread_files: Vec::new() }
}

/// Returns the edit that puts a line at the beginning of a document.
fn line_above() -> DocumentEdit {
    let start_of = |line| SourcePosition { line, column: Some(1) };
    DocumentEdit { replaced: start_of(1)..start_of(1), new_end: start_of(2) }
}

/// Returns the lines of all results of `list` after `edits`.
fn lines(list: &ResultList, edits: &EditLog) -> Vec<Value> {
    let state = list.to_json(StatePart::new(None, Some(1_000)), edits, &ListSelection::default());
    state["results"].as_array().map_or_else(Vec::new, |all| all.iter().map(|result| result["line"].clone()).collect())
}

/// Covers FINDFILES-062: results are found by their position and by their id, over the files.
#[test]
fn at_when_several_files_have_results_should_find_each_by_its_position() {
    // Arrange
    let mut list = ResultList::new(100, 0);
    list.add(batch(&["a"]), &EditLog::default());
    list.add(batch(&["b", "c"]), &EditLog::default());

    // Act
    let found: Vec<(u64, PathBuf)> = (0..10).filter_map(|position| list.at(position)).map(|listed| (listed.id, listed.file.path.clone())).collect();

    // Assert
    assert_eq!(found.iter().map(|(id, _)| *id).collect::<Vec<_>>(), (100..109).collect::<Vec<u64>>());
    assert_eq!((found[2].1.clone(), found[3].1.clone(), found[8].1.clone()), (PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")));
    assert_eq!([99, 100, 108, 109].map(|id| list.position_of(id)), [None, Some(0), Some(8), None]);
    let mut rows = list.rows().clone();
    rows.show_rest(&ResultFilters::default(), &AtomicBool::new(false));
    assert_eq!((rows.shown_in_same_file(4), rows.shown_in_same_file(9), list.next_id()), (3..6, 9..9, 109));
}

/// Covers FINDFILES-039: the places follow each edit once, whether the list has caught up with it or not, and go back with it.
#[test]
fn move_to_when_the_list_catches_up_with_edits_should_not_follow_them_twice() {
    // Arrange
    let mut edits = EditLog::default();
    let key = PathKey::new(&PathBuf::from("b"));
    // An edit before the search is in the text that was searched, and in the file.
    edits.record(key.as_path(), &[line_above()]);
    edits.mark_saved(key.as_path(), 0);
    let mut list = ResultList::new(0, edits.next_number());
    list.add(batch(&["a", "b"]), &EditLog::default());
    edits.record(key.as_path(), &[line_above()]);
    let before = lines(&list, &edits);

    // Act
    let places = list.places_to_move(&BTreeSet::from([key.clone(), PathKey::new(&PathBuf::from("other"))]), &edits);
    let moved_count = places.len();
    for moved in places.into_iter().map(PlacesToMove::follow) {
        list.move_to(moved, &mut edits);
    }

    // Assert
    let caught_up = lines(&list, &edits);
    edits.record(key.as_path(), &[line_above()]);
    let after_another = lines(&list, &edits);
    edits.take_back_unsaved(key.as_path());
    list.move_back(&key);
    assert_eq!(moved_count, 1);
    assert_eq!(
        (before, caught_up),
        (vec![1.into(), 2.into(), 3.into(), 2.into(), 3.into(), 4.into()], vec![1.into(), 2.into(), 3.into(), 2.into(), 3.into(), 4.into()])
    );
    assert_eq!(after_another[3..], [3, 4, 5].map(Value::from));
    assert_eq!(lines(&list, &edits)[3..], [1, 2, 3].map(Value::from));
}

/// Covers FINDFILES-039: closing a document without saving takes back only what was not saved, whether or not the list had caught up with it before or since.
#[test]
fn move_back_when_the_document_was_saved_before_should_put_the_results_where_they_are_in_the_file() {
    for (caught_up_before_saving, caught_up_after_saving) in [(false, false), (true, false), (false, true), (true, true)] {
        // Arrange
        let mut edits = EditLog::default();
        let key = PathKey::new(&PathBuf::from("a"));
        let mut list = ResultList::new(0, edits.next_number());
        list.add(batch(&["a"]), &EditLog::default());
        let catch_up = |behind: &mut ResultList, log: &mut EditLog| {
            for moved in behind.places_to_move(&BTreeSet::from([key.clone()]), log).into_iter().map(PlacesToMove::follow) {
                behind.move_to(moved, log);
            }
        };
        edits.record(key.as_path(), &[line_above(), line_above()]);
        if caught_up_before_saving {
            catch_up(&mut list, &mut edits);
        }
        // The second edit came while the file was being written.
        edits.mark_saved(key.as_path(), 1);
        edits.record(key.as_path(), &[line_above()]);
        if caught_up_after_saving {
            catch_up(&mut list, &mut edits);
        }
        let before = lines(&list, &edits);

        // Act
        edits.take_back_unsaved(key.as_path());
        list.move_back(&key);

        // Assert
        let case = format!("caught up before saving: {caught_up_before_saving}, after: {caught_up_after_saving}");
        assert_eq!(before, [4, 5, 6].map(Value::from), "{case}");
        assert_eq!(lines(&list, &edits), [2, 3, 4].map(Value::from), "{case}");
    }
}

/// Covers FINDFILES-073: a line that an earlier search listed is left out by where it is now, and the numbers are those of what is listed.
#[test]
fn add_when_a_second_search_finds_lines_again_should_list_only_the_new_ones() {
    // Arrange
    let mut edits = EditLog::default();
    let key = PathKey::new(&PathBuf::from("a"));
    let mut list = ResultList::new(0, edits.next_number());
    let counts = |matching_lines, searched_files| SearchCounts { matching_lines, matching_files: matching_lines / 3, searched_files, unread_files: 0 };
    list.add(SearchBatch { counts: counts(6, 5), ..batch(&["a", "b"]) }, &edits);
    edits.record(key.as_path(), &[line_above()]);

    // Act
    list.begin_part(edits.next_number());
    list.add(SearchBatch { counts: counts(6, 4), ..batch(&["a", "c"]) }, &edits);

    // Assert
    // The lines 1 to 3 of the first file are its lines 2 to 4 now, so only its new first line is added.
    assert_eq!(lines(&list, &edits), [2, 3, 4, 1, 2, 3, 1, 1, 2, 3].map(Value::from));
    let SearchCounts { matching_lines, matching_files, searched_files, .. } = list.counts();
    assert_eq!((matching_lines, matching_files, searched_files), (10, 3, 4));
    assert!(!list.has_left_out());
}

/// Covers QUICKFIND-036 with FINDFILES-073: a line of an output is there already when it has the same number and the same text. Another text in the same place
/// is another line, since an output loses its oldest lines without anybody being told.
#[test]
fn add_when_an_output_is_searched_again_should_list_lines_with_another_text() {
    // Arrange
    let found_in = |text: &str| {
        let pattern = Regex::new("Total").expect("the expression is valid");
        let lines = MatchingLines::find(text, &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
        let file = FoundFile {
            key: PathKey::new(&PathBuf::from("Build")),
            destination: PathDestination::by_name(&PathBuf::new()),
            path: PathBuf::new(),
            first_edit: None,
            lines,
        };
        SearchBatch { files: vec![file], counts: SearchCounts::default(), unread_files: Vec::new() }
    };
    let edits = EditLog::default();
    let mut list = ResultList::new(0, 0);
    list.add(found_in("Total 1\nTotal 2"), &edits);

    // Act
    list.begin_part(edits.next_number());
    list.add(found_in("Total 1\nTotal 3"), &edits);

    // Assert
    assert_eq!(lines(&list, &edits), [1, 2, 2].map(Value::from));
}

/// Covers FINDFILES-039: each result is in its line again after the deletions are undone, also when one deletion took the text around an earlier one, and when
/// the text in front of it changed in between.
#[test]
fn follow_when_deletions_are_undone_should_put_the_results_back() {
    // Arrange: the second line goes, then a new first line comes, and then the two lines around the deleted one go.
    let start_of = |line| SourcePosition { line, column: Some(1) };
    let deleted = |first, end| DocumentEdit { replaced: start_of(first)..start_of(end), new_end: start_of(first) };
    let done = [deleted(2, 3), line_above(), deleted(1, 4)];
    let undone = done.iter().rev().map(DocumentEdit::opposite);
    let key = PathKey::new(&PathBuf::from("a"));
    let mut edits = EditLog::default();
    let mut list = ResultList::new(0, edits.next_number());
    list.add(batch(&["a"]), &EditLog::default());
    let mut seen = Vec::new();

    for edit in done.iter().cloned().chain(undone) {
        edits.record(key.as_path(), &[edit]);

        // Act
        for moved in list.places_to_move(&BTreeSet::from([key.clone()]), &edits).into_iter().map(PlacesToMove::follow) {
            list.move_to(moved, &mut edits);
        }

        seen.push(lines(&list, &edits));
    }

    // Assert
    let expected = [[1, 2, 2], [2, 3, 3], [1, 1, 1], [2, 3, 3], [1, 2, 2], [1, 2, 3]];
    assert_eq!(seen, expected.map(|known| known.map(Value::from).to_vec()));
}
