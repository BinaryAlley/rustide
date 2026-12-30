//! Unit tests for [`DockLayout`].

use std::collections::BTreeMap;

use crate::{
    DefaultPlace, DockLayout, DockNode, DockSide, DockTarget, DockingError, FloatingBounds, FloatingWindowSize, GroupId, GroupPlace, GroupPosition, MonitorId,
    SplitAxis, ToolWindowId, stored_tool_windows::StoredToolWindows,
};

/// A tool window the tests dock.
const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// Another tool window the tests dock.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// A third tool window the tests dock.
const PROPERTIES: ToolWindowId = ToolWindowId::new("properties");

/// The bounds the tests float windows at.
const BOUNDS: FloatingBounds = FloatingBounds { x: 100.0, y: 80.0, width: 300.0, height: 500.0 };

/// Returns the axis and the children's kinds of the root split of `layout`, or `None` when the root is no split.
fn root_shape(layout: &DockLayout) -> Option<(SplitAxis, Vec<&'static str>)> {
    let DockNode::Split(split) = layout.root() else { return None };
    let kinds = split
        .children
        .iter()
        .map(|child| match &child.node {
            DockNode::DocumentWell => "well",
            DockNode::Group(_) => "group",
            DockNode::Split(_) => "split",
        })
        .collect();
    Some((split.axis, kinds))
}

/// Returns the number of the group holding `id`.
fn group_number(layout: &DockLayout, id: ToolWindowId) -> Option<GroupId> {
    layout.group_of(id).map(|group| group.id)
}

#[test]
fn show_when_window_is_new_should_dock_it_along_the_default_edge_with_the_edge_share() {
    // Arrange
    let mut layout = DockLayout::new(0.25);

    // Act
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Left);

    // Assert
    assert_eq!(root_shape(&layout), Some((SplitAxis::Row, vec!["group", "well", "group"])));
    let DockNode::Split(split) = layout.root() else { return };
    let total: f32 = split.children.iter().map(|child| child.weight).sum();
    let shares: Vec<f32> = split.children.iter().map(|child| child.weight / total).collect();
    assert!(shares.iter().all(|share| *share > 0.05), "shares: {shares:?}");
    assert!(layout.is_open(EXPLORER) && layout.is_open(OUTPUT));
}

#[test]
fn close_when_shown_again_should_put_the_window_back_where_it_was() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let before = layout.clone();

    // Act
    let closed = layout.close(EXPLORER);
    let while_closed = (layout.is_open(EXPLORER), layout.contains(EXPLORER), layout.takes_space(layout.root().at(&[1]).unwrap_or(&DockNode::DocumentWell)));
    layout.show(EXPLORER, DockSide::Left);

    // Assert
    assert_eq!(closed, Ok(()));
    assert_eq!(while_closed, (false, true, false));
    assert_eq!(layout, before);
    assert_eq!(layout.close(OUTPUT), Err(DockingError::UnknownToolWindow { id: "output".to_owned() }));
}

#[test]
fn dock_when_targets_are_groups_should_tab_or_split_their_panes() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Bottom);
    let explorer_group = group_number(&layout, EXPLORER).unwrap_or(GroupId(0));

    // Act
    let tabbed = layout.dock(OUTPUT, DockTarget::Group { group: explorer_group, position: GroupPosition::Center });
    let tabbed_windows = layout.group_of(OUTPUT).map(|group| (group.windows.clone(), group.selected));
    let split = layout.dock(PROPERTIES, DockTarget::Group { group: explorer_group, position: GroupPosition::Inside(DockSide::Bottom) });

    // Assert
    assert_eq!(tabbed, Ok(()));
    assert_eq!(tabbed_windows, Some((vec![EXPLORER, OUTPUT], Some(OUTPUT))));
    assert_eq!(split, Ok(()));
    assert_eq!(root_shape(&layout), Some((SplitAxis::Row, vec!["well", "split"])));
    let explorer_path = layout.root().find_path(&|node| matches!(node, DockNode::Group(group) if group.id == explorer_group));
    assert_eq!(explorer_path, Some(vec![1, 0]));
    assert_ne!(group_number(&layout, PROPERTIES), Some(explorer_group));
}

#[test]
fn dock_when_last_window_leaves_a_split_should_collapse_it() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let explorer_group = group_number(&layout, EXPLORER).unwrap_or(GroupId(0));
    layout.dock(OUTPUT, DockTarget::Group { group: explorer_group, position: GroupPosition::Inside(DockSide::Top) }).expect("the group exists");

    // Act
    let moved = layout.dock(OUTPUT, DockTarget::MainWindowEdge(DockSide::Left));

    // Assert
    assert_eq!(moved, Ok(()));
    assert_eq!(root_shape(&layout), Some((SplitAxis::Row, vec!["group", "well", "group"])));
}

#[test]
fn dock_when_target_is_outside_a_group_should_go_beside_its_split() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Bottom);
    let explorer_group = group_number(&layout, EXPLORER).unwrap_or(GroupId(0));

    // Act
    let docked = layout.dock(OUTPUT, DockTarget::Group { group: explorer_group, position: GroupPosition::Outside(DockSide::Left) });

    // Assert
    assert_eq!(docked, Ok(()));
    assert_eq!(root_shape(&layout), Some((SplitAxis::Row, vec!["group", "split"])));
}

#[test]
fn dock_when_target_is_invalid_or_the_window_itself_should_fail_or_change_nothing() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let explorer_group = group_number(&layout, EXPLORER).unwrap_or(GroupId(0));
    let before = layout.clone();

    // Act
    let unknown = layout.dock(EXPLORER, DockTarget::Group { group: GroupId(99), position: GroupPosition::Center });
    let onto_itself = layout.dock(EXPLORER, DockTarget::Group { group: explorer_group, position: GroupPosition::Inside(DockSide::Left) });
    let into_itself = layout.dock(EXPLORER, DockTarget::Group { group: explorer_group, position: GroupPosition::Center });

    // Assert
    assert_eq!(unknown, Err(DockingError::UnknownGroup { group: 99 }));
    assert_eq!((onto_itself, into_itself), (Ok(()), Ok(())));
    assert_eq!(layout, before);
}

#[test]
fn toggle_auto_hide_when_called_twice_should_hide_to_the_nearest_edge_and_pin_back() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Left);
    layout.show(OUTPUT, DockSide::Bottom);
    let before = layout.clone();

    // Act
    let hidden = (layout.toggle_auto_hide(EXPLORER), layout.toggle_auto_hide(OUTPUT));
    let sides = layout.auto_hidden();
    let while_hidden = layout.is_auto_hidden(EXPLORER);
    let pinned = (layout.toggle_auto_hide(EXPLORER), layout.toggle_auto_hide(OUTPUT));

    // Assert
    assert_eq!(hidden, (Ok(()), Ok(())));
    assert!(while_hidden);
    assert_eq!(sides.get(&DockSide::Left), Some(&vec![EXPLORER]));
    assert_eq!(sides.get(&DockSide::Bottom), Some(&vec![OUTPUT]));
    assert_eq!(pinned, (Ok(()), Ok(())));
    assert_eq!(layout, before);
}

#[test]
fn float_when_docked_back_should_return_to_the_group_it_left() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let explorer_group = group_number(&layout, EXPLORER).unwrap_or(GroupId(0));
    layout.dock(OUTPUT, DockTarget::Group { group: explorer_group, position: GroupPosition::Center }).expect("the group exists");

    // Act
    let floated = layout.float(OUTPUT, BOUNDS);
    let floating = (layout.is_floating(OUTPUT), layout.floating().len(), layout.toggle_auto_hide(OUTPUT));
    let floating_group = group_number(&layout, OUTPUT).unwrap_or(GroupId(0));
    let moved = layout.move_floating(floating_group, FloatingBounds { x: 5.0, ..BOUNDS });
    let docked_back = layout.dock_back(OUTPUT, DockSide::Left);

    // Assert
    assert_eq!(floated, Ok(()));
    assert_eq!(floating, (true, 1, Err(DockingError::NotDocked { id: "output".to_owned() })));
    assert_eq!(moved, Ok(()));
    assert_eq!(docked_back, Ok(()));
    assert_eq!(layout.floating().len(), 0);
    assert_eq!(group_number(&layout, OUTPUT), Some(explorer_group));
    assert_eq!(layout.move_floating(GroupId(99), BOUNDS), Err(DockingError::UnknownGroup { group: 99 }));
}

