//! Unit tests for [`TabDrag`].

use std::path::PathBuf;

use gpui::{Bounds, Pixels, Point, point, px, size};

use crate::tab_drag::{OtherTab, ShownTabs, TabDrag, TabDragStep};

/// How far the pointer may be above or below the press.
const STRIP_HEIGHT: f32 = 22.0;

/// Returns the bounds of a 100 px wide, 22 px tall tab whose left edge is at `left` and top at `top`.
fn tab_at(left: f32, top: f32) -> Bounds<Pixels> {
    tab_of_width(100.0, left, top)
}

/// Returns the bounds of a 22 px tall tab of the width `width` whose left edge is at `left` and top at `top`.
fn tab_of_width(width: f32, left: f32, top: f32) -> Bounds<Pixels> {
    Bounds { origin: point(px(left), px(top)), size: size(px(width), px(STRIP_HEIGHT)) }
}

/// Returns the strip that shows the dragged tab at `dragged` and the others at `others`, each with its place among them.
fn strip(dragged: Bounds<Pixels>, others: &[(usize, Bounds<Pixels>)]) -> ShownTabs {
    ShownTabs { dragged: Some(dragged), others: others.iter().map(|(index, bounds)| OtherTab { index: *index, bounds: *bounds }).collect() }
}

/// Returns the point `x`, `y` in pixels.
fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

#[test]
fn follow_when_the_pointer_has_barely_moved_should_not_start_a_drag() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), at(99.0, 10.0), 0, 0..=1);

    // Act
    let step = drag.follow(at(101.0, 10.0), STRIP_HEIGHT, &strip(tab_at(0.0, 0.0), &[(0, tab_at(101.0, 0.0))]));

    // Assert
    assert_eq!(step, TabDragStep::Continues);
    assert_eq!(drag.target(), None);
    assert_eq!(drag.landing(), None);
}

/// Covers DOCWELL-025: the tab changes places with the tab the pointer comes onto, at its edge and not only in its middle.
#[test]
fn follow_when_the_pointer_comes_onto_another_tab_should_take_its_place() {
    // Arrange: b.txt is the second of four tabs.
    let shown = strip(tab_at(104.0, 0.0), &[(0, tab_at(0.0, 0.0)), (1, tab_at(208.0, 0.0)), (2, tab_at(312.0, 0.0))]);
    let cases = [
        ("the right part of its own place", 203.0, 1),
        ("the left part of its own place", 105.0, 1),
        ("the gap to the next tab", 206.0, 1),
        ("the left edge of the next tab", 209.0, 2),
        ("the right edge of the next tab", 307.0, 2),
        ("the tab after that, in one movement", 313.0, 3),
        ("the free space after the last tab", 900.0, 3),
        ("the right edge of the tab before it", 99.0, 0),
        ("the left edge of the tab before it", 1.0, 0),
    ];

    for (case, x, expected) in cases {
        let mut drag = TabDrag::new(PathBuf::from("b.txt"), at(150.0, 10.0), 1, 0..=3);

        // Act
        let step = drag.follow(at(x, 12.0), STRIP_HEIGHT, &shown);

        // Assert
        assert_eq!(step, TabDragStep::Continues, "case: {case}");
        assert_eq!(drag.target(), Some(expected), "case: {case}");
        assert_eq!(drag.landing(), (expected != 1).then_some(expected), "case: {case}");
    }
}

/// Covers DOCWELL-025: a wide tab is still under the pointer once a narrow one has changed places with it, and they do not change to and fro.
#[test]
fn follow_when_the_pointer_is_still_on_a_wide_tab_should_change_back_only_outside_its_first_place() {
    // Arrange: a narrow tab is dragged to the right onto a wide one, or to the left.
    let to_the_right = (
        TabDrag::new(PathBuf::from("a.txt"), at(20.0, 10.0), 0, 0..=1),
        strip(tab_of_width(40.0, 0.0, 0.0), &[(0, tab_of_width(200.0, 44.0, 0.0))]),
        strip(tab_of_width(40.0, 204.0, 0.0), &[(0, tab_of_width(200.0, 0.0, 0.0))]),
        [46.0, 47.0, 46.0, 45.0, 42.0],
        [1, 1, 1, 1, 0],
    );
    let to_the_left = (
        TabDrag::new(PathBuf::from("b.txt"), at(220.0, 10.0), 1, 0..=1),
        strip(tab_of_width(40.0, 204.0, 0.0), &[(0, tab_of_width(200.0, 0.0, 0.0))]),
        strip(tab_of_width(40.0, 0.0, 0.0), &[(0, tab_of_width(200.0, 44.0, 0.0))]),
        [198.0, 197.0, 198.0, 199.0, 202.0],
        [0, 0, 0, 0, 1],
    );

    for (mut drag, before, after, moves, expected) in [to_the_right, to_the_left] {
        // Act
        let mut targets = Vec::new();
        for (index, x) in moves.into_iter().enumerate() {
            drag.follow(at(x, 10.0), STRIP_HEIGHT, if index == 0 { &before } else { &after });
            targets.push(drag.target());
        }

        // Assert
        assert_eq!(targets, expected.map(Some), "{drag:?}");
    }
}

