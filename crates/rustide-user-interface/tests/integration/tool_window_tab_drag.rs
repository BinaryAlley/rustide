//! Integration tests for dragging the tab of a docked tool window along its row (DOCK-077) and out of it (DOCK-063), and for how far a title bar is pulled
//! before the drag begins (DOCK-026).

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};
use rustide_theme::Theme;
use rustide_user_interface::{CLOSE_TOOL_WINDOW, DockSide, SHOW_TOOL_WINDOW, ToolWindowId};
use serde_json::{Value, json};

use crate::auto_hidden_windows::{FIRST, GroupShell, TOOL_WINDOWS};

/// A dock target that shows during every drag of a tool window.
const TARGET: &str = "dock-target-edge:left";

/// The tabs of the [`TOOL_WINDOWS`].
const TABS: [&str; 3] = ["tool-window-tab-explorer", "tool-window-tab-changes", "tool-window-tab-notes"];

/// Opens the main window with the three tool windows docked as one group at the bottom, with the window `id` in view, and returns where its tab is, too.
///
/// # Errors
///
/// Returns why the windows could not be docked, or that the tab is not drawn.
fn docked_group(context: &mut TestAppContext, id: ToolWindowId) -> Result<(GroupShell, Bounds<Pixels>), String> {
    let mut shell = GroupShell::new(context, DockSide::Bottom, TOOL_WINDOWS.len()).map_err(|error| error.to_string())?;
    shell.run(SHOW_TOOL_WINDOW, id);
    let tab = tab_of(&mut shell, id).ok_or("the tab is not drawn")?;
    Ok((shell, tab))
}

/// Returns where the tab of the window `id` is drawn, if it is.
fn tab_of(shell: &mut GroupShell, id: ToolWindowId) -> Option<Bounds<Pixels>> {
    let (_, name) = TOOL_WINDOWS.into_iter().zip(TABS).find(|((window, ..), _)| *window == id)?;
    shell.window.debug_bounds(name)
}

/// Returns the windows in the order in which their tabs are drawn.
fn drawn_order(shell: &mut GroupShell) -> Vec<ToolWindowId> {
    let mut tabs: Vec<_> = TOOL_WINDOWS.into_iter().filter_map(|(id, ..)| Some((id, f32::from(tab_of(shell, id)?.left())))).collect();
    tabs.sort_by(|(_, one), (_, other)| one.total_cmp(other));
    tabs.into_iter().map(|(id, _)| id).collect()
}

/// Returns the windows of the group in the order that the layout has.
fn kept_order(shell: &GroupShell) -> Option<Vec<ToolWindowId>> {
    shell.window.read(|app| shell.docking.read(app).layout().group_of(FIRST).map(|group| group.windows.clone()))
}

/// Returns whether a drag of a tool window goes on.
fn is_dragging(shell: &mut GroupShell) -> bool {
    shell.window.debug_bounds(TARGET).is_some()
}

/// Returns the windows whose content is drawn in the main window.
fn in_view(shell: &mut GroupShell) -> Vec<ToolWindowId> {
    shell.contents().into_iter().map(|(id, _)| id).collect()
}

/// Returns the windows of each floating group, and the bounds of the first one, as agents read them.
fn floating(shell: &GroupShell) -> (Vec<Vec<ToolWindowId>>, Option<Bounds<Pixels>>) {
    shell.window.read(|app| {
        let layout = shell.docking.read(app).layout();
        let groups = layout.floating().iter().map(|floating| floating.group.windows.clone()).collect();
        let bounds = layout.floating().first().map(|floating| floating.bounds);
        (groups, bounds.map(|place| Bounds::new(point(px(place.x), px(place.y)), gpui::size(px(place.width), px(place.height)))))
    })
}

