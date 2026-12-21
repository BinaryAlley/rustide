//! Unit tests for [`Branch`].

use std::cmp::Ordering;

use crate::{Branch, branch::compare_names};

/// Returns a local branch named `name`.
fn branch(name: &str) -> Branch {
    Branch {
        name: name.to_owned(),
        is_remote: false,
        commit_id: "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d".to_owned(),
        date: "2026-12-19T10:30:00+00:00".to_owned(),
        author: "Ada Example <ada@example.invalid>".to_owned(),
        message: "Add the cart total".to_owned(),
        follows: None,
        outgoing: None,
        incoming: None,
    }
}

#[test]
fn matches_filter_when_words_are_in_any_order_and_case_should_match() {
    // Arrange
    let branch = branch("feature/cart-total");

    // Act
    let matches = ["", "CART", "total cart", " feature  CART  total ", "feature/x"];

    // Assert
    let results: Vec<bool> = matches.iter().map(|filter| branch.matches_filter(filter)).collect();
    assert_eq!(results, [true, true, true, true, false]);
}

#[test]
fn compare_names_when_names_differ_in_case_should_order_them_without_regard_to_case() {
    // Arrange
    let pairs = [
        ("alpha", "Beta", Ordering::Less),
        ("cart", "Cart", Ordering::Greater),
        ("Same", "same", Ordering::Less),
        ("topic", "topic", Ordering::Equal),
        ("éclair", "zebra", Ordering::Greater),
    ];

    for (one, other, expected) in pairs {
        // Act
        let order = compare_names(one, other);

        // Assert
        assert_eq!(order, expected, "case: {one} {other}");
    }
}

#[test]
fn tooltip_when_called_should_have_a_line_for_each_part_and_an_empty_line_before_the_message() {
    // Arrange
    let branch = branch("feature/cart-total");

    // Act
    let tooltip = branch.tooltip();

    // Assert
    assert_eq!(
        tooltip,
        "feature/cart-total\n1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d\nAda Example <ada@example.invalid>\n2026-12-19T10:30:00+00:00\n\nAdd the cart total"
    );
}

#[test]
fn local_name_of_remote_when_the_branch_is_remote_should_drop_the_first_part() {
    // Arrange
    let remote = Branch { is_remote: true, name: "origin/feature/cart-total".to_owned(), ..branch("") };
    let local = branch("feature/cart-total");

    // Act
    let remote_name = remote.local_name_of_remote().map(str::to_owned);
    let local_name = local.local_name_of_remote().map(str::to_owned);

    // Assert
    assert_eq!(remote_name.as_deref(), Some("feature/cart-total"));
    assert_eq!(local_name, None);
}
