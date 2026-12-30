//! Unit tests for the dock guide geometry.

use gpui::{Bounds, Pixels, Point, point, px, size};
use rustide_theme::Theme;

use crate::{
    DockSide, DockTarget, GroupId, GroupPosition, PageWithTab,
    dock_guides::{
        DockGuide, DockGuides, DockPane, cross_guides, document_cross, drop_preview, edge_guides, guide_at, place_among_tabs, plate_outline, target_glyph,
        tool_window_with_tab,
    },
};

/// The four sides.
const SIDES: [DockSide; 4] = [DockSide::Left, DockSide::Top, DockSide::Right, DockSide::Bottom];

/// The dock area the tests use.
fn area() -> Bounds<Pixels> {
    Bounds::new(point(px(0.0), px(50.0)), size(px(1000.0), px(600.0)))
}

#[test]
fn edge_guides_when_called_should_sit_inside_the_area_near_each_edge() {
    // Arrange
    let metrics = Theme::dark().metrics;

    // Act
    let guides: Vec<DockGuide> = edge_guides(area(), &metrics).into_iter().map(|edge| edge.guide).collect();

    // Assert
    assert_eq!(guides.len(), 4);
    for guide in &guides {
        assert!(area().contains(&guide.bounds.origin) && area().contains(&guide.bounds.bottom_right()), "guide: {guide:?}");
    }
    let left = guides.iter().find(|guide| guide.target == DockTarget::MainWindowEdge(DockSide::Left)).map(|guide| guide.bounds);
    let right = guides.iter().find(|guide| guide.target == DockTarget::MainWindowEdge(DockSide::Right)).map(|guide| guide.bounds);
    assert!(left.zip(right).is_some_and(|(left, right)| left.left() < right.left() && left.top() == right.top()));
}

/// Covers DOCWELL-071: a dragged document has the center and the four inner targets, all on a plate that is smaller than that for tool windows and has the same
/// middle.
#[test]
fn document_cross_when_called_should_have_five_targets_on_a_smaller_plate() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let whole = cross_guides(DockPane::Documents, area(), &metrics);

    // Act
    let cross = document_cross(area(), &metrics);

    // Assert
    let inner = SIDES.map(GroupPosition::Inside).into_iter().chain([GroupPosition::Center]).map(DockTarget::Documents);
    assert_eq!(cross.guides.len(), 5);
    for target in inner {
        let guide = cross.guides.iter().find(|guide| guide.target == target).copied();
        assert!(guide.is_some_and(|found| cross.plate.contains(&found.bounds.origin) && cross.plate.contains(&found.bounds.bottom_right())), "{target}");
    }
    assert!(cross.plate.size.width < whole.plate.size.width);
    assert_eq!(cross.plate.center(), whole.plate.center());
}

#[test]
fn cross_guides_when_called_should_center_nine_targets_over_the_pane() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let pane = Bounds::new(point(px(700.0), px(100.0)), size(px(300.0), px(500.0)));

    // Act
    let cross = cross_guides(DockPane::Group(GroupId(4)), pane, &metrics);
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

/// Returns how far `inner` is from the `side` of `outer`.
fn distance(inner: Bounds<Pixels>, outer: Bounds<Pixels>, side: DockSide) -> Pixels {
    match side {
        DockSide::Left => inner.left() - outer.left(),
        DockSide::Top => inner.top() - outer.top(),
        DockSide::Right => outer.right() - inner.right(),
        DockSide::Bottom => outer.bottom() - inner.bottom(),
    }
}

/// Returns the side opposite `side`.
const fn opposite(side: DockSide) -> DockSide {
    match side {
        DockSide::Left => DockSide::Right,
        DockSide::Top => DockSide::Bottom,
        DockSide::Right => DockSide::Left,
        DockSide::Bottom => DockSide::Top,
    }
}

/// Returns whether `inner` is inside `outer`, and has a size.
fn is_inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.size.width > px(0.0) && inner.size.height > px(0.0) && SIDES.iter().all(|side| distance(inner, outer, *side) >= px(0.0))
}

