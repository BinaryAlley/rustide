//! Unit tests for [`BreakpointGroups`].

use super::BreakpointGroups;

/// Covers BREAKPOINT-066 and BREAKPOINT-067: names are listed in the order of the alphabet, and one that differs only in its capitals is the same group.
#[test]
fn add_when_a_name_differs_only_in_capitals_should_return_the_group_that_is_there() {
    // Arrange
    let mut groups = BreakpointGroups::default();

    // Act
    let added = ["totals", " Cart ", "TOTALS", "", "two\nlines"].map(|name| groups.add(name));

    // Assert
    let expected = [Some("totals"), Some("Cart"), Some("totals"), None, None];
    assert_eq!(added.each_ref().map(Option::as_deref), expected);
    assert_eq!(groups.names().collect::<Vec<_>>(), ["Cart", "totals"]);
    assert_eq!((groups.count(), groups.is_empty(), groups.find("CART")), (2, false, Some("Cart")));
}

#[test]
fn remove_when_the_group_is_there_should_remove_it_once() {
    // Arrange
    let mut groups = BreakpointGroups::default();
    groups.add("Cart").expect("the name can be used");

    // Act
    let removed = [groups.remove("cart"), groups.remove("cart")];

    // Assert
    assert_eq!(removed, [true, false]);
    assert!(groups.is_empty());
}