#[test]
fn dock_back_when_the_window_was_alone_in_its_group_should_return_to_that_slot() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.float(EXPLORER, BOUNDS).expect("the window is in the layout");
    let shape_while_floating = root_shape(&layout);

    // Act
    let docked_back = layout.dock_back(EXPLORER, DockSide::Left);
    let again = layout.dock_back(EXPLORER, DockSide::Right);

    // Assert
    assert_eq!((docked_back, again), (Ok(()), Ok(())));
    assert_eq!(shape_while_floating, Some((SplitAxis::Row, vec!["well", "group"])), "DOCK-030: the slot is kept but takes no space");
    assert_eq!(root_shape(&layout), Some((SplitAxis::Row, vec!["well", "group"])), "DOCK-023: back where it was");
    assert_eq!(layout.dock_back(OUTPUT, DockSide::Left), Err(DockingError::UnknownToolWindow { id: "output".to_owned() }));
}

#[test]
fn dock_back_when_the_group_left_is_gone_should_dock_along_the_default_edge() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Bottom);
    let slot = layout.group_of(EXPLORER).map(|group| group.id).expect("the window is docked");
    layout.float(EXPLORER, BOUNDS).expect("the window is in the layout");
    layout.dock(OUTPUT, DockTarget::Group { group: slot, position: GroupPosition::Center }).expect("the slot is kept");
    layout.dock(OUTPUT, DockTarget::MainWindowEdge(DockSide::Bottom)).expect("the edge is a target");

    // Act
    let docked_back = layout.dock_back(EXPLORER, DockSide::Left);

    // Assert
    assert_eq!(docked_back, Ok(()));
    assert_eq!(layout.group(slot), None, "the slot went when its last window left");
    assert!(!layout.is_floating(EXPLORER));
    assert_eq!(root_shape(&layout).map(|(axis, _)| axis), Some(SplitAxis::Row), "docked along the left edge");
}

#[test]
fn resize_when_splitter_exists_should_share_the_neighbors_space_within_limits() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);

    // Act
    let resized = layout.resize(&[], 0, 0.6);
    let shares = |measured: &DockLayout| match measured.root() {
        DockNode::Split(split) => split.children.iter().map(|child| child.weight).collect::<Vec<_>>(),
        DockNode::DocumentWell | DockNode::Group(_) => Vec::new(),
    };
    let after_resize = shares(&layout);
    let clamped = layout.resize(&[], 0, 2.0);
    let after_clamp = shares(&layout);

    // Assert
    assert_eq!((resized, clamped), (Ok(()), Ok(())));
    assert!(after_resize.first().zip(after_resize.get(1)).is_some_and(|(first, second)| (first / (first + second) - 0.6).abs() < 0.001));
    assert!(after_clamp.first().zip(after_clamp.get(1)).is_some_and(|(first, second)| (first / (first + second) - 0.999).abs() < 0.0001));
    assert!(matches!(layout.resize(&[], 1, 0.5), Err(DockingError::UnknownSplitter { .. })));
    assert!(matches!(layout.resize(&[0], 0, 0.5), Err(DockingError::UnknownSplitter { .. })));
}

#[test]
fn to_json_when_called_should_show_every_part_of_the_layout() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Bottom);
    layout.show(PROPERTIES, DockSide::Left);
    layout.toggle_auto_hide(OUTPUT).expect("the window is docked");
    layout.float(PROPERTIES, BOUNDS).expect("the window is in the layout");
    layout.close(EXPLORER).expect("the window is in the layout");

    // Act
    let value = layout.to_json();

    // Assert
    assert_eq!(value.pointer("/docked/kind").and_then(serde_json::Value::as_str), Some("split"));
    assert_eq!(value.pointer("/autoHidden/bottom/0").and_then(serde_json::Value::as_str), Some("output"));
    assert_eq!(value.pointer("/floating/0/group/windows/0").and_then(serde_json::Value::as_str), Some("properties"));
    assert_eq!(value.pointer("/closed/0").and_then(serde_json::Value::as_str), Some("explorer"));
}

#[test]
fn resize_when_a_closed_pane_sits_between_should_share_with_the_next_open_one() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Right);
    layout.close(EXPLORER).expect("the window is in the layout");
    let weights = |measured: &DockLayout| match measured.root() {
        DockNode::Split(split) => split.children.iter().map(|child| child.weight).collect::<Vec<_>>(),
        DockNode::DocumentWell | DockNode::Group(_) => Vec::new(),
    };
    let before = weights(&layout);

    // Act
    let resized = layout.resize(&[], 0, 0.5);
    let after = weights(&layout);

    // Assert
    assert_eq!(resized, Ok(()));
    assert_eq!(before.get(1), after.get(1), "the closed pane keeps its weight");
    assert!(after.first().zip(after.get(2)).is_some_and(|(first, third)| (first - third).abs() < 0.001), "weights: {after:?}");
}

/// The place below the documents that `position` orders there.
const fn below(position: u32) -> DefaultPlace {
    DefaultPlace::BelowDocuments(GroupPlace::new(position))
}

/// Covers DIAGTOOLS-010: a window beside the documents gets a pane over the whole length of the main window, between them and what is at that edge.
#[test]
fn add_when_a_window_belongs_beside_the_documents_should_put_it_before_what_is_at_the_edge() {
    let sides = |layout: &DockLayout| match &layout.root {
        DockNode::Split(split) => split.children.iter().map(|child| child.node.groups().iter().flat_map(|group| group.windows.clone()).collect()).collect(),
        DockNode::DocumentWell | DockNode::Group(_) => Vec::<Vec<ToolWindowId>>::new(),
    };
    for (side, expected) in
        [(DockSide::Right, [vec![OUTPUT], vec![PROPERTIES], vec![EXPLORER]]), (DockSide::Left, [vec![EXPLORER], vec![PROPERTIES], vec![OUTPUT]])]
    {
        // Arrange
        let mut layout = DockLayout::new(0.25);
        layout.add(EXPLORER, DefaultPlace::Edge(side));
        layout.add(OUTPUT, below(100));

        // Act
        layout.add(PROPERTIES, DefaultPlace::BesideDocuments(side));

        // Assert
        assert_eq!(sides(&layout), expected, "{side:?}");
        assert!(layout.is_open(PROPERTIES));
    }

    // Arrange
    let mut empty = DockLayout::new(0.25);

    // Act
    empty.add(PROPERTIES, DefaultPlace::BesideDocuments(DockSide::Right));

    // Assert
    assert_eq!(sides(&empty), [vec![], vec![PROPERTIES]]);
}

/// Returns the windows in the group right below the document well, or `None` when there is no such group. The second value is the group's share of the height.
fn group_below_documents(layout: &DockLayout) -> Option<(Vec<ToolWindowId>, f32)> {
    let path = layout.root().find_path(&|node| matches!(node, DockNode::DocumentWell))?;
    let split = path.split_last().and_then(|(_, parent)| layout.root().at(parent))?;
    let DockNode::Split(split) = split else { return None };
    let [well, pane] = split.children.as_slice() else { return None };
    let (DockNode::DocumentWell, DockNode::Group(group), SplitAxis::Column) = (&well.node, &pane.node, split.axis) else { return None };
    Some((group.windows.clone(), pane.weight / (well.weight + pane.weight)))
}

