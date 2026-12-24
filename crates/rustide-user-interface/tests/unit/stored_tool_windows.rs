//! Unit tests for [`StoredToolWindows`].

use serde_json::{Value, json};

use crate::{
    DefaultPlace, DockLayout, DockSide, DockTarget, FloatingBounds, FloatingWindowSize, GroupPosition, MonitorId, ToolWindowId,
    stored_tool_windows::StoredToolWindows,
};

/// The tool windows of the tests.
const WINDOWS: [ToolWindowId; 4] = [ToolWindowId::new("explorer"), ToolWindowId::new("output"), ToolWindowId::new("finder"), ToolWindowId::new("history")];

/// Returns a layout that has something of everything: splits along both axes, tabs, a floating window that was docked before, a closed one and a hidden one.
fn varied_layout() -> Option<DockLayout> {
    let [explorer, output, finder, history] = WINDOWS;
    let mut layout = DockLayout::new(0.23);
    layout.add(explorer, DockSide::Right);
    layout.add(output, DockSide::Bottom);
    layout.add(history, DockSide::Left);
    let group = layout.group_of(explorer)?.id;
    layout.dock(finder, DockTarget::Group { group, position: GroupPosition::Center }).ok()?;
    layout.float(finder, FloatingBounds { x: 300.0, y: -21.0, width: 538.0, height: 569.0 }).ok()?;
    let floating = layout.group_of(finder)?.id;
    layout.set_monitor(floating, MonitorId::new("second")).ok()?;
    layout.close(output).ok()?;
    layout.toggle_auto_hide(history).ok()?;
    layout.set_slid_out_size(history, 311.0);
    Some(layout)
}

/// Covers DOCK-049: nothing gets lost on the way into the file and back.
#[test]
fn read_when_given_what_is_kept_of_a_layout_should_give_that_layout() {
    // Arrange
    let layout = varied_layout().expect("the windows can be moved");
    let section = serde_json::to_value(StoredToolWindows::of(&layout, true)).expect("a layout is JSON");

    // Act
    let mut read = StoredToolWindows::read(&section).expect("the layout can be");

    // Assert
    let nobody_is_there = WINDOWS.iter().all(|id| !read.contains(*id));
    for id in WINDOWS {
        read.add_to_restored(id, DefaultPlace::Edge(DockSide::Top));
    }
    assert!(nobody_is_there);
    assert_eq!(serde_json::to_value(StoredToolWindows::of(&read, true)).ok(), Some(section));
    let [_, _, finder, history] = WINDOWS;
    assert_eq!(read.slid_out_size(history), Some(311.0));
    assert_eq!(read.dock_back(finder, DockSide::Top), Ok(()));
    assert_eq!(read.group_of(finder).map(|group| group.windows.len()), Some(2), "it is back behind the explorer");
}

/// Covers DOCK-071: that a group is a window of the desktop is kept beside its place as a panel, and a file of an older version has panels only.
#[test]
fn read_when_a_floating_group_is_a_window_of_the_desktop_should_give_its_size_and_its_place() {
    let sizes = [("a window", Some(FloatingWindowSize { width: 640.0, height: 480.0 })), ("a panel", None)];
    for (case, size) in sizes {
        // Arrange
        let mut layout = varied_layout().expect("the windows can be moved");
        let group = layout.floating().first().map(|floating| floating.group.id).expect("a window floats");
        layout.set_window_size(group, size).expect("the group floats");
        let section = serde_json::to_value(StoredToolWindows::of(&layout, true)).expect("a layout is JSON");

        // Act
        let read = StoredToolWindows::read(&section).expect("the layout can be");

        // Assert
        let [kept, given] = [&read, &layout].map(|of| of.floating().first().map(|floating| (floating.window_size, floating.bounds)));
        assert_eq!((kept.map(|(window_size, _)| window_size), kept), (Some(size), given), "{case}");
        assert_eq!(section.pointer("/floating/0/ownWindow").is_some(), size.is_some(), "{case}");
    }
}

/// A share is written with as few digits as it needs, so that people can read the file.
#[test]
fn of_when_the_room_is_shared_should_write_short_shares() {
    // Arrange
    let mut layout = DockLayout::new(0.23);
    layout.add(WINDOWS[0], DockSide::Right);

    // Act
    let section = serde_json::to_value(StoredToolWindows::of(&layout, true)).expect("a layout is JSON");

    // Assert
    let shares = ["/docked/children/0/share", "/docked/children/1/share"].map(|path| section.pointer(path).map(ToString::to_string));
    assert_eq!(shares, [Some("0.77".to_owned()), Some("0.23".to_owned())]);
}

/// Covers DOCK-052 beyond what people write: shares that are too far apart to count with, and more of them than a number can hold.
#[test]
fn read_when_shares_cannot_be_counted_with_should_fail() {
    // Arrange
    let docked = |one: f64, other: f64| {
        let group = json!({ "kind": "group", "windows": ["explorer"] });
        let children = json!([{ "share": one, "node": { "kind": "documents" } }, { "share": other, "node": group }]);
        json!({ "docked": { "kind": "split", "axis": "row", "children": children } })
    };
    let cases: [(&str, Value, bool); 4] = [
        ("usual", docked(3.0, 1.0), true),
        ("one that is nothing beside the other", docked(1.0, 1e-60), false),
        ("too large together", docked(1e308, 1e308), false),
        ("one takes the other away", docked(1.0, -1.0), false),
    ];

    for (case, section, can_be) in cases {
        // Act
        let read = StoredToolWindows::read(&section);

        // Assert
        assert_eq!(read.is_ok(), can_be, "case: {case}, {read:?}");
    }
}

/// A name that stands in no group says nothing, and neither does a last docked place of a window that is docked.
#[test]
fn read_when_a_window_is_named_without_a_place_should_leave_it_out() {
    // Arrange
    let group = json!({ "kind": "group", "windows": ["explorer"], "lastDockedHere": ["explorer", "nowhere"] });
    let children = json!([{ "share": 1, "node": { "kind": "documents" } }, { "share": 1, "node": group }]);
    let section = json!({ "docked": { "kind": "split", "axis": "column", "children": children }, "closed": ["nowhere"] });

    // Act
    let read = StoredToolWindows::read(&section).expect("the layout can be");

    // Assert
    let kept = serde_json::to_string(&StoredToolWindows::of(&read, true)).expect("a layout is JSON");
    assert!(kept.contains("explorer") && !kept.contains("nowhere") && !kept.contains("lastDockedHere"), "{kept}");
}
