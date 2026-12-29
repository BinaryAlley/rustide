//! Unit tests for [`KindFilters`].

use serde_json::json;

use crate::row_filter::{KindFilters, KindMode, RowFilter, TypeKind};

/// Covers MEMPROF-062: a kind is listed alone or left out, and the same choice once more takes it back.
#[test]
fn with_toggled_when_the_same_mode_is_chosen_again_should_take_it_back() {
    // Arrange
    let none = KindFilters::default();

    // Act
    let only = none.with_toggled(TypeKind::Arrays, KindMode::Only);
    let without = only.with_toggled(TypeKind::Arrays, KindMode::Without);
    let back = without.with_toggled(TypeKind::Arrays, KindMode::Without);

    // Assert
    assert_eq!((only.mode_of(TypeKind::Arrays), only.mode_of(TypeKind::Generic)), (Some(KindMode::Only), None));
    assert_eq!(without.state(), json!([{ "kind": "arrays", "mode": "without" }]));
    assert_eq!(back, none);
}

/// Covers MEMPROF-062: a menu entry alone makes the filter one that leaves something out.
#[test]
fn is_empty_when_only_a_kind_is_chosen_should_be_false() {
    // Arrange
    let kinds = KindFilters::default().with_toggled(TypeKind::Generic, KindMode::Without);

    // Act
    let filter = RowFilter { kinds, ..RowFilter::default() };

    // Assert
    assert!(!filter.is_empty() && RowFilter::default().is_empty());
}

/// Covers MEMPROF-140: every kind and mode is found by the name that the command has for it.
#[test]
fn from_name_when_given_each_name_should_find_it() {
    // Act and assert
    for kind in TypeKind::ALL {
        assert_eq!(TypeKind::from_name(kind.name()), Some(kind));
    }
    for mode in [KindMode::Only, KindMode::Without] {
        assert_eq!(KindMode::from_name(mode.name()), Some(mode));
    }
    assert_eq!((TypeKind::from_name("other"), KindMode::from_name("other")), (None, None));
}