/// Covers DOCK-015 as corrected: the plate is as far inside the area as it reaches beyond its target, and the target is in its middle.
#[test]
fn edge_guides_when_called_should_put_each_target_on_a_plate_close_to_its_edge() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let margin = px(metrics.dock_plate_margin.get());

    // Act
    let guides = edge_guides(area(), &metrics);

    // Assert
    let sides: Vec<DockTarget> = guides.iter().map(|edge| edge.guide.target).collect();
    assert_eq!(sides, SIDES.map(DockTarget::MainWindowEdge));
    for (edge, side) in guides.iter().zip(SIDES) {
        assert_eq!(distance(edge.plate, area(), side), margin, "{side:?}: {edge:?}");
        for plate_side in SIDES {
            assert_eq!(distance(edge.guide.bounds, edge.plate, plate_side), margin, "{side:?}, its {plate_side:?}: {edge:?}");
        }
        let (center, area_center) = (edge.plate.center(), area().center());
        let is_centered = if matches!(side, DockSide::Left | DockSide::Right) { center.y == area_center.y } else { center.x == area_center.x };
        assert!(is_centered, "{side:?}: {edge:?}");
    }
}

/// Covers DOCK-013 and DOCK-056: over the documents stands the same cross as over a tool window, with targets of its own.
#[test]
fn cross_guides_when_the_pane_is_the_document_area_should_be_the_same_cross_for_the_documents() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let panes = [
        Bounds::new(point(px(6.0), px(50.0)), size(px(700.0), px(500.0))),
        // Smaller than the cross, which stays in the middle.
        Bounds::new(point(px(300.0), px(80.0)), size(px(40.0), px(30.0))),
    ];

    for pane in panes {
        // Act
        let over_documents = cross_guides(DockPane::Documents, pane, &metrics);
        let over_group = cross_guides(DockPane::Group(GroupId(4)), pane, &metrics);

        // Assert
        let expected: Vec<DockGuide> = over_group
            .guides
            .iter()
            .filter_map(|guide| match guide.target {
                DockTarget::Group { position, .. } => Some(DockGuide { target: DockTarget::Documents(position), bounds: guide.bounds }),
                DockTarget::MainWindowEdge(_) | DockTarget::Tab { .. } | DockTarget::Documents(_) => None,
            })
            .collect();
        assert_eq!((over_documents.plate, over_documents.guides), (over_group.plate, expected), "{pane:?}");
    }
}

/// Covers DOCK-016 and DOCK-056: the preview is the part of the document area on that side, over its whole length, and leaves the documents the larger part.
#[test]
fn drop_preview_when_the_target_is_beside_the_documents_should_cover_a_part_of_them_on_that_side() {
    // Arrange
    let pane = Bounds::new(point(px(200.0), px(60.0)), size(px(500.0), px(400.0)));

    for side in SIDES {
        // Act
        let preview = drop_preview(DockTarget::Documents(GroupPosition::Outside(side)), area(), pane, area(), 0.25);

        // Assert
        let is_across = matches!(side, DockSide::Left | DockSide::Right);
        let (length, pane_length) = if is_across { (preview.size.height, pane.size.height) } else { (preview.size.width, pane.size.width) };
        let (depth, pane_depth) = if is_across { (preview.size.width, pane.size.width) } else { (preview.size.height, pane.size.height) };
        assert!(is_inside(preview, pane), "{side:?}: {preview:?}");
        assert_eq!((distance(preview, pane, side), length), (px(0.0), pane_length), "{side:?}: {preview:?}");
        assert!(depth < pane_depth / 2.0, "{side:?}: {preview:?}");
    }
}

/// Covers DOCK-014 for the center: a whole window with a title strip, for every pane.
#[test]
fn target_glyph_when_the_target_is_a_center_should_be_a_whole_window() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let bounds = Bounds::new(point(px(100.0), px(200.0)), size(px(metrics.dock_target_size.get()), px(metrics.dock_target_size.get())));

    for target in [DockTarget::Group { group: GroupId(2), position: GroupPosition::Center }, DockTarget::Documents(GroupPosition::Center)] {
        // Act
        let glyph = target_glyph(DockGuide { target, bounds }, &metrics);

        // Assert
        assert!(is_inside(glyph.window, bounds), "{target}: {glyph:?}");
        assert_eq!(glyph.window.center(), bounds.center(), "{target}: {glyph:?}");
        assert!(is_title_strip(glyph.title_strip, glyph.window), "{target}: {glyph:?}");
        assert_eq!((glyph.divider, glyph.arrow), (None, None), "{target}");
    }
}

