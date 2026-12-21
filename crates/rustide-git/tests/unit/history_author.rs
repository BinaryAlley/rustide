//! Unit tests for the author's picture in the history (GITHISTORY-035).

use crate::history_author::{color_index, initials};

#[test]
fn initials_when_called_should_take_the_first_letters_of_two_words() {
    // Arrange
    let cases = [("Ada Example", "AE"), ("ada lovelace", "AL"), ("Plato", "P"), ("", ""), ("  Grace   Brewster   Hopper ", "GB")];

    for (name, expected) in cases {
        // Act
        let initials = initials(name);

        // Assert
        assert_eq!(initials, expected, "case: {name:?}");
    }
}

#[test]
fn color_index_when_called_should_give_the_same_color_for_the_same_name_every_time() {
    // Arrange
    let names = ["Ada Example", "Grace Hopper", "Linus Torvalds"];

    // Act
    let first: Vec<usize> = names.iter().map(|name| color_index(name, 11)).collect();
    let second: Vec<usize> = names.iter().rev().map(|name| color_index(name, 11)).rev().collect();

    // Assert
    assert_eq!(first, second);
    assert!(first.iter().all(|index| *index < 11));
    assert_eq!(color_index("anything", 0), 0);
}
