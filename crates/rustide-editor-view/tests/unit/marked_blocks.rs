//! Unit tests for [`MarkedBlock`].

use std::rc::Rc;

use rustide_editor::{DisplayMap, RowRooms};
use rustide_text::LineIndex;
use rustide_theme::{Theme, ThemeColor};

use super::{first_row_of, hatch_lines, part_in_view};
use crate::{BoxStrip, HatchSlant, MarkedBlock, TextInTabLook, editor_frame::FrameRectangle};

/// Returns a block of the lines from `start` to `end`, with `before` rows of the room above it that are not its own and `above` that are.
fn block(start: usize, end: usize, before: usize, above: usize) -> MarkedBlock {
    MarkedBlock {
        lines: LineIndex::new(start)..LineIndex::new(end),
        rows_before: before,
        rows_above: above,
        rows_below: 0,
        fill: None,
        text: None,
        words: Vec::new(),
        word_fill: ThemeColor::rgb(0, 0, 0),
        hatch: None,
        outline: None,
        check_box: None,
    }
}

/// The room in which lines are drawn in the tests.
const AREA: FrameRectangle = FrameRectangle { left: 10.0, top: 20.0, width: 100.0, height: 40.0 };

#[test]
fn first_row_of_when_there_is_room_above_should_begin_with_the_room_of_the_block() {
    // Arrange
    let rooms = RowRooms::new([(2, 3), (5, 4), (8, 2)].map(|(line, rows)| (LineIndex::new(line), rows)));
    let display = DisplayMap::new(8, []).with_rooms(rooms);

    // Act
    let of_lines = first_row_of(&display, 8, &block(5, 6, 0, 4));
    let behind_other_room = first_row_of(&display, 8, &block(5, 5, 1, 3));
    let at_the_end = first_row_of(&display, 8, &block(8, 8, 0, 2));

    // Assert
    assert_eq!(of_lines, 5 + 3, "MERGEEDITOR-026: its room begins where the line above ends");
    assert_eq!(behind_other_room, of_lines + 1);
    assert_eq!(at_the_end, 8 + 3 + 4);
    assert_eq!(first_row_of(&DisplayMap::new(3, []), 3, &block(0, 1, 0, 0)), 0);
}

#[test]
fn hatch_lines_when_called_should_run_as_the_slant_says() {
    // Act
    let [falling, rising, crossed] = [HatchSlant::Falling, HatchSlant::Rising, HatchSlant::Crossed].map(|slant| hatch_lines(AREA, slant, 10.0, 0.0));

    // Assert
    let falls = |((from_left, from_top), (to_left, to_top)): &((f32, f32), (f32, f32))| (to_left - from_left) * (to_top - from_top) > 0.0;
    assert!(!falling.is_empty() && falling.iter().all(falls), "MERGEEDITOR-026: {falling:?}");
    assert!(!rising.is_empty() && !rising.iter().any(falls), "MERGEEDITOR-026: {rising:?}");
    assert_eq!(crossed.len(), falling.len() + rising.len());
    let is_inside = |(left, top): (f32, f32)| (10.0..=110.0).contains(&left) && (20.0..=60.0).contains(&top);
    assert!(crossed.iter().all(|(from, to)| is_inside(*from) && is_inside(*to)), "{crossed:?}");
}

#[test]
fn part_in_view_when_a_room_is_higher_than_the_view_should_leave_only_what_is_seen() {
    // Arrange
    let high = FrameRectangle { top: -1.0e6, height: 2.0e6, ..AREA };

    // Act
    let seen = part_in_view(high, 500.0);

    // Assert
    assert_eq!(seen, Some(FrameRectangle { top: 0.0, height: 500.0, ..AREA }), "MERGEEDITOR-075");
    assert_eq!(part_in_view(AREA, 10.0), None);
}

#[test]
fn right_edge_width_when_boxes_are_there_should_take_the_place_of_the_scroll_bar() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let look = |box_strip, has_scroll_bar| TextInTabLook { blocks: Rc::new(|_, _| Vec::new()), box_strip, has_scroll_bar, has_zoom_box: false };
    let zoom = rustide_editor::ZoomLevel::NORMAL;

    // Act
    let at_edge = look(BoxStrip::AtRightEdge, true);

    // Assert
    assert_eq!(at_edge.right_edge_width(&metrics, zoom), metrics.merge_box_strip_width, "MERGEEDITOR-014");
    assert!(!at_edge.draws_scroll_bar());
    assert_eq!(look(BoxStrip::BesideNumbers, true).right_edge_width(&metrics, zoom), metrics.editor_scroll_bar_width);
    assert!(look(BoxStrip::None, false).right_edge_width(&metrics, zoom).get() <= 0.0, "MERGEEDITOR-011: no bar of its own");
}