/// Covers BUILDBASE-002: the windows below the documents are one group beside the document well, in a fixed order, whichever is registered first.
#[test]
fn add_when_windows_go_below_the_documents_should_share_one_pane_in_their_order() {
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [1, 0, 2]] {
        // Arrange
        let mut layout = DockLayout::new(0.25);
        let windows = [(EXPLORER, DefaultPlace::Edge(DockSide::Right)), (OUTPUT, below(100)), (PROPERTIES, below(300))];

        // Act
        for index in order {
            let (id, place) = windows[index];
            layout.add(id, place);
        }

        // Assert
        let (group, share) = group_below_documents(&layout).expect("there is a pane below the documents");
        assert_eq!(group, [OUTPUT, PROPERTIES], "order: {order:?}");
        assert!((share - 0.3).abs() < 0.001, "share: {share}");
        let pane = layout.group_of(OUTPUT).expect("it is docked");
        assert_eq!(layout.shown_window(pane), Some(OUTPUT), "the first tab is in front");
        assert_eq!(root_shape(&layout).map(|(axis, _)| axis), Some(SplitAxis::Row), "the explorer keeps its full height");
    }
}

#[test]
fn add_when_the_layout_has_the_window_should_leave_it_as_it_is() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(EXPLORER, DockSide::Right);
    layout.add(OUTPUT, below(100));
    layout.close(OUTPUT).expect("it is open");
    let before = layout.clone();

    // Act
    layout.add(OUTPUT, DockSide::Left);

    // Assert
    assert_eq!(layout, before);
}

#[test]
fn show_when_the_pane_below_the_documents_was_moved_away_should_make_a_new_one() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(OUTPUT, below(100));
    layout.dock(OUTPUT, DockTarget::MainWindowEdge(DockSide::Left)).expect("it is there");

    // Act
    layout.show(PROPERTIES, below(300));

    // Assert
    assert_eq!(group_below_documents(&layout).map(|(windows, _)| windows), Some(vec![PROPERTIES]));
    assert_ne!(group_number(&layout, OUTPUT), group_number(&layout, PROPERTIES));
}

#[test]
fn dock_back_when_the_group_below_the_documents_is_gone_should_go_below_them_again() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(EXPLORER, DockSide::Right);
    layout.add(OUTPUT, below(100));
    layout.add(PROPERTIES, below(300));
    layout.dock(PROPERTIES, DockTarget::MainWindowEdge(DockSide::Left)).expect("it is there");
    layout.float(PROPERTIES, BOUNDS).expect("it is there");
    layout.previous_group.clear();

    // Act
    let result = layout.dock_back(PROPERTIES, below(300));

    // Assert
    assert_eq!(result, Ok(()));
    assert!(!layout.is_floating(PROPERTIES));
    assert_eq!(group_below_documents(&layout).map(|(windows, _)| windows), Some(vec![OUTPUT, PROPERTIES]));
}

/// The place of a window that floats by default and docks beside the explorer.
const FLOATING_PLACE: DefaultPlace = DefaultPlace::Floating { width: 538, height: 569, dock_beside: EXPLORER };

/// Covers DOCK-023: the window is in the layout from the start, so that every command finds it, but closed, and it takes no space.
#[test]
fn add_when_the_window_floats_by_default_should_add_it_closed() {
    // Arrange
    let mut layout = DockLayout::new(0.25);

    // Act
    layout.add(PROPERTIES, FLOATING_PLACE);

    // Assert
    assert!(layout.is_floating(PROPERTIES) && !layout.is_open(PROPERTIES));
    assert_eq!(layout.root(), &DockNode::DocumentWell);
    assert_eq!(layout.to_json()["closed"], serde_json::json!(["properties"]));
}

/// Covers DOCK-023: without its neighbor the window gets a pane of its own at the right, and from then on that is its docked place.
#[test]
fn dock_back_when_the_window_floats_by_default_and_has_no_neighbor_should_make_a_pane_at_the_right() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(PROPERTIES, FLOATING_PLACE);
    layout.show(OUTPUT, DockSide::Bottom);

    // Act
    let docked = layout.dock_back(PROPERTIES, FLOATING_PLACE);
    let group = group_number(&layout, PROPERTIES);
    layout.add(EXPLORER, DockSide::Left);
    let floated = layout.float(PROPERTIES, BOUNDS);
    let docked_again = layout.dock_back(PROPERTIES, FLOATING_PLACE);

    // Assert
    assert_eq!((docked, floated, docked_again), (Ok(()), Ok(()), Ok(())));
    assert!(layout.is_open(PROPERTIES) && !layout.is_floating(PROPERTIES));
    assert_eq!(group.map(|number| layout.auto_hide_side(number)), Some(DockSide::Right));
    assert_eq!(group_number(&layout, PROPERTIES), group, "it goes back where it was docked last, not beside the explorer");
}

/// Covers DOCK-046: the window joins the other one where that is docked at the moment. One that is hidden to an edge is not docked, and neither is one that
/// floats. The same holds for a window that floats by default and is docked for the first time, which is in front then.
#[test]
fn add_when_the_place_is_after_another_window_should_go_by_where_that_is_now() {
    type Move = fn(&mut DockLayout) -> Result<(), DockingError>;
    let moves: [(&str, Move, bool); 4] = [
        ("docked elsewhere", |layout| layout.dock(EXPLORER, DockTarget::MainWindowEdge(DockSide::Left)), true),
        ("closed", |layout| layout.close(EXPLORER), true),
        ("auto-hidden", |layout| layout.toggle_auto_hide(EXPLORER), false),
        ("floating", |layout| layout.float(EXPLORER, BOUNDS), false),
    ];
    for (case, change, is_joined) in moves {
        for floats_first in [false, true] {
            // Arrange
            let mut layout = DockLayout::new(0.25);
            layout.add(EXPLORER, DockSide::Right);
            let changed = change(&mut layout);

            // Act
            let added = if floats_first {
                layout.show(PROPERTIES, FLOATING_PLACE);
                layout.dock_back(PROPERTIES, FLOATING_PLACE)
            } else {
                layout.add(PROPERTIES, DefaultPlace::TabAfter(EXPLORER));
                Ok(())
            };

            // Assert
            let case = format!("{case}, floats first: {floats_first}");
            assert_eq!((changed, added), (Ok(()), Ok(())), "{case}");
            let group = layout.group_of(PROPERTIES).expect("it has a place");
            let expected_tabs = if is_joined { vec![EXPLORER, PROPERTIES] } else { vec![PROPERTIES] };
            assert_eq!(group.windows, expected_tabs, "{case}");
            let is_explorer_in_front = is_joined && !floats_first && layout.is_open(EXPLORER);
            assert_eq!(layout.shown_window(group), Some(if is_explorer_in_front { EXPLORER } else { PROPERTIES }), "{case}");
            assert!(!layout.is_auto_hidden(PROPERTIES), "{case}");
            if !is_joined {
                assert_eq!(layout.auto_hide_side(group.id), DockSide::Right, "{case}");
            }
        }
    }
}

/// Covers DOCK-046: windows that go after each other end up together in whatever order they come, and one that the user has moved stays there.
#[test]
fn add_when_several_windows_go_after_each_other_should_bring_them_together() {
    let windows = [(EXPLORER, DefaultPlace::Edge(DockSide::Left)), (OUTPUT, DefaultPlace::TabAfter(EXPLORER)), (PROPERTIES, DefaultPlace::TabAfter(OUTPUT))];
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        // Arrange
        let mut layout = DockLayout::new(0.25);

        // Act
        for index in order {
            let (id, place) = windows[index];
            layout.add(id, place);
        }

        // Assert
        let group = layout.group_of(EXPLORER).expect("it has a place");
        assert_eq!((group.windows.as_slice(), layout.shown_window(group)), ([EXPLORER, OUTPUT, PROPERTIES].as_slice(), Some(EXPLORER)), "order: {order:?}");
    }
}

/// Covers DOCK-046: a window that the user has moved does not follow the one that comes later.
#[test]
fn add_when_the_user_has_moved_the_window_that_goes_after_it_should_leave_that_one_there() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(PROPERTIES, DefaultPlace::TabAfter(EXPLORER));
    let moved = layout.dock(PROPERTIES, DockTarget::MainWindowEdge(DockSide::Top));

    // Act
    layout.add(EXPLORER, DockSide::Right);

    // Assert
    assert_eq!(moved, Ok(()));
    assert_eq!(layout.group_of(PROPERTIES).map(|group| group.windows.clone()), Some(vec![PROPERTIES]));
}