/// Covers DOCWELL-025: a wide tab that has changed places with a narrow one is under the pointer, so nothing moves until the pointer is on the narrow one
/// again.
#[test]
fn follow_when_a_wide_tab_was_dragged_should_stay_while_the_pointer_is_on_its_new_place() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), at(100.0, 10.0), 0, 0..=1);
    drag.follow(at(205.0, 10.0), STRIP_HEIGHT, &strip(tab_of_width(200.0, 0.0, 0.0), &[(0, tab_of_width(40.0, 204.0, 0.0))]));
    let changed = strip(tab_of_width(200.0, 44.0, 0.0), &[(0, tab_of_width(40.0, 0.0, 0.0))]);

    // Act
    drag.follow(at(60.0, 10.0), STRIP_HEIGHT, &changed);
    let on_its_new_place = drag.target();
    drag.follow(at(39.0, 10.0), STRIP_HEIGHT, &changed);

    // Assert
    assert_eq!((on_its_new_place, drag.target()), (Some(1), Some(0)));
}

#[test]
fn follow_when_there_are_several_rows_should_look_in_the_row_of_the_pointer() {
    // Arrange: the dragged tab stands alone in the third row.
    let others = [(0, tab_at(0.0, 0.0)), (1, tab_at(104.0, 0.0)), (2, tab_at(0.0, 22.0)), (3, tab_at(104.0, 22.0))];
    let shown = strip(tab_at(0.0, 44.0), &others);
    let cases = [
        ("its own place, below a tab of the row above", 60.0, 50.0, 4),
        ("below the rows", 60.0, 68.0, 4),
        ("second row, start", 10.0, 30.0, 2),
        ("second row, after its last tab", 300.0, 30.0, 4),
        ("first row, end", 110.0, 27.0 - STRIP_HEIGHT, 1),
        ("above the rows", 60.0, -3.0, 0),
    ];

    for (case, x, y, expected) in cases {
        let mut drag = TabDrag::new(PathBuf::from("e.txt"), at(30.0, y), 4, 0..=4);

        // Act
        drag.follow(at(x, y), STRIP_HEIGHT, &shown);

        // Assert
        assert_eq!(drag.target(), Some(expected), "case: {case}");
    }
}

/// Covers DOCWELL-025: an unpinned tab stops after the pinned ones, and a pinned tab stays among them.
#[test]
fn follow_when_the_place_is_outside_the_allowed_ones_should_stop_at_the_boundary() {
    // Arrange: the first two of four tabs are pinned.
    let places = [tab_at(0.0, 0.0), tab_at(104.0, 0.0), tab_at(208.0, 0.0), tab_at(312.0, 0.0)];
    let without = |own: usize| -> Vec<(usize, Bounds<Pixels>)> {
        places.into_iter().enumerate().filter(|(index, _)| *index != own).map(|(_, place)| place).enumerate().collect()
    };
    let cases = [("the last unpinned tab, onto the first", 3, 2..=3, 5.0, 2), ("the first pinned tab, onto the last", 0, 0..=1, 320.0, 1)];

    for (case, own, allowed, x, expected) in cases {
        let mut drag = TabDrag::new(PathBuf::from("d.txt"), places[own].center(), own, allowed);

        // Act
        drag.follow(at(x, 10.0), STRIP_HEIGHT, &strip(places[own], &without(own)));

        // Assert
        assert_eq!(drag.landing(), Some(expected), "case: {case}");
    }
}

