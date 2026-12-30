//! Unit tests for [`ToolWindowTabDrag`].

use gpui::{Bounds, Pixels, point, px, size};

use crate::{
    DockTarget, GroupId, ToolWindowId,
    tab_drag::TabDrag,
    tool_window_tab_drag::{ToolWindowTabDrag, distance_from_row},
};

/// The first tool window, with a narrow tab.
const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// The second tool window, with a wide tab.
const CHANGES: ToolWindowId = ToolWindowId::new("changes");

/// The group of the two.
const GROUP: GroupId = GroupId(7);

/// Returns the bounds of something as high as a row of tabs, which begins 100 pixels below the top.
fn in_row(left: f32, width: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(left), px(100.0)), size(px(width), px(20.0)))
}

/// Returns the tab of the explorer, pressed in its middle, and the two tabs as they are drawn then.
fn pressed_tab() -> (ToolWindowTabDrag, Vec<(ToolWindowId, Bounds<Pixels>)>) {
    let drag = TabDrag::new(EXPLORER, point(px(20.0), px(110.0)), 0, 0..=1);
    let tab = ToolWindowTabDrag { group: GROUP, tabs: vec![EXPLORER, CHANGES], switch_count: 0, drag, is_away: false };
    (tab, vec![(EXPLORER, in_row(0.0, 40.0)), (CHANGES, in_row(40.0, 100.0))])
}

/// Covers DOCK-063: the distance counts the same beside the row as above and below it.
#[test]
fn distance_from_row_when_the_pointer_is_around_the_row_should_be_that_from_its_nearest_edge() {
    // Arrange
    let row = in_row(10.0, 200.0);
    let cases =
        [("on it", 50.0, 110.0, 0.0), ("above", 50.0, 85.0, 15.0), ("below", 50.0, 127.0, 7.0), ("left", 4.0, 110.0, 6.0), ("right", 240.0, 90.0, 30.0)];

    for (case, x, y, expected) in cases {
        // Act
        let distance = distance_from_row(row, point(px(x), px(y)));

        // Assert
        assert!((distance - expected).abs() < 0.01, "{case}: {distance}");
    }
}

/// Covers DOCK-077: the order changes on another tab, the row is drawn anew only then, and the state has the place.
#[test]
fn follow_when_the_pointer_comes_onto_another_tab_should_have_the_row_drawn_anew() {
    // Arrange
    let (mut tab, mut drawn) = pressed_tab();
    let before = tab.shown();

    // Act
    let is_changed_at_the_press = tab.follow(point(px(21.0), px(110.0)), &mut drawn);
    let is_changed_on_the_other = tab.follow(point(px(60.0), px(110.0)), &mut drawn);
    let left = drawn.len();
    let is_changed_before_the_next_frame = tab.follow(point(px(61.0), px(110.0)), &mut drawn);

    // Assert
    assert_eq!((before, is_changed_at_the_press), (None, false), "a click is no drag");
    assert_eq!((is_changed_on_the_other, left, is_changed_before_the_next_frame), (true, 0, false));
    let shown = tab.shown().expect("the tab is dragged");
    assert_eq!((shown.windows, shown.target, shown.preview), (vec![EXPLORER], Some(DockTarget::Tab { group: GROUP, place: 1 }), None));
}

/// Covers DOCK-077 with DOCK-063: up to 20 px from the row the tab is moved along it. Once it was pulled farther away, it is back at its place, and only the
/// row itself counts, until the pointer has been there.
#[test]
fn is_along_when_the_tab_was_pulled_away_should_ask_for_the_row_itself() {
    // Arrange
    let (mut tab, mut drawn) = pressed_tab();
    let row = in_row(0.0, 400.0);
    let (on, near, far) = (point(px(60.0), px(110.0)), point(px(60.0), px(85.0)), point(px(60.0), px(79.0)));
    tab.follow(on, &mut drawn.clone());
    let places = |dragged: &ToolWindowTabDrag| [on, near, far].map(|position| dragged.is_along(row, position, 20.0));
    let at_first = places(&tab);

    // Act
    let is_changed = tab.pull_away(&mut drawn);
    let (away, shown_away) = (places(&tab), tab.shown());
    tab.follow(on, &mut pressed_tab().1);

    // Assert
    assert_eq!((is_changed, shown_away), (true, None), "the tab is not back at its place");
    assert_eq!([at_first, away, places(&tab)], [[true, true, false], [true, false, false], [true, true, false]]);
}

#[test]
fn within_when_asked_for_a_group_should_return_the_drag_for_that_of_the_tab_only() {
    // Arrange
    let (tab, _drawn) = pressed_tab();

    // Act
    let drags = [tab.within(GROUP), tab.within(GroupId(8))];

    // Assert
    assert_eq!(drags.map(|drag| drag.map(|found| *found.item())), [Some(EXPLORER), None]);
}