/// Covers DOCK-046: two windows that name each other, or one that names itself, still get a place.
#[test]
fn add_when_windows_name_each_other_should_dock_them_at_the_right() {
    // Arrange
    let mut layout = DockLayout::new(0.25);

    // Act
    layout.add(EXPLORER, DefaultPlace::TabAfter(OUTPUT));
    layout.add(OUTPUT, DefaultPlace::TabAfter(EXPLORER));
    layout.add(PROPERTIES, DefaultPlace::TabAfter(PROPERTIES));

    // Assert
    assert_eq!(group_number(&layout, EXPLORER), group_number(&layout, OUTPUT));
    for id in [EXPLORER, OUTPUT, PROPERTIES] {
        assert_eq!(group_number(&layout, id).map(|group| layout.auto_hide_side(group)), Some(DockSide::Right), "{id}");
    }
}

/// Covers BUILD-051: what counts is the edge, whether a window is docked or auto-hidden there. A window that floats or is unknown is at none.
#[test]
fn share_edge_when_two_windows_are_docked_hidden_floating_or_unknown_should_compare_their_edges() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Bottom);
    layout.show(PROPERTIES, DockSide::Bottom);
    let compare = |compared: &DockLayout| [(OUTPUT, PROPERTIES), (OUTPUT, EXPLORER)].map(|(one, other)| compared.share_edge(one, other));

    // Act
    let docked = compare(&layout);
    let hidden = layout.toggle_auto_hide(OUTPUT).map(|()| compare(&layout));
    let floating = layout.float(PROPERTIES, BOUNDS).map(|()| [layout.share_edge(PROPERTIES, EXPLORER), layout.share_edge(EXPLORER, PROPERTIES)]);
    let unknown = layout.share_edge(ToolWindowId::new("one"), ToolWindowId::new("other"));

    // Assert
    assert_eq!((docked, hidden, floating), ([true, false], Ok([true, false]), Ok([false, false])));
    assert!(!unknown, "unknown windows are at no edge");
}

/// A part of the main window, as shares of it: left, top, right and bottom.
type Area = [f32; 4];

/// Returns the area of the documents (`None`) and of each group that takes space, by the number of the group. Splitters take no space here.
fn areas(layout: &DockLayout) -> BTreeMap<Option<GroupId>, Area> {
    let mut found = BTreeMap::new();
    collect_areas(layout, layout.root(), [0.0, 0.0, 1.0, 1.0], &mut found);
    found
}

/// Adds the areas of the panes in `node`, which is at `area`, to `found`.
fn collect_areas(layout: &DockLayout, node: &DockNode, area: Area, found: &mut BTreeMap<Option<GroupId>, Area>) {
    match node {
        DockNode::DocumentWell => drop(found.insert(None, area)),
        DockNode::Group(group) => drop(found.insert(Some(group.id), area)),
        DockNode::Split(split) => {
            let shown: Vec<_> = split.children.iter().filter(|child| layout.takes_space(&child.node)).collect();
            let total: f32 = shown.iter().map(|child| child.weight).sum();
            let [left, top, right, bottom] = area;
            let mut start = 0.0;
            for child in shown {
                let end = start + child.weight / total;
                let part = match split.axis {
                    SplitAxis::Row => [(right - left).mul_add(start, left), top, (right - left).mul_add(end, left), bottom],
                    SplitAxis::Column => [left, (bottom - top).mul_add(start, top), right, (bottom - top).mul_add(end, top)],
                };
                collect_areas(layout, &child.node, part, found);
                start = end;
            }
        }
    }
}

/// Returns whether `one` and `other` are the same area, apart from rounding.
fn is_same_area(one: Area, other: Area) -> bool {
    one.iter().zip(other).all(|(first, second)| (first - second).abs() < 0.001)
}

/// Returns what is wrong with the tree of `layout`, if anything: it has the documents once and every window once, no split without at least two children and
/// no share that is not more than 0.
fn fault(layout: &DockLayout) -> Option<String> {
    let mut nodes = vec![layout.root()];
    let (mut well_count, mut windows) = (0, Vec::new());
    while let Some(node) = nodes.pop() {
        match node {
            DockNode::DocumentWell => well_count += 1,
            DockNode::Group(group) => windows.extend(group.windows.iter().copied()),
            DockNode::Split(split) => {
                let has_bad_share = split.children.iter().any(|child| !child.weight.is_finite() || child.weight <= 0.0);
                if split.children.len() < 2 || has_bad_share {
                    return Some(format!("{split:?}"));
                }
                nodes.extend(split.children.iter().map(|child| &child.node));
            }
        }
    }
    let count = windows.len();
    windows.sort_unstable();
    windows.dedup();
    (well_count != 1 || windows.len() != count).then(|| format!("{well_count} document areas, {count} windows of which {} differ", windows.len()))
}

/// The four sides.
const SIDES: [DockSide; 4] = [DockSide::Left, DockSide::Top, DockSide::Right, DockSide::Bottom];

/// Returns layouts in which the explorer floats, so that it leaves no room behind when it is docked: with nothing docked, with a window beside the documents,
/// with one on each of two sides, and with one that is hidden and one that is closed.
fn layouts_with_the_explorer_floating() -> Vec<DockLayout> {
    let mut alone = DockLayout::new(0.25);
    alone.show(EXPLORER, DockSide::Right);
    let mut beside = alone.clone();
    beside.show(OUTPUT, DockSide::Left);
    let mut around = beside.clone();
    around.show(PROPERTIES, DockSide::Bottom);
    let mut hidden = around.clone();
    let is_hidden = hidden.toggle_auto_hide(OUTPUT).and_then(|()| hidden.close(PROPERTIES));
    assert_eq!(is_hidden, Ok(()));
    let mut layouts = vec![alone, beside, around, hidden];
    for layout in &mut layouts {
        assert_eq!(layout.float(EXPLORER, BOUNDS), Ok(()));
    }
    layouts
}

/// Covers DOCK-056: the new pane is beside the documents, and its room is theirs alone, whatever is docked around them. A drop at an edge of the main window
/// would put it outside the others.
#[test]
fn dock_when_the_target_is_beside_the_documents_should_take_room_only_from_them() {
    for layout in layouts_with_the_explorer_floating() {
        for side in SIDES {
            let before = areas(&layout);
            let mut docked = layout.clone();

            // Act
            let result = docked.dock(EXPLORER, DockTarget::Documents(GroupPosition::Outside(side)));

            // Assert
            let case = format!("{side:?} in {:?}", layout.root());
            assert_eq!((result, fault(&docked)), (Ok(()), None), "{case}");
            assert!(docked.is_open(EXPLORER) && !docked.is_floating(EXPLORER), "{case}");
            let after = areas(&docked);
            let new_group = group_number(&docked, EXPLORER);
            for (group, area) in before.iter().filter(|(group, _)| group.is_some()) {
                assert!(after.get(group).is_some_and(|now| is_same_area(*now, *area)), "{case}: {group:?} was at {area:?}, now {after:?}");
            }
            let (Some(documents_before), Some(documents), Some(pane)) = (before.get(&None), after.get(&None), after.get(&new_group)) else {
                panic!("{case}: a pane is missing: {after:?}")
            };
            let [left, top, right, bottom] = *documents;
            let [pane_left, pane_top, pane_right, pane_bottom] = *pane;
            let (is_beside, is_smaller) = match side {
                DockSide::Left => (
                    is_same_area([pane_left, pane_top, right, pane_bottom], *documents_before) && pane_right <= left + 0.001,
                    pane_right - pane_left < right - left,
                ),
                DockSide::Right => (
                    is_same_area([left, pane_top, pane_right, pane_bottom], *documents_before) && pane_left >= right - 0.001,
                    pane_right - pane_left < right - left,
                ),
                DockSide::Top => (
                    is_same_area([pane_left, pane_top, pane_right, bottom], *documents_before) && pane_bottom <= top + 0.001,
                    pane_bottom - pane_top < bottom - top,
                ),
                DockSide::Bottom => (
                    is_same_area([pane_left, top, pane_right, pane_bottom], *documents_before) && pane_top >= bottom - 0.001,
                    pane_bottom - pane_top < bottom - top,
                ),
            };
            assert!(is_beside && is_smaller, "{case}: the documents were at {documents_before:?}, now {documents:?}, the pane at {pane:?}");
        }
    }
}

