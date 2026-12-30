//! Unit tests for [`MemberMeasures`].

use crate::member_measures::MemberMeasures;

/// Covers COVERAGE-071: the branches that begin at one place are the ways out of one decision.
#[test]
fn of_branches_when_there_are_decisions_should_add_and_multiply_their_ways() {
    // Arrange
    let two_conditions_and_a_switch_of_four = [10, 10, 30, 30, 50, 50, 50, 50];

    // Act
    let measures = [Vec::new(), vec![10, 10], two_conditions_and_a_switch_of_four.to_vec()].map(MemberMeasures::of_branches);

    // Assert
    assert_eq!(measures.map(|measure| (measure.cyclomatic, measure.npath)), [(1, 1), (2, 2), (6, 16)]);
}

/// Covers COVERAGE-015, COVERAGE-071: so many ways that they cannot be counted are the greatest number, not a small one.
#[test]
fn of_branches_when_there_are_too_many_ways_should_give_the_greatest_number() {
    // Act
    let measures = MemberMeasures::of_branches((0..100).flat_map(|offset| [offset, offset]));

    // Assert
    assert_eq!((measures.cyclomatic, measures.npath), (101, u32::MAX));
}

/// Covers COVERAGE-005, COVERAGE-071.
#[test]
fn greatest_when_frameworks_differ_should_take_the_greater_number_of_each() {
    // Arrange
    let [one, other] = [MemberMeasures { cyclomatic: 3, npath: 8 }, MemberMeasures { cyclomatic: 4, npath: 5 }];

    // Act
    let greatest = one.greatest(other);

    // Assert
    assert_eq!(greatest, MemberMeasures { cyclomatic: 4, npath: 8 });
}

/// Covers COVERAGE-071: the score is the complexity alone when everything ran, and more than its square when nothing did.
#[test]
fn crap_score_when_less_is_covered_should_grow() {
    // Arrange
    let measures = MemberMeasures { cyclomatic: 5, npath: 16 };

    // Act
    let scores = [(4, 4), (2, 4), (0, 4), (0, 0), (9, 4)].map(|(covered, coverable)| measures.crap_score(covered, coverable));

    // Assert
    let expected = [5.0, 8.125, 30.0, 5.0, 5.0];
    assert!(scores.iter().zip(expected).all(|(score, wanted)| (score - wanted).abs() < 1e-9), "{scores:?}");
}
