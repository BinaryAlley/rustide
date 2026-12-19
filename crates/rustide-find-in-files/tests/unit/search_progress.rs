//! Unit tests for [`SearchProgress`].

use std::{path::PathBuf, sync::atomic::AtomicBool};

use regex::Regex;
use rustide_platform::PathDestination;

use crate::{
    matching_lines::{MAXIMUM_RESULT_COUNT, MatchingLines},
    path_key::PathKey,
    replaced_files::UnwrittenFile,
    search_progress::{SearchCounts, SearchProgress},
    searched_file::{FoundFile, SearchedFile, UnreadFile},
};

/// Returns the file `name`, searched, with `line_count` matching lines.
fn searched(name: &str, line_count: usize) -> SearchedFile {
    let path = PathBuf::from(name);
    let pattern = Regex::new("a").expect("the expression is valid");
    let lines = MatchingLines::find(&"a\n".repeat(line_count), &pattern, true, &AtomicBool::new(false)).expect("the search goes to its end");
    let matching_line_count = lines.count;
    let found =
        (line_count > 0).then(|| Box::new(FoundFile { key: PathKey::new(&path), destination: PathDestination::by_name(&path), path, first_edit: None, lines }));
    SearchedFile::Searched { matching_line_count, found }
}

/// Returns the names and the numbers of results of the files that `progress` has ready.
fn taken(progress: &mut SearchProgress) -> Vec<(String, usize)> {
    progress.take().files.iter().map(|file| (file.path.display().to_string(), file.lines.results.len())).collect()
}

/// Covers FINDFILES-020 and FINDFILES-041: what is ready first waits for the files before it, and the numbers with it.
#[test]
fn add_when_files_end_in_another_order_should_hand_them_out_in_their_order() {
    // Arrange
    let mut progress = SearchProgress::default();

    // Act
    progress.add(2, searched("c", 1));
    let before_the_first = (progress.has_news(), taken(&mut progress));
    progress.add(0, searched("a", 2));
    let first = progress.take();
    progress.add(1, SearchedFile::LeftOut);
    let rest = progress.take();

    // Assert
    assert_eq!(before_the_first, (false, Vec::new()));
    assert_eq!(first.files.iter().map(|file| file.path.clone()).collect::<Vec<_>>(), [PathBuf::from("a")]);
    assert_eq!(first.counts, SearchCounts { matching_lines: 2, matching_files: 1, searched_files: 1, unread_files: 0 });
    assert_eq!(rest.files.iter().map(|file| file.path.clone()).collect::<Vec<_>>(), [PathBuf::from("c")]);
    assert_eq!(rest.counts, SearchCounts { matching_lines: 1, matching_files: 1, searched_files: 1, unread_files: 0 });
}

/// Covers FINDFILES-041: the results that are kept are the first ones of the list, whichever file was searched first.
#[test]
fn add_when_there_are_too_many_results_should_leave_out_the_last_ones() {
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 0, 3, 1]] {
        // Arrange
        let mut progress = SearchProgress::default();
        let counts = [10, MAXIMUM_RESULT_COUNT - 15, 20, 7];

        // Act
        for position in order {
            progress.add(position, searched(&position.to_string(), counts[position]));
        }

        // Assert
        let batch = progress.take();
        let kept: Vec<(String, usize)> = batch.files.iter().map(|file| (file.path.display().to_string(), file.lines.results.len())).collect();
        assert_eq!(kept, [("0".to_owned(), 10), ("1".to_owned(), MAXIMUM_RESULT_COUNT - 15), ("2".to_owned(), 5)], "{order:?}");
        assert_eq!(batch.counts.matching_lines, 10 + 100_000 - 15 + 20 + 7, "{order:?}");
        assert!(!progress.can_keep_results_at(4), "{order:?}");
    }
}

/// Covers FINDFILES-041 and LONGSTATE-012: the names of unread files are in every answer, so also long ones are limited.
#[test]
fn add_when_unread_files_have_very_long_paths_should_count_all_and_name_those_that_fit() {
    // Arrange
    let mut progress = SearchProgress::default();

    // Act
    for position in 0..100 {
        progress.add(position, SearchedFile::Unread(UnreadFile { path: PathBuf::from("a".repeat(30_000)), reason: "It is gone.".to_owned() }));
    }

    // Assert
    let batch = progress.take();
    assert_eq!(batch.counts.unread_files, 100);
    assert!((1..100).contains(&batch.unread_files.len()), "{} files are named", batch.unread_files.len());
}

/// Covers FINDFILES-053 and FINDFILES-055: when a replacement is stopped, files behind one that was never reached are still there, in their order, with their
/// numbers.
#[test]
fn hand_out_the_rest_when_a_file_never_came_should_hand_out_those_behind_it() {
    // Arrange
    let mut progress = SearchProgress::default();
    let replaced = |name: &str, replacement_count: u64| match searched(name, 1) {
        SearchedFile::Searched { matching_line_count, found } => SearchedFile::Replaced { replacement_count, matching_line_count, found },
        other @ (SearchedFile::Unread(_) | SearchedFile::Replaced { .. } | SearchedFile::Unwritten(_) | SearchedFile::LeftOut) => other,
    };
    progress.add(0, replaced("a", 2));
    progress.add(3, replaced("d", 4));
    progress.add(2, SearchedFile::Unwritten(UnwrittenFile { path: PathBuf::from("c"), reason: "It is write-protected.".to_owned() }));
    let before = (progress.take_replaced().replacement_count, taken(&mut progress));

    // Act
    progress.hand_out_the_rest();

    // Assert
    let after = progress.take_replaced();
    assert_eq!(before, (2, vec![("a".to_owned(), 1)]));
    assert_eq!((after.replacement_count, after.file_count, after.unwritten_count, after.unwritten_files.len()), (4, 1, 1, 1));
    assert_eq!(taken(&mut progress), [("d".to_owned(), 1)]);
}

/// Covers FINDFILES-057: thousands of files that cannot be changed are counted, and the first ones are named.
#[test]
fn add_when_many_files_cannot_be_changed_should_name_only_the_first_ones() {
    // Arrange
    let mut progress = SearchProgress::default();

    // Act
    for position in 0..1_500 {
        progress.add(position, SearchedFile::Unwritten(UnwrittenFile { path: PathBuf::from(position.to_string()), reason: "No.".to_owned() }));
    }

    // Assert
    let replaced = progress.take_replaced();
    assert_eq!((replaced.unwritten_count, replaced.unwritten_files.len()), (1_500, 1_000));
    assert_eq!(replaced.unwritten_files.last().map(|file| file.path.clone()), Some(PathBuf::from("999")));
}