/// Covers DOCK-056 for windows that are not docked or not in view: wherever the window was, it is docked, open and in view afterwards, and the others stay.
#[test]
fn dock_when_the_window_was_hidden_closed_or_a_tab_should_show_it_beside_the_documents() {
    // Arrange
    let mut tabbed = DockLayout::new(0.25);
    tabbed.show(OUTPUT, DockSide::Right);
    let group = group_number(&tabbed, OUTPUT).expect("the output is docked");
    tabbed.show(EXPLORER, DockSide::Left);
    assert_eq!(tabbed.dock(EXPLORER, DockTarget::Group { group, position: GroupPosition::Center }), Ok(()));
    let mut closed = tabbed.clone();
    assert_eq!(closed.close(EXPLORER), Ok(()));
    let mut hidden = tabbed.clone();
    assert_eq!(hidden.toggle_auto_hide(EXPLORER), Ok(()));

    for (case, mut layout) in [("a tab", tabbed), ("closed", closed), ("hidden", hidden)] {
        // Act
        let result = layout.dock(EXPLORER, DockTarget::Documents(GroupPosition::Outside(DockSide::Top)));

        // Assert
        assert_eq!((result, fault(&layout)), (Ok(()), None), "{case}");
        assert!(layout.is_open(EXPLORER) && !layout.is_auto_hidden(EXPLORER), "{case}");
        assert_eq!(layout.auto_hide_side(group_number(&layout, EXPLORER).expect("the explorer is docked")), DockSide::Top, "{case}");
        assert_eq!(layout.group_of(EXPLORER).map(|found| found.windows.clone()), Some(vec![EXPLORER]), "{case}");
        assert_eq!(layout.group_of(OUTPUT).map(|found| (found.id, found.windows.clone())), Some((group, vec![OUTPUT])), "{case}");
    }
}

/// Covers DOCK-056: what is not implemented is refused, and not a thing changes, wherever the window is.
#[test]
fn dock_when_the_target_is_not_implemented_should_fail_and_change_nothing() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    layout.show(OUTPUT, DockSide::Bottom);
    layout.show(PROPERTIES, DockSide::Left);
    assert_eq!(layout.float(OUTPUT, BOUNDS).and_then(|()| layout.close(PROPERTIES)), Ok(()));
    let before = layout.clone();
    let positions = [GroupPosition::Center].into_iter().chain(SIDES.map(GroupPosition::Inside));

    for target in positions.map(DockTarget::Documents) {
        for id in [EXPLORER, OUTPUT, PROPERTIES] {
            // Act
            let result = layout.dock(id, target);

            // Assert
            let refusal = if target == DockTarget::Documents(GroupPosition::Center) {
                "Docking as a tab among the documents is not available in Rustide yet."
            } else {
                "Splitting the documents is not available in Rustide yet."
            };
            assert_eq!(result.map_err(|error| error.to_string()), Err(refusal.to_owned()), "{id}, {target}");
            assert_eq!(layout, before, "{id}, {target}");
        }
    }
}

/// Covers DOCK-056 with DOCK-023, DOCK-025 and DOCK-032: the new place is a place like any other.
#[test]
fn dock_when_the_window_is_beside_the_documents_should_keep_that_place_while_it_is_closed_hidden_or_floating() {
    for side in SIDES {
        // Arrange
        let mut layout = DockLayout::new(0.25);
        layout.show(OUTPUT, DockSide::Bottom);
        layout.show(EXPLORER, DockSide::Right);
        assert_eq!(layout.dock(EXPLORER, DockTarget::Documents(GroupPosition::Outside(side))), Ok(()));
        let docked = areas(&layout);

        // Act
        let closed = layout.close(EXPLORER);
        layout.show(EXPLORER, DockSide::Right);
        let shown_again = areas(&layout);
        let hidden = layout.toggle_auto_hide(EXPLORER);
        let strips = layout.auto_hidden();
        let pinned = layout.toggle_auto_hide(EXPLORER);
        let pinned_again = areas(&layout);
        let floated = layout.float(EXPLORER, BOUNDS);
        let docked_back = layout.dock_back(EXPLORER, DockSide::Right);

        // Assert
        assert_eq!([closed, hidden, pinned, floated, docked_back], [Ok(()), Ok(()), Ok(()), Ok(()), Ok(())], "{side:?}");
        assert_eq!([&shown_again, &pinned_again, &areas(&layout)], [&docked; 3], "{side:?}");
        assert_eq!(strips.get(&side), Some(&vec![EXPLORER]), "{side:?}: it hides to its own side: {strips:?}");
        assert_eq!(fault(&layout), None, "{side:?}");
    }
}

/// Covers DOCK-056 over a long time: window after window goes beside the documents, again and again, and the layout stays whole.
#[test]
fn dock_when_windows_go_around_the_documents_again_and_again_should_keep_a_whole_layout() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    let mut windows = [EXPLORER, OUTPUT, PROPERTIES].into_iter().cycle();

    for (round, side) in SIDES.into_iter().cycle().take(50).enumerate() {
        let id = windows.next().expect("the windows are repeated without end");
        layout.add(id, DockSide::Right);

        // Act
        let result = layout.dock(id, DockTarget::Documents(GroupPosition::Outside(side)));

        // Assert
        assert_eq!((result, fault(&layout)), (Ok(()), None), "round {round}, {side:?}");
        assert!(layout.is_open(id), "round {round}, {side:?}: the window is gone");
        assert_eq!(areas(&layout).len(), layout.root().groups().len() + 1, "round {round}: a pane takes no room");
    }
}

/// A fourth window.
const SEARCH: ToolWindowId = ToolWindowId::new("search");

/// Returns a layout with the properties at the right and a floating window with the explorer, the output and the search as tabs, which shows the output, the
/// one in the middle. Returns the number of its group, too.
fn layout_with_a_floating_group() -> Result<(DockLayout, GroupId), DockingError> {
    let mut layout = DockLayout::new(0.25);
    layout.show(PROPERTIES, DockSide::Right);
    layout.show(EXPLORER, DockSide::Left);
    layout.show(OUTPUT, DockSide::Bottom);
    layout.show(SEARCH, DockSide::Bottom);
    layout.float(EXPLORER, BOUNDS)?;
    let group = group_number(&layout, EXPLORER).ok_or(DockingError::UnknownGroup { group: 0 })?;
    for id in [OUTPUT, SEARCH] {
        layout.dock(id, DockTarget::Group { group, position: GroupPosition::Center })?;
    }
    layout.select(OUTPUT);
    Ok((layout, group))
}

/// Returns what people see of the group of `id`: its open windows in their order, and the one in view.
fn tabs_with(layout: &DockLayout, id: ToolWindowId) -> Option<(Vec<ToolWindowId>, Option<ToolWindowId>)> {
    layout.group_of(id).map(|group| (layout.open_windows(group), layout.shown_window(group)))
}

