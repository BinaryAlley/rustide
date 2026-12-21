//! Integration tests for the [`Utf16Column`] type.

use rustide_language::Utf16Column;

/// Covers INHERIT-031: a column of an inheritance target keeps the UTF-16 units it was given, and starts at zero by default.
#[test]
fn utf16_column_when_created_should_give_its_units_and_compare_by_them() {
    let column = Utf16Column::new(7);
    assert_eq!(column.get(), 7);
    assert_eq!(Utf16Column::default().get(), 0);
    assert!(Utf16Column::new(2) < Utf16Column::new(10));
}