/// Covers DOCK-026: a press on the title bar with a move of up to 4 px drags nothing, and with the fifth pixel the drag begins, in every direction.
#[test]
fn simulate_mouse_move_when_the_title_bar_is_pulled_should_begin_the_drag_with_the_fifth_pixel() {
    for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (mut shell, _tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
        let title = shell.window.debug_bounds("tool-window-title-text").expect("the title bar is drawn").center();
        let pulled = |distance: f32| title + point(px(x * distance), px(y * distance));

        // Act
        shell.press(title);
        shell.drag_to(pulled(4.0));
        shell.drag_to(pulled(4.0));
        let after_four = is_dragging(&mut shell);
        shell.drag_to(pulled(5.0));
        shell.drag_to(pulled(5.0));

        // Assert
        assert_eq!((after_four, is_dragging(&mut shell)), (false, true), "({x}, {y})");
    }
}

/// Covers DOCK-063: nothing comes out while the pointer is on the row of tabs or up to 20 px from it, and nothing has changed when it is let go there. Farther
/// away the drag has begun, and Esc leaves everything as it was.
#[test]
fn simulate_mouse_move_when_a_tab_is_pulled_should_begin_the_drag_beyond_20_pixels_from_the_row_of_tabs() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let before = shell.docking_state();
    let above = |distance: f32| point(tab.center().x, tab.top() - px(distance));
    let along = point(tab.right() + px(200.0), tab.center().y);

    // Act
    shell.press(tab.center());
    let mut near = Vec::new();
    for position in [along, above(19.0), above(19.0)] {
        shell.drag_to(position);
        near.push(is_dragging(&mut shell));
    }
    shell.release(above(19.0));
    let released_near = shell.docking_state();
    shell.press(tab.center());
    shell.drag_to(above(22.0));
    shell.drag_to(above(22.0));
    let is_dragging_far = is_dragging(&mut shell);
    shell.window.simulate_keystrokes("escape");
    shell.window.run_until_parked();
    let is_dragging_after_escape = is_dragging(&mut shell);
    shell.release(above(22.0));

    // Assert
    assert_eq!(near, [false, false, false]);
    assert_eq!((is_dragging_far, is_dragging_after_escape), (true, false));
    let layout = |state: &Value| state.pointer("/layout").cloned().unwrap_or_default();
    assert_eq!([layout(&released_near), layout(&shell.docking_state())], [layout(&before), layout(&before)]);
}

/// Covers DOCK-063 with DOCK-043: dropped away from every target only the window of the tab floats, at the size of its pane and with the tab's place under the
/// pointer, so it hangs above it. The others stay, with the one after it in view, or the one before it when it was the last.
#[test]
fn simulate_mouse_up_when_a_tab_is_dropped_away_from_the_targets_should_float_its_window_alone() {
    let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    for (id, next) in [(first, second), (second, third), (third, second)] {
        // Arrange
        let mut context = TestAppContext::single();
        let (mut shell, tab) = docked_group(&mut context, id).expect("the windows can be docked");
        let docked_at = shell.contents().first().map(|(_, bounds)| *bounds).expect("the window is drawn");
        let origin = shell.window.update(|window, _| window.bounds().origin);
        let drop: Point<Pixels> = point(px(30.0), px(120.0));

        // Act
        shell.press(tab.center());
        shell.drag_to(drop);
        shell.drag_to(drop);
        shell.release(drop);

        // Assert
        let (groups, bounds) = floating(&shell);
        let bounds = bounds.expect("a window floats");
        assert_eq!(groups, [vec![id]], "{id}: it floats alone");
        assert_eq!(in_view(&mut shell), [next], "{id}: the window in view after it");
        assert!((bounds.size.width - docked_at.size.width).abs() < px(4.0) && bounds.size.height > docked_at.size.height, "{id}: {bounds:?}, {docked_at:?}");
        let pointer = origin + drop;
        let strip = px(Theme::dark().metrics.tab_strip_height.get());
        assert!(bounds.contains(&pointer) && pointer.y > bounds.bottom() - strip, "{id}: {bounds:?} does not hang above {pointer:?}");
    }
}

