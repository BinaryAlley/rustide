//! Unit tests for the dock guide geometry.

use gpui::{Bounds, point, px, size};
use rustide_theme::Theme;

use crate::{
    DockSide, DockTarget, GroupId, GroupPosition,
    dock_guides::{cross_guides, drop_preview, edge_guides, guide_at},
};

/// The dock area the tests use.
fn area() -> Bounds<gpui::Pixels> {
    Bounds::new(point(px(0.0), px(50.0)), size(px(1000.0), px(600.0)))
}

#[test]
fn edge_guides_when_called_should_sit_inside_the_area_near_each_edge() {
    // Arrange
    let metrics = Theme::dark().metrics;

    // Act
    let guides = edge_guides(area(), &metrics);

    // Assert
    assert_eq!(guides.len(), 4);
    for guide in &guides {
        assert!(area().contains(&guide.bounds.origin) && area().contains(&guide.bounds.bottom_right()), "guide: {guide:?}");
    }
    let left = guides.iter().find(|guide| guide.target == DockTarget::MainWindowEdge(DockSide::Left)).map(|guide| guide.bounds);
    let right = guides.iter().find(|guide| guide.target == DockTarget::MainWindowEdge(DockSide::Right)).map(|guide| guide.bounds);
    assert!(left.zip(right).is_some_and(|(left, right)| left.left() < right.left() && left.top() == right.top()));
}

#[test]
fn cross_guides_when_called_should_center_nine_targets_over_the_pane() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let pane = Bounds::new(point(px(700.0), px(100.0)), size(px(300.0), px(500.0)));

    // Act
    let cross = cross_guides(GroupId(4), pane, &metrics);
    let center = guide_at(&cross.guides, pane.center());
    let outer_left = cross
        .guides
        .iter()
        .find(|guide| guide.target == DockTarget::Group { group: GroupId(4), position: GroupPosition::Outside(DockSide::Left) })
        .map(|guide| guide.bounds);
    let inner_left = cross
        .guides
        .iter()
        .find(|guide| guide.target == DockTarget::Group { group: GroupId(4), position: GroupPosition::Inside(DockSide::Left) })
        .map(|guide| guide.bounds);

    // Assert
    assert_eq!(cross.guides.len(), 9);
    assert_eq!(cross.plate.center(), pane.center());
    assert_eq!(center.map(|guide| guide.target), Some(DockTarget::Group { group: GroupId(4), position: GroupPosition::Center }));
    assert!(outer_left.zip(inner_left).is_some_and(|(outer, inner)| outer.right() < inner.left()));
    assert!(cross.guides.iter().all(|guide| cross.plate.contains(&guide.bounds.origin)));
    assert_eq!(guide_at(&cross.guides, point(px(0.0), px(0.0))), None);
}

#[test]
fn drop_preview_when_targets_differ_should_cover_the_area_the_window_would_take() {
    // Arrange
    let pane = Bounds::new(point(px(700.0), px(100.0)), size(px(300.0), px(500.0)));
    let group = GroupId(1);
    let cases = [
        (DockTarget::MainWindowEdge(DockSide::Right), Bounds::new(point(px(750.0), px(50.0)), size(px(250.0), px(600.0)))),
        (DockTarget::MainWindowEdge(DockSide::Top), Bounds::new(point(px(0.0), px(50.0)), size(px(1000.0), px(150.0)))),
        (DockTarget::Group { group, position: GroupPosition::Center }, pane),
        (DockTarget::Group { group, position: GroupPosition::Inside(DockSide::Bottom) }, Bounds::new(point(px(700.0), px(350.0)), size(px(300.0), px(250.0)))),
        (DockTarget::Group { group, position: GroupPosition::Outside(DockSide::Left) }, Bounds::new(point(px(0.0), px(50.0)), size(px(500.0), px(600.0)))),
    ];

    for (target, expected) in cases {
        // Act
        let preview = drop_preview(target, area(), pane, area(), 0.25);

        // Assert
        assert_eq!(preview, expected, "case: {target}");
    }
}
