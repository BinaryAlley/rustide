//! Unit tests for [`PlaceDestinations`].

use std::path::Path;

use rustide_platform::PathDestination;

use crate::{place_destinations::PlaceDestinations, run_stretches::RunStretches};

/// Covers DIAGTOOLS-148: what was found out is known of its own event only.
#[test]
fn of_when_some_were_found_out_should_know_those_only() {
    // Arrange
    let mut destinations = PlaceDestinations::default();
    let [pier, quay] = ["Pier.cs", "Quay.cs"].map(|name| PathDestination::by_name(Path::new(name)));
    destinations.push(3, pier.clone());
    destinations.push(7, quay.clone());

    // Act
    let known = [2, 3, 5, 7, 8].map(|number| destinations.of(number).cloned());

    // Assert
    assert_eq!(known, [None, Some(pier), None, Some(quay), None]);
}

/// Covers DIAGTOOLS-111 and DIAGTOOLS-135: a session of very many pauses keeps no more of them than bars.
#[test]
fn push_when_very_many_come_should_keep_the_newest() {
    // Arrange
    let mut destinations = PlaceDestinations::default();
    let pier = PathDestination::by_name(Path::new("Pier.cs"));
    let capacity = u64::try_from(RunStretches::CAPACITY).expect("the capacity is small");

    // Act
    (0..=capacity).for_each(|number| destinations.push(number, pier.clone()));

    // Assert
    assert_eq!([0, 1, capacity].map(|number| destinations.of(number).is_some()), [false, true, true]);
}
