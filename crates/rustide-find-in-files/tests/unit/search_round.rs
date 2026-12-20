//! Unit tests for the rounds of steps (QUICKFIND-035): in which order they look at the files, and where they end.

use std::{collections::HashMap, ops::Range, path::Path, sync::atomic::AtomicBool};

use regex::Regex;
use rustide_text::TextVersion;

use crate::{
    file_to_search::{FileToSearch, TextSource},
    find_step::{StepDirection, StepStart, WantedMatch},
    path_key::PathKey,
    search_round::{DocumentCaret, FileStand, RoundCourse, RoundStand},
};

/// The text of every file in these tests, with a match at 0, 10 and 20.
const TEXT: &str = "ab        ab        ab";

/// Where a step goes: the file, the match, whether the end of the file was passed for it, and how far the round is then.
type Step = (usize, usize, bool, RoundStand);

/// Returns the key of the file `name`.
fn key(name: &str) -> PathKey {
    PathKey::new(Path::new(name))
}

/// Returns the files `names`, which are in order.
fn files(names: &[&str]) -> Vec<FileToSearch> {
    names.iter().map(|name| FileToSearch::new(Path::new(name), TextSource::Disk)).collect()
}

/// Returns the carets of the open documents, each as its name and its selection.
fn carets(open: &[(&str, Range<usize>)]) -> HashMap<PathKey, DocumentCaret> {
    open.iter().map(|(name, selection)| (key(name), DocumentCaret { selection: selection.clone(), version: TextVersion::default() })).collect()
}

/// Returns the step from `start` in `direction` with `course` among `searched`, or `None` when there is no other match.
fn step(searched: &[FileToSearch], course: &RoundCourse, direction: StepDirection, start: Option<StepStart>) -> Option<Step> {
    let pattern = Regex::new("ab").expect("the expression is right");
    let (looks, first) = course.looks(searched, direction, start);
    looks.into_iter().find_map(|look| {
        let found = look.wanted.find(TEXT, (&pattern, None), &AtomicBool::new(false))?;
        Some((look.file_index, found.start, look.has_begun_again, RoundStand { first: first.clone()?, in_file: look.stand? }))
    })
}

/// Returns the matches of a whole round in `direction` through the files `names` from the selection in the active document `active`, where the documents `open`
/// are open. Each is the name of its file, where it begins, and whether the end of the file was passed for it.
fn round(names: &[&'static str], open: &[(&str, Range<usize>)], active: &str, direction: StepDirection) -> Vec<(&'static str, usize, bool)> {
    let searched = files(names);
    let (mut selections, mut going) = (carets(open), None);
    let mut start = selections.get(&key(active)).map(|caret| StepStart { key: key(active), selection: caret.selection.clone() });
    let mut visited = Vec::new();
    while let Some((index, place, has_passed_end, stand)) = step(&searched, &RoundCourse { going, carets: selections.clone() }, direction, start) {
        let name = names.get(index).copied().unwrap_or_default();
        visited.push((name, place, has_passed_end));
        assert!(visited.len() < 100, "the round does not end: {visited:?}");
        // The document is open then, with the match selected.
        let selection = place..place + 2;
        selections.insert(key(name), DocumentCaret { selection: selection.clone(), version: TextVersion::default() });
        start = Some(StepStart { key: key(name), selection });
        going = Some(stand);
    }
    visited
}

/// Covers QUICKFIND-035: each match once, an open document from its caret round to its caret, and a closed file from one end to the other.
#[test]
fn looks_when_a_round_goes_on_to_its_end_should_visit_each_match_once() {
    // Arrange
    let names = ["a", "b", "c"];
    let open = [("b", 10..12), ("c", 5..5)];
    let cases = [
        (
            StepDirection::Next,
            vec![
                ("b", 20, false),
                ("b", 0, true),
                ("b", 10, false),
                ("c", 10, false),
                ("c", 20, false),
                ("c", 0, true),
                ("a", 0, false),
                ("a", 10, false),
                ("a", 20, false),
            ],
        ),
        (
            StepDirection::Previous,
            vec![
                ("b", 0, false),
                ("b", 20, true),
                ("b", 10, false),
                ("a", 20, false),
                ("a", 10, false),
                ("a", 0, false),
                ("c", 0, false),
                ("c", 20, true),
                ("c", 10, false),
            ],
        ),
    ];

    for (direction, expected) in cases {
        // Act
        let visited = round(&names, &open, "b", direction);

        // Assert
        assert_eq!(visited, expected, "{direction:?}");
    }
}

/// Covers QUICKFIND-035: when the active document is not searched, the round goes through all files from one end to the other.
#[test]
fn looks_when_the_active_document_is_not_searched_should_begin_at_the_first_file() {
    for (direction, expected) in [
        (StepDirection::Next, [("a", 0), ("a", 10), ("a", 20), ("b", 0), ("b", 10), ("b", 20)]),
        (StepDirection::Previous, [("b", 20), ("b", 10), ("b", 0), ("a", 20), ("a", 10), ("a", 0)]),
    ] {
        // Act
        let visited = round(&["a", "b"], &[("elsewhere", 0..0)], "elsewhere", direction);

        // Assert
        assert_eq!(visited, expected.map(|(name, place)| (name, place, false)), "{direction:?}");
    }
}

/// Covers QUICKFIND-035: the round ends where it began, also when the file in which that was is not searched any more.
#[test]
fn looks_when_the_first_file_is_gone_should_end_before_the_next_one() {
    // Arrange: the round began in "b" and is in "d" now, at its last match. "b" is gone.
    let searched = files(&["a", "c", "d", "e"]);
    for (direction, selection, expected) in [(StepDirection::Next, 20..22, vec![3, 0]), (StepDirection::Previous, 0..2, vec![1])] {
        let going = Some(RoundStand { first: key("b"), in_file: FileStand { origin: None, has_passed_end: false } });
        let course = RoundCourse { going, carets: HashMap::new() };

        // Act
        let (looks, _) = course.looks(&searched, direction, Some(StepStart { key: key("d"), selection }));

        // Assert
        let mut others: Vec<usize> = looks.iter().map(|look| look.file_index).filter(|index| *index != 2).collect();
        others.dedup();
        assert_eq!(others, expected, "{direction:?}");
    }
}

/// Covers QUICKFIND-035: what lies on the other side of the caret counts as far as the caret only.
#[test]
fn find_when_there_is_a_limit_should_stay_on_its_side() {
    // Arrange
    let pattern = Regex::new("ab").expect("the expression is right");
    let cases = [
        (WantedMatch::FirstUpTo(None, 5), Some(0)),
        (WantedMatch::FirstUpTo(None, 0), None),
        (WantedMatch::FirstUpTo(Some(0..2), 11), Some(10)),
        (WantedMatch::FirstUpTo(Some(0..2), 10), None),
        (WantedMatch::LastFrom(5, None), Some(20)),
        (WantedMatch::LastFrom(21, None), None),
        (WantedMatch::LastFrom(10, Some(20)), Some(10)),
        (WantedMatch::LastFrom(11, Some(20)), None),
    ];

    for (wanted, expected) in cases {
        // Act
        let found = wanted.find(TEXT, (&pattern, None), &AtomicBool::new(false));

        // Assert
        assert_eq!(found.map(|place| place.start), expected, "{wanted:?}");
    }
}