/// Returns whether `strip` is along the whole top of `window` and leaves most of it free.
fn is_title_strip(strip: Bounds<Pixels>, window: Bounds<Pixels>) -> bool {
    is_inside(strip, window) && strip.origin == window.origin && strip.size.width == window.size.width && strip.size.height < window.size.height / 2.0
}

/// Covers DOCK-014 for the inner targets: the same window as in the center, split by a line near its middle, with the new part on the side of the target.
#[test]
fn target_glyph_when_the_target_is_an_inner_one_should_be_a_window_split_by_a_line() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let bounds = Bounds::new(point(px(100.0), px(200.0)), size(px(metrics.dock_target_size.get()), px(metrics.dock_target_size.get())));
    let whole = target_glyph(DockGuide { target: DockTarget::Documents(GroupPosition::Center), bounds }, &metrics);

    for side in SIDES {
        let position = GroupPosition::Inside(side);
        for target in [DockTarget::Group { group: GroupId(2), position }, DockTarget::Documents(position)] {
            // Act
            let glyph = target_glyph(DockGuide { target, bounds }, &metrics);

            // Assert
            assert_eq!((glyph.window, glyph.title_strip, glyph.arrow), (whole.window, whole.title_strip, None), "{target}");
            let Some(divider) = glyph.divider else { panic!("{target}: the window is not split") };
            assert!(is_inside(divider, glyph.window), "{target}: {glyph:?}");
            let is_upright = divider.size.height > divider.size.width;
            assert_eq!(is_upright, matches!(side, DockSide::Left | DockSide::Right), "{target}: {glyph:?}");
            let (near, far) = (distance(divider, glyph.window, side), distance(divider, glyph.window, opposite(side)));
            assert!(near <= far && near > far / 2.0, "{target}: the line is not near the middle: {glyph:?}");
        }
    }
}

/// Covers DOCK-014 and DOCK-015 for the outer and the edge targets: a narrow window at the side it would go to, with an arrow beside it that points there.
#[test]
fn target_glyph_when_the_target_is_an_outer_or_edge_one_should_be_a_narrow_window_with_an_arrow() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let bounds = Bounds::new(point(px(100.0), px(200.0)), size(px(metrics.dock_target_size.get()), px(metrics.dock_target_size.get())));

    for side in SIDES {
        let position = GroupPosition::Outside(side);
        let targets = [DockTarget::Group { group: GroupId(2), position }, DockTarget::Documents(position), DockTarget::MainWindowEdge(side)];
        for target in targets {
            // Act
            let glyph = target_glyph(DockGuide { target, bounds }, &metrics);

            // Assert
            let window = glyph.window;
            assert!(is_inside(window, bounds) && is_title_strip(glyph.title_strip, window), "{target}: {glyph:?}");
            let is_narrow_across = window.size.width < window.size.height;
            assert_eq!(is_narrow_across, matches!(side, DockSide::Left | DockSide::Right), "{target}: {glyph:?}");
            assert!(distance(window, bounds, side) < distance(window, bounds, opposite(side)), "{target}: the window is not at that side: {glyph:?}");
            assert_eq!(glyph.divider, None, "{target}");
            let Some(arrow) = glyph.arrow else { panic!("{target}: there is no arrow") };
            assert_eq!(arrow.side, side, "{target}");
            assert!(is_inside(arrow.bounds, bounds) && !arrow.bounds.intersects(&window), "{target}: {glyph:?}");
            assert!(distance(arrow.bounds, bounds, side) > distance(window, bounds, side), "{target}: the arrow is not behind the window: {glyph:?}");
        }
    }
}

