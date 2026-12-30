//! Unit tests for which items the bottom bar has room for.

use crate::bottom_bar_items::{BottomBarItem, BottomBarItems, BottomBarWidths};

/// Every item that gives way, in the order in which they go.
const IN_ORDER: [BottomBarItem; 4] = [BottomBarItem::LineEnding, BottomBarItem::Indentation, BottomBarItem::ZoomBox, BottomBarItem::WholeCaretPosition];

/// Widths of items that are easy to add up: 460 together, and 350 without the file health and with the caret position of this document.
const WIDTHS: BottomBarWidths = BottomBarWidths {
    zoom_box: 70.0,
    file_health: 80.0,
    widest_caret_position: 130.0,
    caret_position: 100.0,
    indentation: 60.0,
    line_ending: 90.0,
    split_button: 30.0,
};

/// Covers SPLIT-027 and EDITOR-039: the split button takes room from the horizontal scroll bar like every other item.
#[test]
fn room_in_when_the_button_is_there_should_be_what_all_items_leave() {
    // Act
    let rooms = [WIDTHS, BottomBarWidths { split_button: 0.0, ..WIDTHS }].map(|widths| widths.room_in(500.0));

    // Assert
    assert_eq!(rooms, [40.0, 70.0]);
}

/// Covers SPLIT-037: the items go one by one in the order of the spec, each as soon as the bar is too narrow for it.
#[test]
fn fitting_when_the_bar_gets_narrower_should_leave_out_one_item_after_the_other() {
    for (width, left_out) in [(460.0, 0), (459.0, 0), (350.0, 0), (349.0, 1), (260.0, 1), (259.0, 2), (200.0, 2), (199.0, 3), (130.0, 3), (129.0, 4), (0.0, 4)]
    {
        // Act
        let items = BottomBarItems::fitting(width, &WIDTHS);

        // Assert
        let expected: Vec<bool> = (0..IN_ORDER.len()).map(|index| index >= left_out).collect();
        assert_eq!(IN_ORDER.map(|item| items.contains(item)).to_vec(), expected, "width: {width}");
    }
}

/// Covers SPLIT-037: before the bar was drawn nothing is left out.
#[test]
fn contains_when_no_width_is_known_should_have_every_item() {
    // Act
    let contained = IN_ORDER.map(|item| BottomBarItems::default().contains(item));

    // Assert
    assert_eq!(contained, [true; 4]);
}
