//! Unit tests for [`DeterministicRandom`].

use std::ops::RangeInclusive;

use crate::DeterministicRandom;

#[test]
fn u64_in_when_called_should_stay_inside_the_range() {
    // Arrange
    let mut random = DeterministicRandom::default();
    let backwards = RangeInclusive::new(10, 3);
    let cases = [(0..=0, 0, 0), (5..=9, 5, 9), (0..=u64::MAX, 0, u64::MAX), (backwards, 10, 10)];

    for (range, low, high) in cases {
        // Act
        let values: Vec<u64> = (0..200).map(|_| random.u64_in(range.clone())).collect();

        // Assert
        assert!(values.iter().all(|value| (low..=high).contains(value)), "case: {low}..={high}");
    }
}

#[test]
fn default_when_two_sources_are_created_should_draw_the_same_values() {
    // Arrange
    let mut first = DeterministicRandom::default();
    let mut second = DeterministicRandom::default();

    // Act
    let first_values: Vec<usize> = (0..50).map(|_| first.usize_in(0..=1000)).collect();
    let second_values: Vec<usize> = (0..50).map(|_| second.usize_in(0..=1000)).collect();

    // Assert
    assert_eq!(first_values, second_values);
    assert!(first_values.windows(2).any(|pair| pair.first() != pair.get(1)));
}

#[test]
fn text_when_called_should_have_the_length_in_characters_and_mix_widths() {
    // Arrange
    let mut random = DeterministicRandom::default();

    // Act
    let texts: Vec<String> = (0..50).map(|_| random.text(3..=40)).collect();

    // Assert
    assert!(texts.iter().all(|text| (3..=40).contains(&text.chars().count())));
    let joined: String = texts.concat();
    assert!(joined.chars().any(|character| character.len_utf8() == 1));
    assert!(joined.chars().any(|character| character.len_utf8() > 1));
}

#[test]
fn identifier_when_called_should_start_with_a_letter_and_hold_only_letters_and_digits() {
    // Arrange
    let mut random = DeterministicRandom::default();

    // Act
    let identifiers: Vec<String> = (0..50).map(|_| random.identifier(0..=12)).collect();

    // Assert
    assert!(identifiers.iter().all(|identifier| identifier.chars().next().is_some_and(|first| first.is_ascii_alphabetic())));
    assert!(identifiers.iter().all(|identifier| identifier.chars().all(|character| character.is_ascii_alphanumeric())));
    assert!(identifiers.iter().all(|identifier| (1..=12).contains(&identifier.len())));
}
