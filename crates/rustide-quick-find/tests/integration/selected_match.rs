//! Integration tests for Find Next when the match that the view shows is selected already (QUICKFIND-011).

use crate::quick_find_shell::{FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell, places_of};

/// The text of the document.
const SHOP: &str = "cart one\ncart two\ncart three\n";

/// Covers QUICKFIND-011: after Ctrl+F with a selected word, the match that the view shows is selected already, so both commands leave it.
#[test]
fn find_next_when_the_shown_match_is_selected_already_should_go_on_to_the_next_one() {
    let carts = places_of("cart", SHOP);
    for (command, expected) in [(FIND_NEXT, 2), (FIND_PREVIOUS, 0)] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.select(carts[1].clone());
        shell.run(QUICK_FIND, &[]);

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!(shell.selection(), carts[expected], "{command}");
    }
}

/// Covers QUICKFIND-011: a part of the match is not the match, which is selected first.
#[test]
fn find_next_when_a_part_of_the_shown_match_is_selected_should_select_the_match() {
    // Arrange
    let carts = places_of("cart", SHOP);
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.select(carts[1].start..carts[1].end - 1);
    shell.run(QUICK_FIND, &[]);
    shell.choose("text", "cart");

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!(shell.selection(), carts[1]);
}