#[test]
fn follow_when_the_pointer_leaves_the_strip_vertically_should_end_the_drag_along_it() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), at(50.0, 10.0), 0, 0..=1);

    // Act
    let step = drag.follow(at(60.0, 60.0), STRIP_HEIGHT, &strip(tab_at(0.0, 0.0), &[(0, tab_at(104.0, 0.0))]));

    // Assert
    assert_eq!(step, TabDragStep::LeftTheStrip);
}

/// Covers DOCWELL-025 with DOCWELL-027: pinned tabs that do not fit in their own row still come before an unpinned tab.
#[test]
fn follow_when_tabs_are_hidden_should_count_them_in_the_place() {
    // Arrange: two pinned tabs of four are drawn, and under them the dragged tab and one other of three unpinned ones.
    let others = [(0, tab_at(0.0, 0.0)), (1, tab_at(104.0, 0.0)), (4, tab_at(104.0, 22.0))];
    let mut drag = TabDrag::new(PathBuf::from("e.txt"), at(50.0, 30.0), 4, 4..=6);

    // Act
    drag.follow(at(110.0, 30.0), STRIP_HEIGHT, &strip(tab_at(0.0, 22.0), &others));

    // Assert
    assert_eq!(drag.landing(), Some(5), "after the four pinned tabs and the first unpinned one");
}

#[test]
fn follow_when_no_tab_is_drawn_should_keep_the_place() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("a.txt"), at(50.0, 10.0), 0, 0..=1);
    drag.follow(at(110.0, 10.0), STRIP_HEIGHT, &strip(tab_at(0.0, 0.0), &[(0, tab_at(104.0, 0.0))]));

    // Act
    drag.follow(at(5.0, 10.0), STRIP_HEIGHT, &ShownTabs::default());

    // Assert
    assert_eq!(drag.landing(), Some(1));
}

/// Covers DOCK-077: along a row only the place along it counts, and a tab that is put back can be dragged from its old place again.
#[test]
fn follow_along_when_the_tab_was_put_back_should_begin_anew() {
    // Arrange
    let shown = strip(tab_at(0.0, 100.0), &[(0, tab_at(104.0, 100.0)), (1, tab_at(208.0, 100.0))]);
    let mut drag = TabDrag::new("a", at(50.0, 110.0), 0, 0..=2);

    // Act
    drag.follow_along(at(220.0, 60.0), &shown);
    let far_above = drag.target();
    drag.put_back();
    let put_back = (drag.target(), drag.landing());
    drag.follow_along(at(110.0, 110.0), &shown);

    // Assert
    assert_eq!((far_above, put_back, drag.landing()), (Some(2), (None, None), Some(1)));
}

/// Covers DOCWELL-025 and DOCK-077: the dragged tab is drawn where it stands now, and the others keep their order.
#[test]
fn arrange_when_a_tab_is_dragged_should_put_it_where_it_stands() {
    // Arrange
    let shown = strip(tab_at(0.0, 0.0), &[(0, tab_at(104.0, 0.0)), (1, tab_at(208.0, 0.0))]);
    let mut drag = TabDrag::new("a", at(50.0, 10.0), 0, 0..=2);
    let (mut before, mut after, mut without) = (vec!["a", "b", "c"], vec!["a", "b", "c"], vec!["b", "c"]);
    drag.arrange(&mut before, |tab, item| tab == item);

    // Act
    drag.follow_along(at(220.0, 10.0), &shown);
    drag.arrange(&mut after, |tab, item| tab == item);
    drag.arrange(&mut without, |tab, item| tab == item);

    // Assert
    assert_eq!((before, after, without), (vec!["a", "b", "c"], vec!["b", "c", "a"], vec!["b", "c"]));
}

#[test]
fn landing_when_the_tab_is_dropped_where_it_was_should_be_none() {
    // Arrange
    let mut drag = TabDrag::new(PathBuf::from("b.txt"), at(150.0, 10.0), 1, 0..=2);
    drag.follow(at(160.0, 10.0), STRIP_HEIGHT, &strip(tab_at(104.0, 0.0), &[(0, tab_at(0.0, 0.0)), (1, tab_at(208.0, 0.0))]));

    // Act
    let landing = drag.landing();

    // Assert
    assert_eq!(drag.target(), Some(1));
    assert_eq!(landing, None);
}