/// Covers DOCK-063 with DOCK-026: a tab that is not in front takes its own window out, and dropped on a target only that one docks there.
#[test]
fn simulate_mouse_up_when_a_tab_in_the_back_is_dropped_on_a_target_should_dock_its_window_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, _tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, last] = TOOL_WINDOWS.map(|(id, ..)| id);
    let tab = tab_of(&mut shell, last).expect("the tab is drawn").center();

    // Act
    shell.press(tab);
    shell.drag_to(point(px(30.0), px(120.0)));
    shell.drag_to(point(px(30.0), px(120.0)));
    let target = shell.window.debug_bounds(TARGET).expect("the target shows").center();
    shell.drag_to(target);
    shell.release(target);

    // Assert
    let groups = shell.window.read(|app| {
        let layout = shell.docking.read(app).layout();
        [last, FIRST].map(|id| layout.group_of(id).map(|group| group.windows.clone()))
    });
    assert_eq!(groups, [Some(vec![last]), Some(vec![FIRST, second])]);
    assert_eq!(in_view(&mut shell), [FIRST, last], "the window in front stays in front");
    assert_eq!(shell.docking_state().pointer("/layout/floating"), Some(&json!([])));
}

/// Covers DOCK-077 with DOCK-063: a tab that was pulled out is moved along its own row again once the pointer is back there, without a preview, and dropping it
/// changes its place among the others.
#[test]
fn simulate_mouse_up_when_a_tab_is_dropped_on_its_own_row_should_move_it_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let behind = tab_of(&mut shell, third).expect("the last tab is drawn");
    let end = point(behind.right() + px(5.0), behind.center().y);
    let away = point(tab.center().x, tab.top() - px(40.0));

    // Act
    shell.press(tab.center());
    shell.drag_to(away);
    shell.drag_to(end);
    shell.drag_to(end);
    let shown = (drawn_order(&mut shell), is_dragging(&mut shell), shell.window.debug_bounds("drop-preview-tab"));
    shell.release(end);

    // Assert
    let tabs = shell.window.read(|app| shell.docking.read(app).layout().group_of(FIRST).map(|group| group.windows.clone()));
    assert_eq!(shown, (vec![second, third, FIRST], false, None), "the tab is not shown at its place");
    assert_eq!((tabs, in_view(&mut shell)), (Some(vec![second, third, FIRST]), vec![FIRST]));
}

/// Covers DOCK-075: the title bar of the dragged window is no target, so a short pull on it still floats a window that is alone in its pane.
#[test]
fn simulate_mouse_up_when_a_window_is_let_go_on_its_own_title_bar_should_float_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Bottom, 1).expect("the window can be docked");
    let title = shell.window.debug_bounds("tool-window-title-text").expect("the title bar is drawn").center();
    let pulled = title + point(px(12.0), px(0.0));

    // Act
    shell.press(title);
    shell.drag_to(pulled);
    shell.drag_to(pulled);
    let has_preview = shell.window.debug_bounds("drop-preview").is_some();
    shell.release(pulled);

    // Assert
    assert!(!has_preview, "the title bar of the window is a target for itself");
    assert_eq!(floating(&shell).0, [vec![FIRST]]);
}

/// Covers DOCK-077: a tab in the back comes into view and stands in the place of the tab that the pointer comes onto, while it moves. The state says so, no
/// guides show, and the layout has the order once the tab is let go.
#[test]
fn simulate_mouse_move_when_a_tab_comes_onto_another_should_change_places_with_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, first_tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let start = tab_of(&mut shell, second).expect("the tab is drawn").center();
    let group = shell.window.read(|app| shell.docking.read(app).layout().group_of(FIRST).map(|found| found.id.0)).expect("it is docked");

    // Act
    shell.press(start);
    shell.drag_to(first_tab.center());
    shell.drag_to(first_tab.center());
    let during = (drawn_order(&mut shell), kept_order(&shell), in_view(&mut shell), is_dragging(&mut shell));
    let state = shell.docking_state();
    shell.release(first_tab.center());

    // Assert
    let expected = vec![second, FIRST, third];
    assert_eq!(during, (expected.clone(), Some(vec![FIRST, second, third]), vec![second], false));
    let drag = json!({ "toolWindows": [second.as_str()], "target": format!("group:{group}:tab:0"), "preview": null });
    assert_eq!((state.get("drag"), shell.docking_state().get("drag")), (Some(&drag), Some(&Value::Null)));
    assert_eq!((kept_order(&shell), drawn_order(&mut shell), in_view(&mut shell)), (Some(expected.clone()), expected, vec![second]));
}

