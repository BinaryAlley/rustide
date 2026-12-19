//! Unit tests for [`DockLayout`].

use crate::{
    DefaultPlace, DockLayout, DockNode, DockSide, DockTarget, DockingError, FloatingBounds, GroupId, GroupPlace, GroupPosition, SplitAxis, ToolWindowId,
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
    assert!(after_clamp.first().zip(after_clamp.get(1)).is_some_and(|(first, second)| (first / (first + second) - 0.95).abs() < 0.001));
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
