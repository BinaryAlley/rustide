//! Unit tests for [`MenuGeometry`].

use rustide_theme::Theme;

use crate::{MenuGeometry, MenuRowShape, menu_geometry::BORDER};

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

/// Covers QUICKFIND-039: over a zoomed text a menu grows as a whole, and only its border keeps its width.
#[test]
fn new_when_the_text_below_is_zoomed_should_grow_with_it_but_for_the_border() {
    // Arrange
    let shapes = [MenuRowShape::Item, MenuRowShape::Separator, MenuRowShape::Item];
    let without_border = |length: f32| length - BORDER;

    // Act
    let plain = MenuGeometry::new(&shapes, 80.0, 40.0, &Theme::dark().metrics);
    let zoomed = MenuGeometry::new(&shapes, 160.0, 80.0, &Theme::dark().over_text_at(2.0).metrics);

    // Assert
    assert!((without_border(zoomed.label_left) - 2.0 * without_border(plain.label_left)).abs() < 0.01, "{zoomed:?} beside {plain:?}");
    assert!((without_border(zoomed.shortcut_left) - 2.0 * without_border(plain.shortcut_left)).abs() < 0.01, "{zoomed:?} beside {plain:?}");
    for (large, small) in [(zoomed.width, plain.width), (zoomed.height, plain.height)] {
        assert!((large - 2.0 * BORDER - 2.0 * (small - 2.0 * BORDER)).abs() < 0.01, "{zoomed:?} beside {plain:?}");
    }
    for (large, small) in zoomed.row_tops.iter().zip(&plain.row_tops) {
        assert!((without_border(*large) - 2.0 * without_border(*small)).abs() < 0.01, "{zoomed:?} beside {plain:?}");
    }
}
