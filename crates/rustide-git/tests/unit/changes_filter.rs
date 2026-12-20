//! Unit tests for [`ChangesFilter`].

use crate::{RepositoryPath, changes_filter::ChangesFilter};

#[test]
fn matches_when_the_name_or_the_folder_contains_the_text_without_regard_to_case_should_return_true() {
    // Arrange
    let path = RepositoryPath::from_bytes(b"src/Models/Cart.cs".to_vec());
    let cases = [("cart", true), ("MODELS", true), ("src/models", true), ("order", false)];

    for (filter, expected) in cases {
        // Act
        let matches = ChangesFilter::new(filter).matches(&path);

        // Assert
        assert_eq!(matches, expected, "case: {filter}");
    }
}

#[test]
fn matches_when_nothing_is_filtered_should_keep_every_path() {
    // Arrange
    let path = RepositoryPath::from_bytes(b"src/Cart.cs".to_vec());

    // Act
    let filter = ChangesFilter::new("");

    // Assert
    assert!(filter.is_empty() && filter.matches(&path));
}
