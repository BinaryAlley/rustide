//! Integration tests for [`CompletionItemId`].

use rustide_language::CompletionItemId;

#[test]
fn get_when_created_from_a_number_should_return_that_number() {
    // Arrange
    let cases = [("the smallest", 0_u32), ("one", 1), ("the largest", u32::MAX)];

    for (case, number) in cases {
        // Act
        let id = CompletionItemId::new(number);

        // Assert
        assert_eq!(id.get(), number, "case: {case}");
    }
}

#[test]
fn new_when_numbers_differ_should_give_identifiers_that_differ() {
    // Act
    let first = CompletionItemId::new(7);

    // Assert
    assert_eq!(first, CompletionItemId::new(7), "an item is found again by its number");
    assert_ne!(first, CompletionItemId::new(8));
}
