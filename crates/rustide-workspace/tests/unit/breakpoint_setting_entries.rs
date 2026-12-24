//! Unit tests of how a file names what a breakpoint waits for.

use std::path::PathBuf;

use super::{OtherPlaces, settle_waits};
use crate::{Breakpoint, BreakpointId, SourcePosition};

/// Returns breakpoints of which each waits for the place, counted from one, that `awaited` has for it.
fn waiting(awaited: &[Option<u64>]) -> Vec<Breakpoint> {
    let at = |line| SourcePosition { line, column: Some(1) };
    let waiting = |awaited: &Option<u64>| {
        let mut breakpoint = Breakpoint::new(PathBuf::from("Cart.cs"), at(1)..at(2));
        breakpoint.settings.waits_for = awaited.map(BreakpointId::new);
        breakpoint
    };
    awaited.iter().map(waiting).collect()
}

/// Returns what each of `breakpoints` waits for.
fn awaited(breakpoints: &[Breakpoint]) -> Vec<Option<u64>> {
    breakpoints.iter().map(|breakpoint| breakpoint.settings.waits_for.map(BreakpointId::get)).collect()
}

/// Returns the places of `count` breakpoints that have the same place in both lists.
fn same_places(count: u64) -> OtherPlaces {
    (1..=count).map(|place| (BreakpointId::new(place), BreakpointId::new(place))).collect()
}

/// Covers BREAKPOINT-086: a file can say that breakpoints wait in a circle, which the first one of each circle leaves. Those that only lead into one stay.
#[test]
fn settle_waits_when_some_wait_in_a_circle_should_free_the_first_of_each() {
    let cases = [
        ("none waits", vec![None, None], vec![None, None]),
        ("a row", vec![Some(2), Some(3), None], vec![Some(2), Some(3), None]),
        ("itself", vec![Some(1), Some(1)], vec![None, Some(1)]),
        ("two", vec![Some(2), Some(1)], vec![None, Some(1)]),
        ("a way into a circle", vec![Some(3), Some(4), Some(2), Some(3)], vec![Some(3), None, Some(2), Some(3)]),
        ("two circles", vec![Some(2), Some(1), Some(4), Some(3)], vec![None, Some(1), None, Some(3)]),
        ("one that is not there", vec![Some(9), Some(0)], vec![None, None]),
    ];
    for (name, written, expected) in cases {
        // Arrange
        let mut breakpoints = waiting(&written);

        // Act
        settle_waits(&mut breakpoints, &same_places(u64::try_from(written.len()).expect("a case is small")));

        // Assert
        assert_eq!(awaited(&breakpoints), expected, "case: {name}");
    }
}

/// Covers BREAKPOINT-073 and BREAKPOINT-086: thousands that wait in one circle are looked at once each, so that a hostile file does not hold anything up.
#[test]
fn settle_waits_when_thousands_wait_in_one_circle_should_free_the_first_only() {
    // Arrange
    let count = 10_000_u64;
    let written: Vec<Option<u64>> = (1..=count).map(|place| Some(if place == count { 1 } else { place + 1 })).collect();
    let mut breakpoints = waiting(&written);

    // Act
    settle_waits(&mut breakpoints, &same_places(count));

    // Assert
    let free = breakpoints.iter().filter(|breakpoint| breakpoint.settings.waits_for.is_none()).count();
    assert_eq!((free, awaited(&breakpoints).first().copied().flatten()), (1, None));
}