/// Covers DOCK-058: the plate has the shape of a cross, so that the empty quarters beside its arms do not belong to it, but the cut inner corners do.
#[test]
fn is_on_plate_when_the_position_differs_should_go_by_the_shape_of_the_cross() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let pane = Bounds::new(point(px(100.0), px(100.0)), size(px(600.0), px(400.0)));
    let cross = cross_guides(DockPane::Documents, pane, &metrics);
    let (center, end) = (cross.plate.center(), cross.plate.size.width / 2.0);
    let arm = px(metrics.dock_target_size.get() / 2.0 + metrics.dock_plate_margin.get());
    let cut = px(metrics.dock_plate_corner_cut.get());
    let inside = [point(px(0.0), px(0.0)), point(end - px(1.0), arm - px(1.0)), point(arm, end - px(1.0)), point(arm + cut / 4.0, arm + cut / 4.0)];
    let outside = [point(end + px(1.0), px(0.0)), point(arm + cut, arm + px(1.0)), point(end - px(1.0), end - px(1.0)), point(arm + px(1.0), end)];

    for (offsets, expected) in [(inside, true), (outside, false)] {
        for offset in offsets {
            for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                // Act
                let is_on_plate = cross.is_on_plate(center + point(offset.x * x, offset.y * y), &metrics);

                // Assert
                assert_eq!(is_on_plate, expected, "{offset:?}, {x}, {y}");
            }
        }
    }
}

/// The outline that is painted is the one that counts for the pointer.
#[test]
fn plate_outline_when_it_is_moved_inwards_should_have_its_corners_on_the_plate() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let cross = cross_guides(DockPane::Documents, area(), &metrics);

    // Act
    let outline = plate_outline(cross.plate, &metrics, 0.0);
    let inner = plate_outline(cross.plate, &metrics, 0.5);
    let outer = plate_outline(cross.plate, &metrics, -0.5);

    // Assert
    let extent = |corners: &[Point<Pixels>]| corners.iter().fold(px(0.0), |extent, corner| extent.max((corner.x - cross.plate.center().x).abs()));
    assert_eq!(extent(&outline), cross.plate.size.width / 2.0);
    assert!(inner.iter().all(|corner| cross.is_on_plate(*corner, &metrics)), "{inner:?}");
    assert!(outer.iter().all(|corner| !cross.is_on_plate(*corner, &metrics)), "{outer:?}");
}

/// Returns the corners at the ends of `bounds`, all of which belong to an outline around it unless something is joined there.
fn corners_of(bounds: Bounds<Pixels>) -> [Point<Pixels>; 4] {
    [bounds.origin, bounds.top_right(), bounds.bottom_right(), bounds.bottom_left()]
}

/// Covers DOCK-074: the page and its tab have one outline around both, on whichever side the tab is, and it has no corner where the tab ends with the page.
#[test]
fn outline_when_the_tab_is_on_a_side_should_go_around_the_page_and_the_tab_as_one() {
    // Arrange
    let page = Bounds::new(point(px(100.0), px(100.0)), size(px(300.0), px(200.0)));
    let (length, depth) = (px(80.0), px(20.0));
    for side in SIDES {
        for (offset, expected_count) in [(px(0.0), 7), (px(40.0), 8)] {
            let tab = match side {
                DockSide::Left => Bounds::new(point(page.left() - depth, page.top() + offset), size(depth, length)),
                DockSide::Top => Bounds::new(point(page.left() + offset, page.top() - depth), size(length, depth)),
                DockSide::Right => Bounds::new(point(page.right(), page.top() + offset), size(depth, length)),
                DockSide::Bottom => Bounds::new(point(page.left() + offset, page.bottom()), size(length, depth)),
            };
            let shape = PageWithTab { page, tab, tab_side: side };

            // Act
            let outline = shape.outline(0.0);

            // Assert
            let is_corner = |corner: &Point<Pixels>| corners_of(page).contains(corner) || corners_of(tab).contains(corner);
            assert_eq!(outline.len(), expected_count, "{side:?}, {offset:?}: {outline:?}");
            assert!(outline.iter().all(is_corner), "{side:?}, {offset:?}: {outline:?}");
            let tips = corners_of(tab).into_iter().filter(|corner| distance(Bounds::new(*corner, size(px(0.0), px(0.0))), page, side) < px(0.0));
            assert!(tips.into_iter().all(|tip| outline.contains(&tip)), "{side:?}, {offset:?}: {outline:?}");
        }
    }
}

