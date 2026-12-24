//! Unit tests for [`NameOrder`].

use crate::name_order::NameOrder;

/// Covers SETREE-038.
#[test]
fn of_when_names_are_sorted_by_it_should_order_them_by_character_without_case_and_leading_hyphens() {
    // Arrange
    let expected = [
        "",
        "-",
        ".dotted",
        "1",
        "10",
        "2",
        "_scored",
        "alpha",
        "ALPHA2",
        "Beta",
        "beta-1",
        "beta1",
        "--dashed",
        "File1",
        "File10",
        "file2",
        "same",
        "-Same",
        "--SAME",
        "\u{c4}hre",
        "\u{e4}hren",
    ];
    let mut names = expected;
    names.reverse();

    // Act
    names.sort_by_cached_key(|name| NameOrder::of(name));

    // Assert
    assert_eq!(names, expected);
}

/// Covers SETREE-038: names that differ in more than case have a place each, so that a map keyed by it keeps them apart.
#[test]
fn of_when_names_differ_only_in_case_should_be_equal_and_otherwise_not() {
    // Arrange
    let cases = [("Models", "models", true), ("Models", "-Models", false), ("-a", "--a", false), ("a-", "a", false)];

    for (first, second, is_same) in cases {
        // Act
        let orders = [first, second].map(NameOrder::of);

        // Assert
        assert_eq!(orders[0] == orders[1], is_same, "{first} and {second}");
    }
}
