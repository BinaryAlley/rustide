//! Unit tests for [`TabDrag`].

use std::path::PathBuf;

use gpui::{Bounds, Pixels, point, px, size};

use crate::tab_drag::{TabDrag, TabDragStep};

/// Returns the bounds of a 100 px wide, 22 px tall tab whose left edge is at `left` and top at `top`.
fn tab_at(left: f32, top: f32) -> Bounds<Pixels> {
    Bounds { origin: point(px(left), px(top)), size: size(px(100.0), px(22.0)) }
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
