//! Unit tests for [`HiddenValues`] (FINDFILES-086, ERRORLIST-020).

use crate::hidden_values::HiddenValues;

/// Returns those of the values from 0 to 5 that `hidden` hides.
fn hidden_of(hidden: &HiddenValues<u8>) -> Vec<u8> {
    (0..=5).filter(|value| hidden.contains(value)).collect()
}

#[test]
fn hide_and_show_when_called_should_change_one_value() {
    // Arrange
    let mut hidden = HiddenValues::default();

    // Act
    hidden.hide(1);
    hidden.hide(2);
    let after_hiding = hidden_of(&hidden);
    hidden.show(1);

    // Assert
    assert_eq!((after_hiding, hidden_of(&hidden)), (vec![1, 2], vec![2]));
    hidden.show(2);
    assert!(hidden.is_empty());
}

#[test]
fn hide_all_when_called_should_hide_the_values_and_leave_new_ones_shown() {
    // Arrange
    let mut hidden = HiddenValues::default();
    hidden.hide(0);

    // Act
    hidden.hide_all([1, 2, 3].into_iter());
    let after_all = hidden_of(&hidden);
    hidden.show(2);
    let after_one = hidden_of(&hidden);
    hidden.hide(2);

    // Assert
    assert_eq!((after_all, after_one, hidden_of(&hidden)), (vec![0, 1, 2, 3], vec![0, 1, 3], vec![0, 1, 2, 3]));
    for value in 0..=3 {
        hidden.show(value);
    }
    assert!(hidden.is_empty());
}