/// Covers DOCK-077 with DOCK-059: Esc puts the tab back, and its window stays in view. A press with hardly a move is a click.
#[test]
fn simulate_keystrokes_when_escape_is_pressed_should_put_the_tab_back() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, first_tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let [start, on_the_last] = [second, third].map(|id| tab_of(&mut shell, id).expect("the tab is drawn").center());

    // Act
    shell.press(start);
    shell.drag_to(on_the_last);
    shell.drag_to(on_the_last);
    let during = drawn_order(&mut shell);
    shell.window.simulate_keystrokes("escape");
    shell.window.run_until_parked();
    let after_escape = (drawn_order(&mut shell), in_view(&mut shell));
    shell.release(on_the_last);
    shell.press(first_tab.center());
    shell.drag_to(first_tab.center() + point(px(2.0), px(0.0)));
    shell.release(first_tab.center() + point(px(2.0), px(0.0)));

    // Assert
    let unchanged = vec![FIRST, second, third];
    assert_eq!((during, after_escape), (vec![FIRST, third, second], (unchanged.clone(), vec![second])));
    assert_eq!((kept_order(&shell), in_view(&mut shell)), (Some(unchanged), vec![FIRST]));
}

/// Covers DOCK-077: when a window of the group closes during the drag, the drag is over, and letting the tab go changes nothing.
#[test]
fn simulate_mouse_up_when_a_window_of_the_group_has_closed_should_keep_the_order() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let goal = tab_of(&mut shell, third).expect("the tab is drawn").center();

    // Act
    shell.press(tab.center());
    shell.drag_to(goal);
    shell.run(CLOSE_TOOL_WINDOW, second);
    let state = shell.docking_state();
    shell.release(goal);

    // Assert
    assert_eq!(state.get("drag"), Some(&Value::Null));
    assert_eq!((drawn_order(&mut shell), kept_order(&shell)), (vec![FIRST, third], Some(vec![FIRST, second, third])));
}

/// Covers DOCK-077 with DOCK-027: with Ctrl held, a window that was pulled out by its tab stays pulled out over its own row, and is dropped there to float.
#[test]
fn simulate_mouse_move_when_control_is_held_over_the_own_row_should_not_move_the_tab() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let goal = tab_of(&mut shell, third).expect("the tab is drawn").center();
    shell.press(tab.center());
    shell.drag_to(tab.center() - point(px(0.0), px(60.0)));

    // Act
    shell.window.simulate_mouse_move(goal, Some(MouseButton::Left), Modifiers::control());
    shell.window.run_until_parked();
    let during = drawn_order(&mut shell);
    shell.window.simulate_mouse_up(goal, MouseButton::Left, Modifiers::control());
    shell.window.run_until_parked();

    // Assert
    assert_eq!((during, floating(&shell).0), (vec![FIRST, second, third], vec![vec![FIRST]]));
}

/// Covers DOCK-074: a window that is dragged by its title bar can be dropped on the row of its own pane, with a preview, which changes the place of its tab.
#[test]
fn simulate_mouse_up_when_a_title_bar_is_dropped_on_the_own_row_should_move_the_tab_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let (mut shell, _tab) = docked_group(&mut context, FIRST).expect("the windows can be docked");
    let [_, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
    let title = shell.window.debug_bounds("tool-window-title-text").expect("the title bar is drawn").center();
    let last = tab_of(&mut shell, third).expect("the last tab is drawn");
    let end = point(last.right() + px(5.0), last.center().y);

    // Act
    shell.press(title);
    shell.drag_to(title - point(px(0.0), px(40.0)));
    shell.drag_to(end);
    let has_preview = shell.window.debug_bounds("drop-preview-tab").is_some();
    shell.release(end);

    // Assert
    assert!(has_preview, "the place of the tab does not show");
    assert_eq!((kept_order(&shell), in_view(&mut shell)), (Some(vec![second, third, FIRST]), vec![FIRST]));
}