/// Covers DOCK-074: the middle of the border's line is inside the page or the tab all around, also where the two meet.
#[test]
fn outline_when_it_is_moved_inwards_should_lie_inside_the_page_and_the_tab() {
    // Arrange
    let page = Bounds::new(point(px(100.0), px(100.0)), size(px(300.0), px(200.0)));
    let tab = Bounds::new(point(px(150.0), px(300.0)), size(px(80.0), px(20.0)));
    let shape = PageWithTab { page, tab, tab_side: DockSide::Bottom };

    // Act
    let outline = shape.outline(2.5);

    // Assert
    let depth = |corner: &Point<Pixels>, bounds: Bounds<Pixels>| {
        SIDES.into_iter().map(|side| distance(Bounds::new(*corner, size(px(0.0), px(0.0))), bounds, side)).fold(px(f32::MAX), Pixels::min)
    };
    assert!(outline.iter().all(|corner| depth(corner, page).max(depth(corner, tab)) >= px(2.5)), "{outline:?}");
}

/// Covers DOCK-058: where the plate covers an edge target, the target does not get the drop, not even between two targets of the cross.
#[test]
fn at_when_the_cross_covers_an_edge_target_should_not_return_the_edge_target() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let edges = edge_guides(area(), &metrics);
    let left = edges.first().expect("there are four edge targets").guide;
    let without_cross = DockGuides { edges: edges.clone(), cross: None };
    // The gap right of the outer left target is over the middle of the edge target.
    let gap = metrics.dock_plate_margin.get() + metrics.dock_target_size.get() + metrics.dock_target_gap.get() / 2.0;
    let cross = cross_guides(DockPane::Documents, area(), &metrics);
    let pane = area() + point(left.bounds.center().x - cross.plate.left() - px(gap), px(0.0));
    let with_cross = DockGuides { edges, cross: Some(cross_guides(DockPane::Documents, pane, &metrics)) };
    let right = DockTarget::MainWindowEdge(DockSide::Right);
    let right_center = without_cross.edges.iter().find(|edge| edge.guide.target == right).expect("there is a right edge target").guide.bounds.center();

    // Act
    let uncovered = without_cross.at(left.bounds.center(), &metrics);
    let covered = with_cross.at(left.bounds.center(), &metrics);
    let beside_the_cross = with_cross.at(right_center, &metrics).map(|guide| guide.target);

    // Assert
    assert_eq!(uncovered, Some(left));
    assert_eq!(covered, None);
    assert_eq!(beside_the_cross, Some(right));
}

/// Covers DOCK-074: a tab goes before the first one whose middle is right of the pointer, and behind the last one where there is none.
#[test]
fn place_among_tabs_when_the_position_differs_should_go_by_the_middles_of_the_tabs() {
    // Arrange
    let tab = |left: f32, width: f32| Bounds::new(point(px(left), px(500.0)), size(px(width), px(20.0)));
    let tabs = [tab(100.0, 40.0), tab(140.0, 100.0)];
    let cases = [(100.0, 0), (119.0, 0), (121.0, 1), (189.0, 1), (191.0, 2), (400.0, 2)];

    for (x, expected) in cases {
        // Act
        let place = place_among_tabs(tabs, point(px(x), px(510.0)));

        // Assert
        assert_eq!(place, expected, "{x}");
    }
    assert_eq!(place_among_tabs([], point(px(0.0), px(0.0))), 0, "no tabs");
}

/// Covers DOCK-074: the page is the pane without the row of tabs, and the tab hangs from it behind the ones before it, never beyond the pane.
#[test]
fn tool_window_with_tab_when_called_should_split_the_pane_into_page_and_row_of_tabs() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let pane = Bounds::new(point(px(700.0), px(100.0)), size(px(300.0), px(500.0)));
    let cases = [(0.0, 80.0, 700.0, 80.0), (60.0, 80.0, 760.0, 80.0), (280.0, 80.0, 920.0, 80.0), (60.0, 900.0, 700.0, 300.0)];

    for (before, width, expected_left, expected_width) in cases {
        // Act
        let shape = tool_window_with_tab(pane, px(before), px(width), &metrics);

        // Assert
        assert_eq!((shape.tab.left(), shape.tab.size.width), (px(expected_left), px(expected_width)), "{before}, {width}");
        assert_eq!((shape.page.origin, shape.page.size.width, shape.page.bottom()), (pane.origin, pane.size.width, shape.tab.top()), "{before}, {width}");
        assert_eq!((shape.tab.bottom(), shape.tab.size.height), (pane.bottom(), px(metrics.tab_strip_height.get())), "{before}, {width}");
        assert_eq!(shape.tab_side, DockSide::Bottom);
    }
}
