//! Unit tests for [`SplitDirection`].

use gpui::{Bounds, point, px, size};

use crate::{split_direction::SplitDirection, split_editor::SplitPane};

/// Covers SPLIT-035 and SPLIT-036: the directions are called stacked and side-by-side.
#[test]
fn named_when_given_the_name_of_a_direction_should_return_it_and_nothing_for_other_words() {
    // Act
    let named = ["stacked", "side-by-side", "Stacked", "sideways", ""].map(SplitDirection::named);

    // Assert
    assert_eq!(named, [Some(SplitDirection::Stacked), Some(SplitDirection::SideBySide), None, None, None]);
}

/// Covers SPLIT-026 and SPLIT-029: the panes of a direction belong together, and the new one is at the button that splits.
#[test]
fn panes_when_called_should_return_the_first_pane_and_the_other_one_of_the_same_direction() {
    for (direction, expected, new_pane) in [
        (SplitDirection::Stacked, [SplitPane::Upper, SplitPane::Lower], SplitPane::Upper),
        (SplitDirection::SideBySide, [SplitPane::Left, SplitPane::Right], SplitPane::Right),
    ] {
        // Act
        let panes = direction.panes();

        // Assert
        assert_eq!((panes, direction.new_pane()), (expected, new_pane), "{direction:?}");
        assert_eq!(panes.map(SplitPane::direction), [direction; 2], "{direction:?}");
        assert_eq!(panes.map(SplitPane::other), [expected[1], expected[0]], "{direction:?}");
    }
}

/// Covers SPLIT-030 and SPLIT-031: the divider of a split side by side moves along the width, that of a stacked one along the height.
#[test]
fn extent_when_called_should_measure_along_the_way_of_the_divider() {
    // Arrange
    let area = Bounds::new(point(px(10.0), px(20.0)), size(px(300.0), px(400.0)));

    // Act
    let measured = [SplitDirection::Stacked, SplitDirection::SideBySide].map(|direction| (direction.extent(area), direction.along(area.origin)));

    // Assert
    assert_eq!(measured, [((px(20.0), px(400.0)), px(20.0)), ((px(10.0), px(300.0)), px(10.0))]);
}
