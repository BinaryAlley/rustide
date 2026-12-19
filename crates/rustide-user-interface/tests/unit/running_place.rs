//! Unit tests for [`RunningPlace`]: what moves and what stays when groups come, change and go (MAINWIN-047).

use gpui::{Pixels, px};

use crate::running_place::{RunningPlace, RunningRoom};

/// Returns the room in a window of 1,600 px whose items at the right are `right_width` wide.
fn room(right_width: f32) -> RunningRoom {
    RunningRoom { window_width: px(1_600.0), right_width: px(right_width), first_gap: px(88.0), smallest_gap: px(8.0) }
}

/// Returns the distances of the groups `ids` in `place`.
fn distances<const COUNT: usize>(place: &RunningPlace, ids: [&str; COUNT]) -> [Option<Pixels>; COUNT] {
    ids.map(|id| place.distance(id))
}

#[test]
fn arranged_when_two_groups_appear_at_once_should_keep_the_order_they_are_given_in() {
    // Arrange
    let groups = [("search", px(60.0)), ("build", px(150.0))];

    // Act
    let place = RunningPlace::default().arranged(&groups, room(100.0));

    // Assert
    assert_eq!(distances(&place, ["search", "build", "other"]), [Some(px(338.0)), Some(px(188.0)), None]);
    assert_eq!([place.position("search"), place.position("build"), place.position("other")], [Some(0), Some(1), None]);
}

#[test]
fn arranged_when_the_items_at_the_right_need_the_room_should_move_both_groups_and_keep_them_there() {
    // Arrange
    let groups = [("search", px(60.0)), ("build", px(150.0))];
    let at_first = RunningPlace::default().arranged(&groups, room(100.0));

    // Act
    let pushed = at_first.arranged(&groups, room(200.0));
    let after = pushed.arranged(&groups, room(100.0));

    // Assert
    assert_eq!(distances(&pushed, ["search", "build"]), [Some(px(358.0)), Some(px(208.0))]);
    assert_eq!(after, pushed, "they do not come back");
}

#[test]
fn arranged_when_there_is_a_hole_at_the_right_should_fill_it_before_a_group_moves() {
    // Arrange
    let both = RunningPlace::default().arranged(&[("search", px(60.0)), ("build", px(150.0))], room(100.0));

    // Act
    let search_alone = both.arranged(&[("search", px(60.0))], room(300.0));
    let search_pushed = search_alone.arranged(&[("search", px(60.0))], room(400.0));

    // Assert
    assert_eq!(distances(&search_alone, ["search", "build"]), [Some(px(338.0)), None]);
    assert_eq!(search_pushed.distance("search"), Some(px(408.0)));
}

/// What has no room for a while is still running, so it comes back to its place.
#[test]
fn arranged_when_a_group_has_no_room_for_a_while_should_hold_its_place() {
    // Arrange
    let at_first = RunningPlace::default().arranged(&[("build", px(150.0))], room(100.0));

    // Act
    let left_out = at_first.arranged(&[("build", px(0.0))], room(100.0));
    let back = left_out.arranged(&[("build", px(150.0))], room(120.0));
    let never_shown = RunningPlace::default().arranged(&[("build", px(0.0))], room(100.0));

    // Assert
    assert_eq!(back, at_first);
    assert_eq!((never_shown.distance("build"), never_shown.position("build")), (None, Some(0)));
}

#[test]
fn arranged_when_the_window_gets_another_width_should_set_every_place_anew() {
    // Arrange
    let groups = [("build", px(150.0))];
    let pushed = RunningPlace::default().arranged(&groups, room(100.0)).arranged(&groups, room(300.0));

    // Act
    let place = pushed.arranged(&groups, RunningRoom { window_width: px(1_000.0), first_gap: px(8.0), ..room(100.0) });

    // Assert
    assert_eq!((pushed.distance("build"), place.distance("build")), (Some(px(308.0)), Some(px(108.0))));
}
