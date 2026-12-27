//! Unit tests for [`ComparisonOverview`]: where its marks, its frame and the lines that are clicked are.

use std::sync::atomic::AtomicBool;

use gpui::{Bounds, point, px, size};
use rustide_text::{ComparedSide, LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};
use rustide_theme::Theme;

use crate::comparison_overview::{ComparisonOverview, FrameCorner, OverviewColumns, frame_outline, frame_part, line_at, overview_marks};

/// The height of the columns in these tests.
const HEIGHT: f32 = 300.0;

/// The least height of a mark in these tests.
const LEAST: f32 = 3.0;

/// Returns the comparison of `left` and `right`.
fn compared(left: &str, right: &str) -> TextComparison {
    let [left, right] = [left, right].map(|text| TextSnapshot::new(text, TextVersion::new(1)));
    TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Ignored, &AtomicBool::new(false)).expect("nobody stops the comparison")
}

/// Returns the columns of a margin that is `HEIGHT` high between its insets.
fn columns() -> OverviewColumns {
    let metrics = Theme::dark().metrics;
    let height = px(2.0_f32.mul_add(metrics.comparison_overview_column_inset.get(), HEIGHT));
    let margin = Bounds::new(point(px(500.0), px(40.0)), size(px(metrics.comparison_overview_width.get()), height));
    OverviewColumns::new(margin, margin.bottom(), &metrics)
}

#[test]
fn overview_marks_when_a_line_has_no_partner_should_mark_it_on_its_side_only() {
    // Arrange
    let equal = "equal\n".repeat(10);
    let comparison = compared(&format!("{equal}gone\n{equal}"), &format!("{equal}{equal}new\n"));

    // Act
    let [left, right] = [ComparedSide::Left, ComparedSide::Right].map(|side| overview_marks(&comparison, side, HEIGHT, LEAST));

    // Assert
    assert!(matches!(left.as_slice(), [mark] if mark.start > HEIGHT * 0.4 && mark.end < HEIGHT * 0.6), "line 11 of 22: {left:?}");
    assert!(matches!(right.as_slice(), [mark] if mark.start > HEIGHT * 0.9 && mark.end < HEIGHT), "line 21 of 22: {right:?}");
}

#[test]
fn overview_marks_when_there_are_very_many_differences_should_have_at_most_one_for_each_pixel() {
    // Arrange
    let lines = |word: &str| (0..10_000).map(|number| format!("equal {number}\n{word} {number}\n")).collect::<Vec<_>>().concat();
    let comparison = compared(&lines("old"), &lines("new"));

    // Act
    let marks = overview_marks(&comparison, ComparedSide::Left, HEIGHT, LEAST);

    // Assert
    assert!(comparison.difference_count() > 9_000);
    assert!(!marks.is_empty() && marks.len() <= 300, "{} marks", marks.len());
    assert!(marks.windows(2).all(|pair| pair[0].end <= pair[1].start), "none overlaps");
    assert!(marks.iter().all(|mark| mark.start >= 0.0 && mark.end <= HEIGHT));
}

#[test]
fn overview_marks_when_the_text_is_long_should_be_high_enough_to_be_seen_and_inside() {
    // Arrange
    let equal = "equal\n".repeat(5_000);
    let comparison = compared(&format!("first\n{equal}last"), &equal);

    for height in [HEIGHT, 2.0, 0.0] {
        // Act
        let marks = overview_marks(&comparison, ComparedSide::Left, height, LEAST);

        // Assert
        assert!(marks.iter().all(|mark| mark.start >= 0.0 && mark.end <= height && mark.start <= mark.end), "{height}: {marks:?}");
        assert!(height < LEAST || marks.iter().all(|mark| mark.end - mark.start >= LEAST), "{height}: {marks:?}");
    }
}

#[test]
fn line_at_when_the_place_is_outside_should_be_the_first_or_the_last_line() {
    // Act
    let lines = [-50.0, 0.0, HEIGHT / 2.0, HEIGHT, HEIGHT + 50.0].map(|distance| line_at(distance, 100, HEIGHT).get());

    // Assert
    assert_eq!(lines, [0, 0, 50, 99, 99]);
    assert_eq!([line_at(10.0, 1, HEIGHT), line_at(10.0, 100, 0.0)], [LineIndex::new(0), LineIndex::new(99)], "one line, and no room");
}

#[test]
fn frame_part_when_few_lines_are_in_view_should_be_high_enough_and_inside() {
    // Arrange
    let lines = |start: usize, end: usize| LineIndex::new(start)..LineIndex::new(end);

    // Act
    let parts = [lines(0, 40), lines(50_000, 50_040), lines(99_999, 100_000)].map(|view| frame_part(&view, 100_000, HEIGHT, 8.0));
    let whole = frame_part(&lines(0, 7), 7, HEIGHT, 8.0);

    // Assert
    for part in &parts {
        assert!((part.end - part.start - 8.0).abs() < 0.01 && part.start >= 0.0 && part.end <= HEIGHT, "{part:?}");
    }
    assert!(parts.windows(2).all(|pair| pair[0].start < pair[1].start), "{parts:?}");
    assert_eq!(whole, 0.0..HEIGHT);
}

#[test]
fn side_at_when_the_margin_is_halved_should_be_the_text_of_that_half() {
    // Arrange
    let columns = columns();
    let OverviewColumns([left, right]) = columns;

    // Act
    let sides = [left.left() - px(8.0), left.right() + px(1.0), right.left() - px(1.0), right.right() + px(8.0)].map(|x| columns.side_at(x));

    // Assert
    assert_eq!(sides, [ComparedSide::Left, ComparedSide::Left, ComparedSide::Right, ComparedSide::Right]);
    assert!(left.right() < right.left() && (columns.height() - HEIGHT).abs() < 0.01);
}

#[test]
fn frame_outline_when_the_sides_show_different_lines_should_have_steps_between_the_columns() {
    // Arrange
    let columns = columns();
    let OverviewColumns([left, right]) = columns;

    // Act
    let outline = frame_outline(columns, &(10.0..100.0, 30.0..150.0), &Theme::dark().metrics);

    // Assert
    let place_of = |corner: FrameCorner| outline.iter().find(|(_, kind)| *kind == Some(corner)).map(|(place, _)| *place).expect("the frame has four corners");
    let [top_left, top_right, bottom_right, bottom_left] =
        [FrameCorner::TopLeft, FrameCorner::TopRight, FrameCorner::BottomRight, FrameCorner::BottomLeft].map(place_of);
    assert!(top_left.x < left.left() && top_right.x > right.right(), "it is around both columns");
    assert!(top_left.y < top_right.y && bottom_left.y < bottom_right.y);
    let steps: Vec<_> = outline.iter().filter(|(_, kind)| kind.is_none()).map(|(place, _)| place.x).collect();
    assert_eq!(steps, [left.right(), right.left(), right.left(), left.right()]);
}

#[test]
fn width_when_the_margin_was_not_drawn_should_be_nothing() {
    // Act
    let width = ComparisonOverview::default().width();

    // Assert
    assert!(width.abs() < f32::EPSILON);
}