/// Covers DOCK-028 and DOCK-055: the whole window goes where one alone would go and takes the same room. Its tabs keep their order and the one in view.
#[test]
fn dock_group_when_the_target_is_beside_something_should_dock_all_its_windows_there() {
    // Arrange
    let (layout, group) = layout_with_a_floating_group().expect("the windows are in the layout");
    let neighbor = group_number(&layout, PROPERTIES).expect("the properties are docked");
    let targets = SIDES.into_iter().flat_map(|side| {
        [
            DockTarget::MainWindowEdge(side),
            DockTarget::Documents(GroupPosition::Outside(side)),
            DockTarget::Group { group: neighbor, position: GroupPosition::Inside(side) },
            DockTarget::Group { group: neighbor, position: GroupPosition::Outside(side) },
        ]
    });

    for target in targets {
        let mut of_one = layout.clone();
        let is_alone = of_one.close(OUTPUT).and_then(|()| of_one.close(SEARCH)).and_then(|()| of_one.dock(EXPLORER, target));
        let mut docked = layout.clone();

        // Act
        let result = docked.dock_group(group, target);

        // Assert
        assert_eq!((is_alone, result, fault(&docked)), (Ok(()), Ok(()), None), "{target}");
        assert!(docked.floating().is_empty() && group_number(&docked, EXPLORER) == Some(group), "{target}: {:?}", docked.floating());
        assert_eq!(tabs_with(&docked, EXPLORER), Some((vec![EXPLORER, OUTPUT, SEARCH], Some(OUTPUT))), "{target}");
        let place_of = |of: &DockLayout, id| areas(of).get(&group_number(of, id)).copied();
        for id in [EXPLORER, PROPERTIES] {
            let (here, there) = (place_of(&docked, id), place_of(&of_one, id));
            assert!(here.zip(there).is_some_and(|(one, other)| is_same_area(one, other)), "{target}: {id} is at {here:?}, one alone gives {there:?}");
        }
    }
}

/// Covers DOCK-028 and DOCK-055 for the center of a pane: the tabs go behind those that are there, and the window that was in view still is.
#[test]
fn dock_group_when_the_target_is_a_center_should_add_its_tabs_in_order_and_keep_the_one_in_view() {
    // Arrange
    let (mut layout, group) = layout_with_a_floating_group().expect("the windows are in the layout");
    let neighbor = group_number(&layout, PROPERTIES).expect("the properties are docked");
    let before = areas(&layout);

    // Act
    let result = layout.dock_group(group, DockTarget::Group { group: neighbor, position: GroupPosition::Center });

    // Assert
    assert_eq!((result, fault(&layout)), (Ok(()), None));
    assert_eq!(tabs_with(&layout, PROPERTIES), Some((vec![PROPERTIES, EXPLORER, OUTPUT, SEARCH], Some(OUTPUT))));
    assert_eq!((group_number(&layout, EXPLORER), layout.floating().len()), (Some(neighbor), 0));
    assert_eq!(areas(&layout), before);
}

/// A tab that the user has closed is not in the window that they drag, so docking that window does not open it.
#[test]
fn dock_group_when_a_window_of_it_is_closed_should_leave_it_closed() {
    // Arrange
    let (layout, group) = layout_with_a_floating_group().expect("the windows are in the layout");
    let neighbor = group_number(&layout, PROPERTIES).expect("the properties are docked");

    for position in [None, Some(GroupPosition::Center), Some(GroupPosition::Inside(DockSide::Top))] {
        let target = position.map_or(DockTarget::MainWindowEdge(DockSide::Left), |inside| DockTarget::Group { group: neighbor, position: inside });
        let mut docked = layout.clone();
        let closed = docked.close(EXPLORER);

        // Act
        let result = docked.dock_group(group, target);

        // Assert
        assert_eq!((closed, result, fault(&docked), docked.floating().len()), (Ok(()), Ok(()), None, 0), "{target}");
        assert!(!docked.is_open(EXPLORER) && docked.is_open(OUTPUT) && docked.is_open(SEARCH), "{target}");
        assert_eq!(tabs_with(&docked, OUTPUT).and_then(|(_, shown)| shown), Some(OUTPUT), "{target}");
    }
}

/// Covers DOCK-055 and DOCK-056: what cannot be docked stays exactly where it is, with the same reason as for one window.
#[test]
fn dock_group_when_the_target_does_not_work_should_fail_and_change_nothing() {
    // Arrange
    let (layout, group) = layout_with_a_floating_group().expect("the windows are in the layout");
    let (unknown, edge) = (GroupId(99), DockTarget::MainWindowEdge(DockSide::Left));
    let not_implemented = [GroupPosition::Center].into_iter().chain(SIDES.map(GroupPosition::Inside)).map(DockTarget::Documents);
    let of_unknown = [GroupPosition::Center, GroupPosition::Inside(DockSide::Left), GroupPosition::Outside(DockSide::Left)]
        .map(|position| DockTarget::Group { group: unknown, position });
    let cases = not_implemented.chain(of_unknown).map(|target| (group, target)).chain([(unknown, edge)]);

    for (moved, target) in cases {
        let mut tried = layout.clone();

        // Act
        let result = tried.dock_group(moved, target);

        // Assert
        let expected = if moved == group { layout.clone().dock(EXPLORER, target) } else { Err(DockingError::UnknownGroup { group: 99 }) };
        assert!(result.is_err(), "{moved:?}, {target}");
        assert_eq!((result, &tried), (expected, &layout), "{moved:?}, {target}");
    }
}

/// A group cannot go beside itself or into itself, which is no mistake: a person drops it where it is.
#[test]
fn dock_group_when_the_target_is_the_group_itself_should_change_nothing() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let group = group_number(&layout, EXPLORER).expect("the explorer is docked");
    layout.show(OUTPUT, DockSide::Left);
    assert_eq!(layout.dock(OUTPUT, DockTarget::Group { group, position: GroupPosition::Center }), Ok(()));
    let before = layout.clone();
    let positions = SIDES.into_iter().flat_map(|side| [GroupPosition::Inside(side), GroupPosition::Outside(side)]).chain([GroupPosition::Center]);

    for position in positions {
        // Act
        let result = layout.dock_group(group, DockTarget::Group { group, position });

        // Assert
        assert_eq!((result, &layout), (Ok(()), &before), "{position:?}");
    }
    assert_eq!((layout.dock_group(group, DockTarget::MainWindowEdge(DockSide::Left)), layout == before), (Ok(()), false), "another place moves it");
}

/// A group that is docked already may go as a whole, too, as automation can ask for. Its old room goes to its neighbors.
#[test]
fn dock_group_when_the_group_is_docked_should_move_it_as_a_whole() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Left);
    let group = group_number(&layout, EXPLORER).expect("the explorer is docked");
    layout.show(OUTPUT, DockSide::Bottom);
    assert_eq!(layout.dock(OUTPUT, DockTarget::Group { group, position: GroupPosition::Center }), Ok(()));
    layout.select(EXPLORER);

    // Act
    let result = layout.dock_group(group, DockTarget::MainWindowEdge(DockSide::Bottom));

    // Assert
    assert_eq!((result, fault(&layout)), (Ok(()), None));
    assert_eq!(tabs_with(&layout, EXPLORER), Some((vec![EXPLORER, OUTPUT], Some(EXPLORER))));
    let found = areas(&layout);
    assert!(found.get(&None).is_some_and(|[left, _, right, bottom]| (right - left - 1.0).abs() < 0.001 && *bottom < 1.0), "{found:?}");
    assert_eq!(found.len(), 2, "{found:?}");
}

/// Covers DOCK-043: the monitor of a floating group is known once somebody has said it, and stays when the window moves.
#[test]
fn set_monitor_when_called_should_name_the_monitor_of_a_floating_group_only() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let docked_group = group_number(&layout, EXPLORER).expect("the window is docked");
    layout.float(EXPLORER, BOUNDS).expect("the window is in the layout");
    let floating_group = group_number(&layout, EXPLORER).expect("the window floats");
    let monitor_of = |of: &DockLayout| of.floating().first().and_then(|floating| floating.monitor.clone());
    let at_first = monitor_of(&layout);

    // Act
    let set = layout.set_monitor(floating_group, MonitorId::new("second"));

    // Assert
    assert_eq!((at_first, set), (None, Ok(())));
    assert_eq!(layout.move_floating(floating_group, FloatingBounds { x: 5.0, ..BOUNDS }), Ok(()));
    assert_eq!(monitor_of(&layout), Some(MonitorId::new("second")));
    assert_eq!(layout.set_monitor(docked_group, MonitorId::new("first")), Err(DockingError::UnknownGroup { group: docked_group.0 }));
}

