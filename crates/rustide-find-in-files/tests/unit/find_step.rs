//! Unit tests for [`FindStep`](crate::find_step::FindStep): which looks it takes at which files.

use std::{ops::Range, path::Path, sync::atomic::AtomicBool};

use regex::Regex;

use crate::{
    file_to_search::{FileToSearch, TextSource},
    find_step::{StepDirection, StepStart, WantedMatch, looks},
    path_key::PathKey,
};

/// Covers FINDFILES-023: the file where the step starts comes first from the caret on and last once more whole.
#[test]
fn looks_when_the_step_starts_in_a_file_should_go_once_around_all_files() {
    // Arrange
    let files = ["a", "b", "c"].map(|name| FileToSearch::new(Path::new(name), TextSource::Disk));
    let start = |name: &str| Some(StepStart { key: PathKey::new(Path::new(name)), selection: 3..5 });
    let cases = [
        (StepDirection::Next, start("b"), vec![(1, false), (2, false), (0, true), (1, true)]),
        (StepDirection::Previous, start("b"), vec![(1, false), (0, false), (2, true), (1, true)]),
        (StepDirection::SkipFile, start("b"), vec![(2, false), (0, true), (1, true)]),
        (StepDirection::Next, start("elsewhere"), vec![(0, false), (1, false), (2, false)]),
        (StepDirection::Previous, None, vec![(2, false), (1, false), (0, false)]),
    ];

    for (direction, step_start, expected) in cases {
        // Act
        let taken = looks(&files, direction, step_start);

        // Assert
        assert_eq!(taken.iter().map(|look| (look.file_index, look.has_begun_again)).collect::<Vec<_>>(), expected, "{direction:?}");
    }
}

/// Covers FINDFILES-023, also where the caret is at an empty match, inside a character or behind the end.
#[test]
fn find_when_called_should_return_the_match_on_the_wanted_side() {
    // Arrange
    let cases: [(&str, &str, WantedMatch, Option<Range<usize>>); 9] = [
        ("ab ab ab", "ab", WantedMatch::First, Some(0..2)),
        ("ab ab ab", "ab", WantedMatch::Last, Some(6..8)),
        ("ab ab ab", "ab", WantedMatch::FirstAfter(0..2), Some(3..5)),
        ("ab ab ab", "ab", WantedMatch::FirstAfter(3..3), Some(3..5)),
        ("ab ab ab", "ab", WantedMatch::LastBefore(3), Some(0..2)),
        ("ab ab ab", "ab", WantedMatch::LastBefore(0), None),
        ("a\u{e9}b", "x*", WantedMatch::FirstAfter(1..1), Some(3..3)),
        ("a", "x*", WantedMatch::FirstAfter(1..1), None),
        ("\u{e9}a", "a", WantedMatch::FirstAfter(1..1), Some(2..3)),
    ];

    for (text, expression, wanted, expected) in cases {
        let pattern = Regex::new(expression).expect("the expression is valid");

        // Act
        let found = wanted.find(text, (&pattern, None), &AtomicBool::new(false));

        // Assert
        assert_eq!(found, expected, "{expression} in {text}: {wanted:?}");
    }
}

/// Covers FINDFILES-087: in parts of a document only the matches count that are wholly inside one of them, also when one lies over the edge or the matches are
/// empty.
#[test]
fn find_when_only_parts_are_searched_should_leave_out_what_is_not_wholly_inside() {
    // Arrange
    type Case = (&'static str, &'static str, &'static str, WantedMatch, Option<Range<usize>>);
    let cases: [Case; 10] = [
        ("ab ab ab ab", "ab", "3-8", WantedMatch::First, Some(3..5)),
        ("ab ab ab ab", "ab", "4-8", WantedMatch::First, Some(6..8)),
        ("ab ab ab ab", "ab", "3-8", WantedMatch::Last, Some(6..8)),
        ("ab ab ab ab", "ab", "3-7", WantedMatch::Last, Some(3..5)),
        ("ab ab ab ab", "ab", "3-8", WantedMatch::FirstAfter(3..5), Some(6..8)),
        ("ab ab ab ab", "ab", "3-8", WantedMatch::FirstAfter(6..8), None),
        ("ab ab ab ab", "ab", "3-8", WantedMatch::LastBefore(6), Some(3..5)),
        ("ab ab ab ab", "ab", "3-8", WantedMatch::LastBefore(3), None),
        ("ab ab ab ab", "ab", "0-2,9-11", WantedMatch::FirstAfter(0..2), Some(9..11)),
        ("\u{e9}\u{e9}\u{e9}", "x*", "2-4", WantedMatch::First, Some(2..2)),
    ];

    for (text, expression, searched, wanted, expected) in cases {
        let pattern = Regex::new(expression).expect("the expression is valid");
        let parts = searched.parse().expect("the parts make sense");

        // Act
        let found = wanted.find(text, (&pattern, Some(&parts)), &AtomicBool::new(false));

        // Assert
        assert_eq!(found, expected, "{expression} in {searched} of {text}: {wanted:?}");
    }
}

/// Covers FINDFILES-023: an empty match right behind another one is none, as in every other search, so the step goes on to the next.
#[test]
fn find_when_an_empty_match_would_stand_right_behind_the_selected_one_should_go_on_to_the_next() {
    // Arrange
    let pattern = Regex::new("a*").expect("the expression is valid");
    let text = "aab";
    let all: Vec<Range<usize>> = pattern.find_iter(text).map(|found| found.range()).collect();

    // Act
    let found = WantedMatch::FirstAfter(0..2).find(text, (&pattern, None), &AtomicBool::new(false));

    // Assert
    assert_eq!(all, [0..2, 3..3]);
    assert_eq!(found, Some(3..3));
}
