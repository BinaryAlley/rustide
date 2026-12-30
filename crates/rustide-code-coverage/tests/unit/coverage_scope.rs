//! Unit tests for [`CoverageScope`].

use std::path::PathBuf;

use crate::coverage_scope::{CoverageScope, can_be_included, parts_of};

/// Returns the absolute path of `relative`, which is written with `/`.
fn absolute(relative: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { "C:/" } else { "/" }).join(relative)
}

/// Covers COVERAGE-015, COVERAGE-061: only sources in the folders of the solution and its projects count, and none in a folder for migrations.
#[test]
fn has_source_when_a_file_is_elsewhere_or_a_migration_should_leave_it_out() {
    // Arrange
    let folders = ["Migrations/Shop", "Shared/Library"].map(|folder| parts_of(&absolute(folder))).to_vec();
    let scope = CoverageScope { folders, ..CoverageScope::default() };
    let has = |relative: &str| scope.has_source(&absolute(relative));

    // Act
    let counted = ["Migrations/Shop/Core/Cart.cs", "Shared/Library/Text.cs", "Migrations/Shop/Migrations.cs"].map(has);
    let left_out = [
        "Migrations/Other/Cart.cs",
        "Migrations/ShopOther/Cart.cs",
        "Migrations/Shop/../Other/Cart.cs",
        "Migrations/Shop/Data/Migrations/First.cs",
        "Migrations/Shop/Data/Migrations/Old/First.cs",
        "Migrations/Shop",
    ]
    .map(has);

    // Assert
    assert_eq!(counted, [true; 3]);
    assert_eq!(left_out, [false; 6]);
    assert!(!scope.has_source(&PathBuf::from("Core/Cart.cs")));
}

/// Covers COVERAGE-060: a name that would mean something else to the collector is not given to it.
#[test]
fn can_be_included_when_a_name_has_a_character_with_a_meaning_should_refuse_it() {
    // Act
    let outcomes = ["Shop.Core", "Shop Core-2", "", "*", "[a]*", "a,b", "a/b", "a\nb"].map(can_be_included);

    // Assert
    assert_eq!(outcomes, [true, true, false, false, false, false, false, false]);
}
