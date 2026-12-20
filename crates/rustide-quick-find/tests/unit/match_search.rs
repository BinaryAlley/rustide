//! Unit tests for which match a step goes to (QUICKFIND-011).

use std::ops::Range;

use rustide_text::ByteOffset;

use super::{MatchInStep, MatchSearch};
use crate::search_step::StepDirection;

/// Returns the place from `start` to `end`.
fn place(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Returns where `search` goes among the matches that come in `parts`, as where the match begins and whether the search began again.
fn result_of(mut search: MatchSearch, parts: &[&[Range<ByteOffset>]]) -> Option<(usize, bool)> {
    let found = parts.iter().find_map(|part| search.look_at(part)).or_else(|| search.finish());
    found.map(|MatchInStep { place: found_place, has_begun_again }| (found_place.start.get(), has_begun_again))
}

#[test]
fn look_at_when_the_matches_come_in_parts_should_find_the_same_as_in_one() {
    // Arrange
    let places = [place(0, 4), place(10, 14), place(20, 24)];
    let (next, previous) = (StepDirection::Next, StepDirection::Previous);
    let cases = [
        ("at the match", next, 10, None, Some((10, false))),
        ("at the match that is selected", next, 10, Some(place(10, 14)), Some((20, false))),
        ("a part of the match is selected", next, 10, Some(place(10, 12)), Some((10, false))),
        ("after the last", next, 21, None, Some((0, true))),
        ("at the last, which is selected", next, 20, Some(place(20, 24)), Some((0, true))),
        ("before a match", previous, 10, None, Some((0, false))),
        ("after all", previous, 30, None, Some((20, false))),
        ("after the last, which is selected", previous, 24, Some(place(20, 24)), Some((10, false))),
        ("before the first", previous, 0, None, Some((20, true))),
    ];

    for (case, direction, origin, selected, expected) in cases {
        for split in 0..=places.len() {
            // Act
            let search = MatchSearch::new(direction, ByteOffset::new(origin), selected.clone());
            let found = result_of(search, &[&places[..split], &places[split..]]);

            // Assert
            assert_eq!(found, expected, "{case}, split at {split}");
        }
    }
}

#[test]
fn finish_when_there_is_one_match_should_stay_at_it() {
    for direction in [StepDirection::Next, StepDirection::Previous] {
        // Arrange
        let search = MatchSearch::new(direction, ByteOffset::new(5), Some(place(5, 9)));

        // Act
        let found = result_of(search, &[&[place(5, 9)]]);

        // Assert
        assert_eq!(found, Some((5, true)), "{direction:?}");
    }
}

#[test]
fn finish_when_there_is_no_match_should_find_none() {
    for direction in [StepDirection::Next, StepDirection::Previous] {
        // Act
        let found = result_of(MatchSearch::new(direction, ByteOffset::new(5), None), &[&[]]);

        // Assert
        assert_eq!(found, None, "{direction:?}");
    }
}

/// Covers QUICKFIND-037: backwards from a place in a match, as after the caret was put there, the one before it counts.
#[test]
fn ending_before_origin_when_a_match_reaches_over_the_origin_should_leave_it_out() {
    // Arrange
    let places = [place(0, 4), place(10, 14), place(20, 24)];
    let (next, previous) = (StepDirection::Next, StepDirection::Previous);
    let cases = [
        ("in a match", previous, 12, Some((0, false))),
        ("at the end of a match", previous, 14, Some((10, false))),
        ("in the first match", previous, 2, Some((20, true))),
        ("in a match, but forwards", next, 12, Some((20, false))),
    ];

    for (case, direction, origin, expected) in cases {
        for split in 0..=places.len() {
            // Act
            let search = MatchSearch::new(direction, ByteOffset::new(origin), None).ending_before_origin();
            let found = result_of(search, &[&places[..split], &places[split..]]);

            // Assert
            assert_eq!(found, expected, "{case}, split at {split}");
        }
    }
}
