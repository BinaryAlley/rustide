//! Unit tests for [`RowExpansion`].

use crate::RowExpansion;

/// Covers GODEF-017: a row that can be expanded has the icon of its state, another one for each, and a row that cannot has none.
#[test]
fn icon_name_when_called_should_name_one_icon_for_each_state_that_has_one() {
    // Act
    let names = [RowExpansion::None, RowExpansion::Collapsed, RowExpansion::Expanded].map(RowExpansion::icon_name);

    // Assert
    assert_eq!(names, [None, Some("chevron-collapsed"), Some("chevron-expanded")]);
}
