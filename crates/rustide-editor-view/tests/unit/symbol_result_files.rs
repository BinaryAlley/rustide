//! Unit tests for [`SymbolResultFiles`].

use std::{path::Path, sync::Arc};

use crate::symbol_result_files::SymbolResultFiles;

/// Covers FINDREF-009: every file is kept once, whatever the spelling of its path, with its name and whole path as they came first.
#[test]
fn add_when_a_file_comes_again_should_return_the_one_that_is_there() {
    // Arrange
    let mut files = SymbolResultFiles::default();

    // Act
    let (first, is_first_new) = files.add(Path::new("shop/Basket.cs"));
    let (second, is_second_new) = files.add(Path::new("shop/Market.cs"));
    let (again, is_again_new) = files.add(Path::new("shop/Basket.cs"));

    // Assert
    assert_eq!((is_first_new, is_second_new, is_again_new), (true, true, false));
    assert!(Arc::ptr_eq(&first, &again));
    assert_eq!((first.number, second.number), (0, 1));
    assert_eq!((first.name.as_str(), first.path_text.as_str()), ("Basket.cs", "shop/Basket.cs"));
    assert!(files.find(Path::new("shop/Market.cs")).is_some_and(|found| Arc::ptr_eq(found, &second)));
    assert!(files.find(Path::new("shop/Other.cs")).is_none());
}