/// Returns `layout` as it is after a restart, in which every one of its `windows` is there again.
fn restarted(layout: &DockLayout, windows: &[ToolWindowId]) -> Option<DockLayout> {
    let section = serde_json::to_value(StoredToolWindows::of(layout, true)).ok()?;
    let mut restored = StoredToolWindows::read(&section).ok()?;
    restored.set_edge_share(0.25);
    for id in windows {
        restored.add_to_restored(*id, DefaultPlace::Edge(DockSide::Right));
    }
    Some(restored)
}

/// Covers DOCK-050: a new window that belongs beside one that is docked but closed is hidden at the edge of that group, and not in it.
#[test]
fn add_to_restored_when_the_window_belongs_beside_a_closed_one_should_hide_it_at_the_edge_of_that_group() {
    for side in [DockSide::Left, DockSide::Bottom] {
        // Arrange
        let mut layout = DockLayout::new(0.25);
        layout.add(EXPLORER, side);
        layout.close(EXPLORER).expect("the window is there");
        let mut restored = restarted(&layout, &[EXPLORER]).expect("the layout can be");

        // Act
        restored.add_to_restored(PROPERTIES, DefaultPlace::TabAfter(EXPLORER));

        // Assert
        let group = restored.group_of(PROPERTIES).expect("the new window is somewhere");
        assert!(restored.is_open(PROPERTIES) && restored.is_auto_hidden(PROPERTIES), "{side:?}");
        assert_eq!((restored.auto_hide_side(group.id), group.windows.as_slice()), (side, [PROPERTIES].as_slice()));
        assert!(!restored.is_open(EXPLORER) && !restored.is_auto_hidden(EXPLORER), "{side:?}: the closed one stays as it was");
    }
}

/// Covers DOCK-050: what was hidden because it was new gets its share of the room once the user docks it.
#[test]
fn toggle_auto_hide_when_a_new_window_was_hidden_should_give_it_the_usual_share() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(EXPLORER, DockSide::Right);
    let mut restored = restarted(&layout, &[EXPLORER]).expect("the layout can be");
    restored.add_to_restored(PROPERTIES, DefaultPlace::Edge(DockSide::Left));

    // Act
    let pinned = restored.toggle_auto_hide(PROPERTIES);

    // Assert
    let DockNode::Split(split) = restored.root() else { panic!("the root is a split") };
    let total: f32 = split.children.iter().map(|child| child.weight).sum();
    let share = split.children.first().map(|child| child.weight / total);
    assert_eq!(pinned, Ok(()));
    assert!(share.is_some_and(|part| (part - 0.25).abs() < 0.001), "{share:?}");
}

/// Covers DOCK-064 with DOCK-046: a window that a feature names opens where it was, or at its default place, and what could be seen can still be seen.
#[test]
fn show_behind_when_a_window_is_opened_should_leave_the_tab_in_view_as_it_is() {
    for is_known in [true, false] {
        // Arrange
        let mut layout = DockLayout::new(0.25);
        layout.add(EXPLORER, below(1));
        layout.add(PROPERTIES, below(2));
        layout.select(PROPERTIES);
        if is_known {
            layout.add(OUTPUT, below(3));
            layout.close(OUTPUT).expect("the window is there");
            layout.select(PROPERTIES);
        }

        // Act
        layout.show_behind(OUTPUT, below(3));

        // Assert
        let group = layout.group_of(OUTPUT).expect("the window is there");
        assert_eq!((layout.open_windows(group), layout.shown_window(group)), (vec![EXPLORER, PROPERTIES, OUTPUT], Some(PROPERTIES)), "known: {is_known}");
    }
}

/// Covers DOCK-064: no group of one layout is taken for one of another. Only a floating group that both have at the same place keeps the number that it has in
/// the other one, because its window stays. What refers to a group goes on doing so.
#[test]
fn renumber_after_when_the_layouts_differ_should_share_only_the_number_of_a_floating_group_at_the_same_place() {
    let places = [("the same", BOUNDS, true), ("another one", FloatingBounds { x: 5.0, ..BOUNDS }, false)];
    for (case, bounds, is_shared) in places {
        // Arrange
        let mut before = DockLayout::new(0.25);
        before.add(OUTPUT, DockSide::Bottom);
        before.add(EXPLORER, DockSide::Right);
        before.float(EXPLORER, BOUNDS).expect("the window is there");
        let mut layout = DockLayout::new(0.25);
        layout.add(EXPLORER, DockSide::Left);
        layout.add(PROPERTIES, DefaultPlace::TabAfter(EXPLORER));
        layout.add(OUTPUT, DockSide::Bottom);
        layout.float(EXPLORER, bounds).expect("the window is there");
        let original = layout.clone();

        // Act
        layout.renumber_after(&before);

        // Assert
        let numbers = |of: &DockLayout| [EXPLORER, OUTPUT, PROPERTIES].map(|id| group_number(of, id));
        let shared = numbers(&layout).iter().flatten().filter(|number| numbers(&before).contains(&Some(**number))).copied().collect::<Vec<_>>();
        let expected: Vec<GroupId> = group_number(&before, EXPLORER).into_iter().filter(|_| is_shared).collect();
        assert_eq!(shared, expected, "{case}");
        assert_eq!(StoredToolWindows::of(&layout, true), StoredToolWindows::of(&original, true), "{case}: only the numbers are others");
        layout.dock_back(EXPLORER, DockSide::Right).expect("the window is there");
        assert_eq!(group_number(&layout, EXPLORER), group_number(&layout, PROPERTIES), "{case}: it goes back to the group that it left");
        layout.show(SEARCH, DockSide::Top);
        let new = group_number(&layout, SEARCH);
        assert!(!numbers(&layout).contains(&new) && !numbers(&before).contains(&new), "{case}: a new group has a new number");
    }
}

/// Covers DOCK-071 with DOCK-064: inside the main window, a window of the desktop with the same tool windows is the same wherever its panel was, and has the
/// size that it has now. A panel is never the same as a window, and a window with other tabs is another one.
#[test]
fn renumber_beside_panels_when_groups_are_windows_should_share_the_number_of_a_window_with_the_same_tabs() {
    let [small, large] = [(300.0, 200.0), (640.0, 480.0)].map(|(width, height)| Some(FloatingWindowSize { width, height }));
    let elsewhere = FloatingBounds { x: 5.0, ..BOUNDS };
    let cases = [
        ("two windows", large, small, elsewhere, None, true, large),
        ("two panels at one place", None, None, BOUNDS, None, true, None),
        ("two panels elsewhere", None, None, elsewhere, None, false, None),
        ("a window and a panel", large, None, BOUNDS, None, false, None),
        ("a panel and a window", None, small, BOUNDS, None, false, small),
        ("a window with one more tab", large, small, BOUNDS, Some(OUTPUT), false, small),
    ];
    for (case, before_size, size, bounds, tab, is_shared, expected) in cases {
        // Arrange
        let floating_layout = |place, window_size| {
            let mut layout = DockLayout::new(0.25);
            layout.add(OUTPUT, DockSide::Bottom);
            layout.add(EXPLORER, DockSide::Right);
            layout.float(EXPLORER, place).expect("the window is there");
            let group = group_number(&layout, EXPLORER).expect("the window floats");
            layout.set_window_size(group, window_size).expect("the group floats");
            layout
        };
        let before = floating_layout(BOUNDS, before_size);
        let mut layout = floating_layout(bounds, size);
        if let Some(id) = tab {
            let group = group_number(&layout, EXPLORER).expect("the window floats");
            layout.dock(id, DockTarget::Group { group, position: GroupPosition::Center }).expect("the group exists");
        }

        // Act
        layout.renumber_beside_panels(&before);

        // Assert
        assert_eq!(group_number(&layout, EXPLORER) == group_number(&before, EXPLORER), is_shared, "{case}");
        assert_eq!(layout.floating().first().map(|floating| floating.window_size), Some(expected), "{case}");
    }
}

