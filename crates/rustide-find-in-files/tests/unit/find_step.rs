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
        let found = wanted.find(text, &pattern, &AtomicBool::new(false));

        // Assert
        assert_eq!(found, expected, "{expression} in {text}: {wanted:?}");
    }
}
