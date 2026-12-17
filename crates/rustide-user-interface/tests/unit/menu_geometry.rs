//! Unit tests for [`MenuGeometry`].

use rustide_theme::Theme;

use crate::{MenuGeometry, MenuRowShape};

#[test]
fn new_when_menu_has_items_and_separators_should_stack_them_inside_the_padding() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let shapes = [MenuRowShape::Item, MenuRowShape::Separator, MenuRowShape::Item];

    // Act
    let geometry = MenuGeometry::new(&shapes, 100.0, 50.0, &metrics);

    // Assert
    let tops = &geometry.row_tops;
    assert_eq!(tops.len(), 3);
    assert!(tops.windows(2).all(|pair| pair.first() < pair.get(1)));
    let item_height = tops.get(1).zip(tops.first()).map(|(second, first)| second - first);
    let separator_height = tops.get(2).zip(tops.get(1)).map(|(third, second)| third - second);
    assert!(item_height > separator_height);
    assert!(tops.first().is_some_and(|first| *first > 0.0));
    assert!(tops.last().is_some_and(|last| last + metrics.menu_row_height.get() < geometry.height));
}

#[test]
fn new_when_labels_are_longer_should_be_wider_and_move_the_shortcut_column() {
    // Arrange
    let metrics = Theme::dark().metrics;

    // Act
    let narrow = MenuGeometry::new(&[MenuRowShape::Item], 80.0, 40.0, &metrics);
    let wide = MenuGeometry::new(&[MenuRowShape::Item], 160.0, 40.0, &metrics);

    // Assert
    assert!(wide.width > narrow.width);
    assert!(wide.shortcut_left > narrow.shortcut_left);
    assert!((wide.label_left - narrow.label_left).abs() < f32::EPSILON);
    assert!(narrow.shortcut_left > narrow.label_left + 80.0);
    assert!(narrow.width > narrow.shortcut_left + 40.0);
}