/// Covers DOCK-071: only a floating group can be a window.
#[test]
fn set_window_size_when_the_group_does_not_float_should_return_unknown_group() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(EXPLORER, DockSide::Right);
    let group = group_number(&layout, EXPLORER).expect("the window is there");

    // Act
    let result = layout.set_window_size(group, None);

    // Assert
    assert_eq!(result, Err(DockingError::UnknownGroup { group: group.0 }));
}

/// Covers DOCK-050: the tabs of windows that do not exist go where their group goes, and do not count as tabs meanwhile. The
/// one that was selected is again.
#[test]
fn dock_group_when_a_window_of_it_does_not_exist_should_take_its_place_along() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.add(EXPLORER, DockSide::Right);
    layout.float(EXPLORER, BOUNDS).expect("the window is there");
    let floating_group = group_number(&layout, EXPLORER).expect("the window floats");
    layout.dock(OUTPUT, DockTarget::Group { group: floating_group, position: GroupPosition::Center }).expect("the group exists");
    let mut restored = restarted(&layout, &[EXPLORER]).expect("the layout can be");
    let group = group_number(&restored, EXPLORER).expect("the window floats");
    let onto_itself = restored.dock(EXPLORER, DockTarget::Group { group, position: GroupPosition::Inside(DockSide::Left) });

    // Act
    let docked = restored.dock_group(group, DockTarget::MainWindowEdge(DockSide::Left));

    // Assert
    let shown_before = restored.group_of(EXPLORER).map(|found| restored.open_windows(found));
    restored.add(OUTPUT, DockSide::Bottom);
    assert_eq!((onto_itself, docked), (Ok(()), Ok(())));
    assert_eq!(shown_before, Some(vec![EXPLORER]));
    assert_eq!(restored.group_of(OUTPUT).map(|found| (found.windows.clone(), restored.shown_window(found))), Some((vec![EXPLORER, OUTPUT], Some(OUTPUT))));
}

/// Covers DOCK-074 and DOCK-076: the window gets the place among the open tabs and is in view. Closed ones keep their places and do not count.
#[test]
fn dock_when_the_target_is_a_place_among_tabs_should_put_the_window_there() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let group = group_number(&layout, EXPLORER).expect("the explorer is docked");
    layout.dock(OUTPUT, DockTarget::Group { group, position: GroupPosition::Center }).expect("the group exists");
    layout.show(PROPERTIES, DockSide::Left);
    let mut with_closed = layout.clone();
    with_closed.close(EXPLORER).expect("the explorer is there");
    let cases = [
        (&layout, 0, [PROPERTIES, EXPLORER, OUTPUT]),
        (&layout, 1, [EXPLORER, PROPERTIES, OUTPUT]),
        (&layout, 2, [EXPLORER, OUTPUT, PROPERTIES]),
        (&layout, 99, [EXPLORER, OUTPUT, PROPERTIES]),
        (&with_closed, 0, [EXPLORER, PROPERTIES, OUTPUT]),
        (&with_closed, 1, [EXPLORER, OUTPUT, PROPERTIES]),
    ];

    for (before, place, expected) in cases {
        let mut docked = before.clone();

        // Act
        let result = docked.dock(PROPERTIES, DockTarget::Tab { group, place });

        // Assert
        assert_eq!((result, fault(&docked)), (Ok(()), None), "{place}");
        let all_tabs = docked.group_of(PROPERTIES).map(|found| (found.windows.clone(), docked.shown_window(found)));
        assert_eq!(all_tabs, Some((expected.to_vec(), Some(PROPERTIES))), "{place}");
        assert_eq!(docked.is_open(EXPLORER), before.is_open(EXPLORER), "{place}");
    }
}

/// Covers DOCK-074: a window that is dropped on the tabs it came from changes its place among them, and the place counts without its own tab.
#[test]
fn dock_when_the_target_is_a_place_in_the_group_of_the_window_should_move_its_tab() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(EXPLORER, DockSide::Right);
    let group = group_number(&layout, EXPLORER).expect("the explorer is docked");
    for id in [OUTPUT, PROPERTIES] {
        layout.dock(id, DockTarget::Group { group, position: GroupPosition::Center }).expect("the group exists");
    }
    let cases = [(0, [EXPLORER, OUTPUT, PROPERTIES]), (1, [OUTPUT, EXPLORER, PROPERTIES]), (2, [OUTPUT, PROPERTIES, EXPLORER])];

    for (place, expected) in cases {
        let mut moved = layout.clone();

        // Act
        let result = moved.dock(EXPLORER, DockTarget::Tab { group, place });

        // Assert
        assert_eq!((result, fault(&moved)), (Ok(()), None), "{place}");
        assert_eq!(tabs_with(&moved, EXPLORER), Some((expected.to_vec(), Some(EXPLORER))), "{place}");
    }
}

/// Covers DOCK-074 with DOCK-028: a floating group joins at the place with all its tabs in their order and the same one in view.
#[test]
fn dock_group_when_the_target_is_a_place_among_tabs_should_put_all_its_tabs_there() {
    // Arrange
    let (layout, group) = layout_with_a_floating_group().expect("the windows are in the layout");
    let neighbor = group_number(&layout, PROPERTIES).expect("the properties are docked");
    let cases = [(0, vec![EXPLORER, OUTPUT, SEARCH, PROPERTIES]), (1, vec![PROPERTIES, EXPLORER, OUTPUT, SEARCH])];

    for (place, expected) in cases {
        let mut docked = layout.clone();

        // Act
        let result = docked.dock_group(group, DockTarget::Tab { group: neighbor, place });

        // Assert
        assert_eq!((result, fault(&docked), docked.floating().len()), (Ok(()), None, 0), "{place}");
        assert_eq!(tabs_with(&docked, PROPERTIES), Some((expected, Some(OUTPUT))), "{place}");
    }
}

/// Covers DOCK-076: a group that is not there is refused, and nothing changes.
#[test]
fn dock_when_the_group_of_the_place_is_unknown_should_fail_and_change_nothing() {
    // Arrange
    let (layout, group) = layout_with_a_floating_group().expect("the windows are in the layout");
    let target = DockTarget::Tab { group: GroupId(99), place: 0 };
    let (mut of_one, mut of_all) = (layout.clone(), layout.clone());

    // Act
    let results = [of_one.dock(EXPLORER, target), of_all.dock_group(group, target)];

    // Assert
    assert_eq!(results, [Err(DockingError::UnknownGroup { group: 99 }), Err(DockingError::UnknownGroup { group: 99 })]);
    assert_eq!((&of_one, &of_all), (&layout, &layout));
}

/// Covers DOCK-077 with DOCK-023: another place in its own floating group leaves a window the docked place that it goes back to, and closed windows of the
/// group stay closed.
#[test]
fn dock_when_the_window_gets_another_place_in_its_floating_group_should_keep_its_docked_place() {
    // Arrange
    let mut layout = DockLayout::new(0.25);
    layout.show(PROPERTIES, DockSide::Right);
    layout.show(OUTPUT, DockSide::Bottom);
    layout.show(SEARCH, DockSide::Bottom);
    layout.show(EXPLORER, DockSide::Left);
    let docked_in = group_number(&layout, EXPLORER);
    layout.float(EXPLORER, BOUNDS).expect("the explorer is there");
    let group = group_number(&layout, EXPLORER).expect("the explorer floats");
    for id in [OUTPUT, SEARCH] {
        layout.dock(id, DockTarget::Group { group, position: GroupPosition::Center }).expect("the group exists");
    }
    layout.close(OUTPUT).expect("the output is there");

    // Act
    let result = layout.dock(EXPLORER, DockTarget::Tab { group, place: 1 });

    // Assert
    assert_eq!((result, fault(&layout)), (Ok(()), None));
    assert_eq!(tabs_with(&layout, EXPLORER), Some((vec![SEARCH, EXPLORER], Some(EXPLORER))));
    assert!(layout.is_floating(EXPLORER) && !layout.is_open(OUTPUT), "{layout:?}");
    assert_eq!(layout.dock_back(EXPLORER, DockSide::Right), Ok(()));
    assert_eq!(group_number(&layout, EXPLORER), docked_in, "it went elsewhere");
}
