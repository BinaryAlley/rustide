//! Unit tests for [`TabDrag`] and [`drop_index`].

use std::path::PathBuf;

use gpui::{Bounds, Pixels, point, px, size};

use crate::tab_drag::{TabDrag, TabDragStep, drop_index, other_tab_bounds};

/// Returns the bounds of a 100 px wide, 22 px tall tab whose left edge is at `left` and top at `top`.
fn tab_at(left: f32, top: f32) -> Bounds<Pixels> {
    Bounds { origin: point(px(left), px(top)), size: size(px(100.0), px(22.0)) }
}

#[test]
fn drop_index_when_there_are_no_other_tabs_should_return_zero() {
    // Act
    let index = drop_index(&[], point(px(50.0), px(10.0)));

    // Assert
    assert_eq!(index, 0);
}

#[test]
fn drop_index_when_the_pointer_is_in_one_row_should_count_the_tabs_left_of_it() {
    // Arrange
    let others = [tab_at(0.0, 0.0), tab_at(104.0, 0.0), tab_at(208.0, 0.0)];
    let cases = [("left of everything", 10.0, 0), ("past the first middle", 60.0, 1), ("between the second and third", 200.0, 2), ("past the end", 900.0, 3)];

    for (case, x, expected) in cases {
        // Act
        let index = drop_index(&others, point(px(x), px(10.0)));

        // Assert
        assert_eq!(index, expected, "case: {case}");
    }
}

#[test]
fn drop_index_when_there_are_several_rows_should_count_the_rows_above_the_pointer() {
    // Arrange
    let others = [tab_at(0.0, 0.0), tab_at(104.0, 0.0), tab_at(0.0, 22.0), tab_at(104.0, 22.0)];
    let cases =
        [("second row, start", 10.0, 30.0, 2), ("second row, end", 300.0, 30.0, 4), ("below the rows", 60.0, 90.0, 3), ("above the rows", 60.0, -9.0, 1)];

    for (case, x, y, expected) in cases {
        // Act
        let index = drop_index(&others, point(px(x), px(y)));

        // Assert
        assert_eq!(index, expected, "case: {case}");
    }
}

#[test]
fn follow_when_the_pointer_has_barely_moved_should_not_start_a_drag() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), point(px(50.0), px(10.0)), 0, vec![tab_at(104.0, 0.0)], 0..=1);

    // Act
    let step = drag.follow(point(px(52.0), px(10.0)), 22.0);

    // Assert
    assert_eq!(step, TabDragStep::Continues);
    assert_eq!(drag.target(), None);
    assert_eq!(drag.landing(), None);
}

#[test]
fn follow_when_the_pointer_passes_a_tab_should_land_after_it() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), point(px(50.0), px(10.0)), 0, vec![tab_at(104.0, 0.0), tab_at(208.0, 0.0)], 0..=2);

    // Act
    let step = drag.follow(point(px(170.0), px(12.0)), 22.0);

    // Assert
    assert_eq!(step, TabDragStep::Continues);
    assert_eq!(drag.landing(), Some(1), "DOCWELL-025");
}

#[test]
fn follow_when_the_place_is_outside_the_allowed_ones_should_stop_at_the_boundary() {
    // Arrange
    let others = vec![tab_at(0.0, 0.0), tab_at(104.0, 0.0), tab_at(208.0, 0.0)];
    let mut drag = TabDrag::new(PathBuf::from("c.txt"), point(px(330.0), px(10.0)), 3, others, 2..=3);

    // Act
    drag.follow(point(px(5.0), px(10.0)), 22.0);

    // Assert
    assert_eq!(drag.landing(), Some(2), "DOCWELL-025: an unpinned tab stops after the pinned ones");
}

#[test]
fn follow_when_the_pointer_leaves_the_strip_vertically_should_end_the_drag_along_it() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), point(px(50.0), px(10.0)), 0, vec![tab_at(104.0, 0.0)], 0..=1);

    // Act
    let step = drag.follow(point(px(60.0), px(60.0)), 22.0);

    // Assert
    assert_eq!(step, TabDragStep::LeftTheStrip);
}

#[test]
fn landing_when_the_tab_is_dropped_where_it_was_should_be_none() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("b.txt"), point(px(150.0), px(10.0)), 1, vec![tab_at(0.0, 0.0), tab_at(208.0, 0.0)], 0..=2);
    drag.follow(point(px(160.0), px(10.0)), 22.0);

    // Act
    let landing = drag.landing();

    // Assert
    assert_eq!(drag.target(), Some(1));
    assert_eq!(landing, None);
}

/// Covers DOCWELL-025 with DOCWELL-027: pinned tabs that do not fit in their own row still come before an unpinned tab.
#[test]
fn other_tab_bounds_when_pinned_tabs_are_hidden_should_count_them_before_the_unpinned_ones_only() {
    // Arrange: two pinned tabs of four are drawn, and under them two unpinned ones of three.
    let pinned = [Some(tab_at(0.0, 0.0)), Some(tab_at(104.0, 0.0)), None, None];
    let unpinned = [Some(tab_at(0.0, 22.0)), Some(tab_at(104.0, 22.0)), None];
    let others = pinned.map(|drawn_at| (true, drawn_at)).into_iter().chain(unpinned.map(|drawn_at| (false, drawn_at)));

    // Act
    let around_unpinned = other_tab_bounds(others.clone(), false);
    let around_pinned = other_tab_bounds(others, true);

    // Assert
    assert_eq!(drop_index(&around_unpinned, point(px(80.0), px(30.0))), 5, "after the four pinned tabs and the first unpinned one");
    assert_eq!(drop_index(&around_unpinned, point(px(10.0), px(30.0))), 4, "before the first unpinned tab");
    assert_eq!(drop_index(&around_pinned, point(px(400.0), px(10.0))), 2, "after the pinned tabs that are drawn, so that the tab stays in view");
}

#[test]
fn other_tab_bounds_when_no_tab_is_drawn_should_be_empty() {
    // Act
    let bounds = other_tab_bounds([(true, None), (false, None)].into_iter(), false);

    // Assert
    assert_eq!(bounds, Vec::new());
}
