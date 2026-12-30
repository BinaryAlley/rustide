//! Integration tests for floating tool windows as panels inside the main window, moved, resized and docked with the mouse (DOCK-070 with DOCK-013 to DOCK-016,
//! DOCK-026, DOCK-027, DOCK-043, DOCK-055 and DOCK-056).

use std::fs;

use gpui::{Modifiers, Pixels, Point, point, px};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, DOCK, DOCK_TOOL_WINDOW, DockSide, DockTarget, FLOAT, GroupPosition, POSITION_MENU, RESET_WINDOW_LAYOUT, SHOW_TOOL_WINDOW,
    ToolWindowArrangement,
};
use serde_json::json;

use crate::{
    dock_guides::refusal_of,
    file_command_shell::{EXPLORER, OUTPUT},
    layout_shell::{FILE, file_in},
    panel_shell::{PAD, PanelShell},
};

/// The area that the dragged window would take.
const PREVIEW: &str = "drop-preview";

/// The four sides.
const SIDES: [DockSide; 4] = [DockSide::Left, DockSide::Top, DockSide::Right, DockSide::Bottom];

/// The arrangement of a feature.
const DEBUGGING: ToolWindowArrangement = ToolWindowArrangement { name: "debugging", opens: &[] };

/// Returns the height of a title bar with the border line above it.
fn title_bar() -> Pixels {
    let metrics = Theme::dark().metrics;
    px(metrics.tool_window_title_height.get() + metrics.pane_border_width.get())
}

/// Covers DOCK-070: the panel is drawn in the main window with the content of the tool window, there is no other window of the desktop, and the focus stays.
#[test]
fn render_when_a_tool_window_floats_should_draw_it_as_a_panel_in_the_main_window() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    let windows_before = shell.window_count();

    // Act
    shell.float(PAD, ("400", "200"));

    // Assert
    let (panel, content) = (shell.panel(PAD).expect("there is a panel"), shell.drawn(PAD.as_str()).expect("the content is drawn"));
    assert_eq!((shell.window_count(), shell.place(PAD)), (windows_before, Some([400.0, 200.0, 300.0, 200.0])));
    assert!(panel.contains(&content.origin) && content.top() >= panel.top() + title_bar() && content.bottom() < panel.bottom(), "{content:?} in {panel:?}");
    assert!(shell.has_focus(PAD), "the focus is elsewhere");
}

/// Covers DOCK-070 and DOCK-026: the title bar moves the panel from the fifth pixel on, with the guides in the main window, and the layout has the place then.
#[test]
fn render_when_the_title_bar_is_dragged_should_move_the_panel_with_the_guides_shown() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let (title, windows_before) = (shell.title(PAD), shell.window_count());

    // Act
    shell.press(title);
    shell.move_to(title + point(px(4.0), px(0.0)), Modifiers::none());
    let at_first = (shell.place(PAD), shell.has_guides());
    shell.move_to(title + point(px(60.0), px(30.0)), Modifiers::none());
    let on_the_way = (shell.place(PAD), shell.has_guides(), shell.window_count());
    shell.release(title + point(px(60.0), px(30.0)), Modifiers::none());

    // Assert
    let moved = Some([460.0, 230.0, 300.0, 200.0]);
    assert_eq!(at_first, (Some([400.0, 200.0, 300.0, 200.0]), false));
    assert_eq!(on_the_way, (moved, true, windows_before));
    assert_eq!((shell.place(PAD), shell.has_guides()), (moved, false));
    assert_eq!((shell.state("/layout/floating/0/bounds/x"), shell.state("/layout/floating/0/bounds/y")), (460.0.into(), 230.0.into()));
}

/// Covers DOCK-070 with DOCK-013 to DOCK-016 and DOCK-056: the panel docks at each kind of guide, floats again and docks again.
#[test]
fn render_when_the_panel_is_dropped_on_a_guide_should_dock_it_there() {
    let edges = SIDES.map(DockTarget::MainWindowEdge);
    let beside_documents = SIDES.map(|side| DockTarget::Documents(GroupPosition::Outside(side)));
    let mut shell = PanelShell::new().expect("the main window can be opened");
    for target in edges.into_iter().chain(beside_documents) {
        // Arrange
        shell.float(PAD, ("400", "200"));
        let title = shell.title(PAD);
        let over_documents = shell.drawn("document-area").expect("the documents are drawn").center();
        shell.press(title);
        shell.move_to(over_documents, Modifiers::none());
        let position = shell.target(target);
        shell.move_to(position, Modifiers::none());
        let preview = shell.drawn(PREVIEW).unwrap_or_else(|| panic!("{target}: there is no preview"));

        // Act
        shell.release(position, Modifiers::none());

        // Assert
        let content = shell.drawn(PAD.as_str()).unwrap_or_else(|| panic!("{target}: the pad is not drawn"));
        assert_eq!((shell.is_floating(PAD), shell.panel(PAD), shell.has_guides()), (false, None, false), "{target}");
        assert!(preview.dilate(px(40.0)).contains(&content.center()), "{target}: the pad is at {content:?}, the preview was at {preview:?}");
        assert!(shell.has_focus(PAD), "{target}: the focus is elsewhere");
    }
}

/// Covers DOCK-070 with DOCK-013 for the targets over a pane of tool windows.
#[test]
fn render_when_the_panel_is_dropped_over_tool_windows_should_join_or_split_their_pane() {
    for position in [GroupPosition::Center, GroupPosition::Inside(DockSide::Top), GroupPosition::Outside(DockSide::Left)] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let group = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group_of(EXPLORER).map(|found| found.id)).expect("it is docked");
        let (title, explorer) = (shell.title(PAD), shell.drawn(EXPLORER.as_str()).expect("the explorer is drawn"));
        shell.press(title);
        shell.move_to(explorer.center(), Modifiers::none());
        let place = shell.target(DockTarget::Group { group, position });

        // Act
        shell.move_to(place, Modifiers::none());
        shell.release(place, Modifiers::none());

        // Assert
        let joined = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group_of(PAD).map(|found| found.id)) == Some(group);
        assert_eq!((shell.is_floating(PAD), joined), (false, position == GroupPosition::Center), "{position:?}");
    }
}

/// Covers DOCK-074 and DOCK-075 for a panel inside the main window: it docks onto the title bar of a pane with one window and onto a row of tabs.
#[test]
fn render_when_the_panel_is_dropped_on_the_tabs_of_a_pane_should_join_it_there() {
    for has_tabs in [false, true] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let group = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group_of(EXPLORER).map(|found| found.id)).expect("it is docked");
        let target = format!("group:{}:{}", group.0, if has_tabs { "center" } else { "outside:bottom" });
        shell.run(DOCK_TOOL_WINDOW, OUTPUT, &[("target", target.as_str())]);
        shell.window.run_until_parked();
        let goal = if has_tabs { "tool-window-tab-explorer" } else { "tool-window-title-explorer" };
        let goal = shell.drawn(goal).expect("the target is drawn");
        let position = if has_tabs { point(goal.left() + px(1.0), goal.center().y) } else { goal.center() };
        let title = shell.title(PAD);
        shell.press(title);

        // Act
        shell.move_to(position, Modifiers::none());
        let has_preview = shell.drawn("drop-preview-tab").is_some();
        shell.release(position, Modifiers::none());

        // Assert
        let tabs = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group(group).map(|found| found.windows.clone()));
        let expected = if has_tabs { vec![PAD, EXPLORER, OUTPUT] } else { vec![EXPLORER, PAD] };
        assert_eq!((has_preview, tabs, shell.is_floating(PAD)), (true, Some(expected), false), "with tabs: {has_tabs}");
    }
}

/// Covers DOCK-070 with DOCK-056 and DOCK-027: a target that is not implemented says so, Ctrl hides the guides, also while the pointer rests, and in both cases
/// the panel stays where it was dropped.
#[test]
fn render_when_the_panel_is_dropped_where_nothing_docks_should_leave_it_there() {
    let center = DockTarget::Documents(GroupPosition::Center);
    for (target, is_control_held) in [(center, false), (DockTarget::MainWindowEdge(DockSide::Left), true)] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let (title, before) = (shell.title(PAD), shell.panel(PAD).expect("there is a panel"));
        let over_documents = shell.drawn("document-area").expect("the documents are drawn").center();
        shell.shell.set_status("untouched");
        shell.press(title);
        shell.move_to(over_documents, Modifiers::none());
        let position = shell.target(target);
        shell.move_to(position, Modifiers::none());
        let modifiers = if is_control_held { Modifiers::control() } else { Modifiers::none() };

        // Act
        shell.window.simulate_modifiers_change(modifiers);
        shell.window.run_until_parked();
        let has_guides = shell.has_guides();
        shell.release(position, modifiers);

        // Assert
        let after = shell.panel(PAD).map(|panel| panel.origin);
        let highest = point(px(0.0), px(0.0));
        let expected = (before.origin + (position - title)).max(&highest);
        assert_eq!((has_guides, shell.has_guides()), (!is_control_held, false), "{target}");
        assert_eq!((shell.is_floating(PAD), after), (true, Some(expected)), "{target}");
        assert_eq!(shell.shell.status(), if is_control_held { "untouched" } else { refusal_of(target) }, "{target}");
    }
}

/// Covers DOCK-070 with DOCK-059: Esc takes a move and a change of the size back, and nothing docks.
#[test]
fn render_when_escape_is_pressed_during_a_drag_should_put_the_panel_back() {
    for (name, offset) in [("the title bar", point(px(40.0), px(12.0))), ("a corner", point(px(298.0), px(198.0)))] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let before = shell.place(PAD);
        let start = point(px(400.0), px(200.0)) + offset;
        shell.press(start);
        shell.move_to(start + point(px(50.0), px(50.0)), Modifiers::none());
        let during = shell.place(PAD);

        // Act
        shell.press_keys("escape");
        let after_escape = (shell.place(PAD), shell.has_guides());
        shell.release(start + point(px(50.0), px(50.0)), Modifiers::none());

        // Assert
        assert_ne!(during, before, "{name}");
        assert_eq!((after_escape, shell.place(PAD)), ((before, false), before), "{name}");
        assert!(shell.is_floating(PAD) && shell.has_focus(PAD), "{name}: Esc did something else, too");
    }
}

/// Covers DOCK-070 with DOCK-043: a docked window that is dropped away from every target becomes a panel under the pointer with the size of its pane, with its
/// title bar inside the main window.
#[test]
fn render_when_a_docked_window_is_dropped_away_from_the_targets_should_make_it_a_panel_there() {
    for end in [point(px(700.0), px(260.0)), point(px(1_390.0), px(890.0))] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        let content = shell.drawn(PAD.as_str()).expect("the pad is drawn");
        let title = point(content.left() + px(40.0), content.top() - px(10.0));

        // Act
        shell.press(title);
        shell.move_to(end, Modifiers::control());
        shell.release(end, Modifiers::control());

        // Assert
        let panel = shell.panel(PAD).expect("the pad has a panel");
        assert!((panel.size.width - content.size.width).abs() < px(4.0), "{panel:?} is not as wide as {content:?}");
        assert!(panel.contains(&end), "{panel:?} is not under the pointer at {end:?}");
        assert!(panel.right() <= px(1_400.0) && panel.top() + title_bar() <= px(900.0), "{panel:?} is out of reach");
        assert_eq!(shell.state("/layout/floating/0/bounds/x").as_f64(), Some(f64::from(f32::from(panel.left()))));
    }
}

/// Covers DOCK-070: each border and each corner resizes the panel while the pointer moves, and the opposite ones stay.
#[test]
fn render_when_a_border_is_dragged_should_resize_the_panel() {
    // The panel is at 400, 200 and is 300 wide and 200 high.
    let cases = [
        ("left", (1.0, 100.0), [420.0, 200.0, 280.0, 200.0]),
        ("right", (299.0, 100.0), [400.0, 200.0, 320.0, 200.0]),
        ("top", (150.0, 1.0), [400.0, 210.0, 300.0, 190.0]),
        ("bottom", (150.0, 199.0), [400.0, 200.0, 300.0, 210.0]),
        ("top left", (1.0, 1.0), [420.0, 210.0, 280.0, 190.0]),
        ("top right", (299.0, 1.0), [400.0, 210.0, 320.0, 190.0]),
        ("bottom left", (1.0, 199.0), [420.0, 200.0, 280.0, 210.0]),
        ("bottom right", (299.0, 199.0), [400.0, 200.0, 320.0, 210.0]),
    ];
    for (name, (x, y), expected) in cases {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let start = point(px(400.0 + x), px(200.0 + y));
        let end = start + point(px(20.0), px(10.0));

        // Act
        shell.press(start);
        shell.move_to(end, Modifiers::none());
        let during = (shell.place(PAD), shell.has_guides());
        shell.release(end, Modifiers::none());

        // Assert
        assert_eq!((during, shell.place(PAD)), ((Some(expected), false), Some(expected)), "{name}");
        assert_eq!(shell.state("/layout/floating/0/bounds/width").as_f64(), Some(f64::from(expected[2])), "{name}");
    }
}

/// Covers DOCK-070: a panel is never smaller than its title bar needs.
#[test]
fn render_when_a_corner_is_dragged_over_the_opposite_one_should_keep_the_least_size() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    let metrics = Theme::dark().metrics;

    // Act
    shell.drag(point(px(401.0), px(201.0)), point(px(1_200.0), px(800.0)));

    // Assert
    let panel = shell.panel(PAD).expect("there is a panel");
    assert_eq!((panel.right(), panel.bottom()), (px(700.0), px(400.0)));
    assert_eq!((panel.size.width, panel.size.height), (px(metrics.floating_panel_smallest_width.get()), px(metrics.slid_out_smallest_size.get())));
}

/// Covers DOCK-070: the title bar cannot leave the main window, however far the pointer goes.
#[test]
fn render_when_the_panel_is_dragged_out_of_the_main_window_should_keep_its_title_bar_inside() {
    for end in [point(px(-500.0), px(-500.0)), point(px(5_000.0), px(5_000.0))] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let title = shell.title(PAD);

        // Act
        shell.drag(title, end);

        // Assert
        let panel = shell.panel(PAD).expect("there is a panel");
        assert!(panel.left() >= px(0.0) && panel.top() >= px(0.0) && panel.right() <= px(1_400.0) && panel.top() + title_bar() <= px(900.0), "{panel:?}");
        assert!(shell.is_floating(PAD));
    }
}

/// Covers DOCK-070: in a smaller main window the panel moves inward and shrinks, and it is back once there is room. A move across changes only what was moved.
#[test]
fn render_when_the_main_window_gets_smaller_should_keep_the_panel_in_reach_and_its_own_place() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("1000", "600"));

    // Act
    shell.resize(250.0, 300.0);
    let in_the_small_one = shell.panel(PAD).expect("there is a panel");
    shell.resize(1_400.0, 900.0);
    let back = shell.place(PAD);
    shell.resize(800.0, 900.0);
    let title = shell.title(PAD);
    shell.drag(title, title - point(px(0.0), px(100.0)));
    shell.resize(1_400.0, 900.0);

    // Assert
    assert!(in_the_small_one.left() >= px(0.0) && in_the_small_one.right() <= px(250.0), "{in_the_small_one:?}");
    assert!(in_the_small_one.top() + title_bar() <= px(300.0), "{in_the_small_one:?}");
    assert_eq!(back, Some([1_000.0, 600.0, 300.0, 200.0]));
    assert_eq!(shell.place(PAD), Some([1_000.0, 500.0, 300.0, 200.0]));
}

/// Covers DOCK-070: what is below a panel hears neither a press nor the wheel, a docked tool window as little as another panel.
#[test]
fn render_when_the_mouse_is_used_on_a_panel_should_keep_it_from_what_is_below() {
    for is_pad_floating in [false, true] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        if is_pad_floating {
            shell.float(PAD, ("400", "200"));
        }
        let pad = shell.drawn(PAD.as_str()).expect("the pad is drawn");
        let (x, y) = (f32::from(pad.left()).to_string(), f32::from(pad.top()).to_string());
        let inside = pad.origin + point(px(30.0), px(60.0));
        shell.click(inside);
        shell.turn_wheel(inside);
        let before = shell.heard();
        shell.float(EXPLORER, (&x, &y));

        // Act
        shell.click(inside);
        shell.turn_wheel(inside);
        let title = shell.title(EXPLORER);
        shell.click(title);
        shell.turn_wheel(title);

        // Assert
        assert_eq!((before.presses, before.turns), (1, 1), "floating: {is_pad_floating}");
        assert_eq!(shell.heard(), before, "floating: {is_pad_floating}");
        assert!(shell.has_focus(EXPLORER), "floating: {is_pad_floating}");
    }
}

/// Covers DOCK-070: a press anywhere on a panel, on its content, its title bar or its border, puts it in front of the others.
#[test]
fn render_when_a_panel_is_pressed_should_put_it_in_front() {
    for (name, offset) in [("the content", (30.0, 100.0)), ("the title bar", (40.0, 12.0)), ("the border", (1.0, 100.0))] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        shell.float(EXPLORER, ("500", "250"));
        let covered = point(px(520.0), px(300.0));
        let order_before = shell.order();
        shell.click(covered);
        let heard_before = shell.heard();

        // Act
        shell.click(point(px(400.0 + offset.0), px(200.0 + offset.1)));

        // Assert
        let order = shell.order();
        shell.click(covered);
        assert_eq!((order_before, order), (vec![PAD, EXPLORER], vec![EXPLORER, PAD]), "{name}");
        assert!(shell.heard().presses > heard_before.presses, "{name}: the pad is still covered");
    }
}

/// Covers DOCK-070 with DOCK-055: a panel that is closed or docked while it is dragged ends the drag.
#[test]
fn render_when_the_dragged_panel_is_gone_should_end_the_drag() {
    for command in [CLOSE_TOOL_WINDOW, DOCK] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let title = shell.title(PAD);
        let end = title + point(px(60.0), px(60.0));
        shell.press(title);
        shell.move_to(end, Modifiers::none());
        let shown_during_drag = shell.has_guides();

        // Act
        let outcome = shell.run(command, PAD, &[]);
        let has_guides = shell.has_guides();
        let after = shell.state("/layout");
        shell.move_to(end + point(px(10.0), px(10.0)), Modifiers::none());
        shell.release(end, Modifiers::none());

        // Assert
        assert_eq!((outcome, shown_during_drag, has_guides, shell.has_guides()), (CommandOutcome::Completed, true, false, false), "{command}");
        assert_eq!((shell.panel(PAD), shell.state("/layout")), (None, after), "{command}");
    }
}

/// Covers DOCK-070 with DOCK-036: Reset Window Layout docks what floated, and there is no panel left.
#[test]
fn render_when_the_layout_is_reset_should_have_no_panel() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    shell.float(OUTPUT, ("500", "300"));
    let had_panels = [PAD, OUTPUT].map(|id| shell.panel(id).is_some());

    // Act
    let outcome = shell.shell.run(RESET_WINDOW_LAYOUT.as_str(), &[]);

    // Assert
    assert_eq!((outcome, had_panels), (CommandOutcome::Completed, [true, true]));
    assert_eq!([PAD, OUTPUT].map(|id| (shell.is_floating(id), shell.panel(id))), [(false, None), (false, None)]);
}

/// Covers DOCK-070 with DOCK-029: Ctrl + double-click on the title bar docks the panel where it was, and on the docked one makes it float again.
#[test]
fn render_when_the_title_bar_is_double_clicked_with_control_should_dock_and_float() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    let docked_before = shell.drawn(PAD.as_str());
    shell.run(FLOAT, PAD, &[]);
    let double_click = |clicked: &mut PanelShell, position: Point<Pixels>| {
        clicked.window.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position,
            modifiers: Modifiers::control(),
            click_count: 2,
            first_mouse: false,
        });
        clicked.release(position, Modifiers::control());
    };

    // Act
    let title = shell.title(PAD);
    double_click(&mut shell, title);
    let docked = shell.drawn(PAD.as_str());
    let docked_title = docked.expect("the pad is drawn").origin + point(px(40.0), px(-10.0));
    double_click(&mut shell, docked_title);

    // Assert
    assert_eq!(docked, docked_before);
    assert!(shell.is_floating(PAD) && shell.panel(PAD).is_some());
}

/// Covers DOCK-070 with DOCK-049: places, sizes and the order of the panels are the same after a restart.
#[test]
fn render_when_rustide_starts_again_should_have_the_panels_where_they_were() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let mut first = PanelShell::with_layout(Some(folder.path())).expect("the main window can be opened");
    first.float(PAD, ("400", "200"));
    first.float(EXPLORER, ("500", "300"));
    let title = first.title(PAD);
    first.drag(title, title + point(px(30.0), px(40.0)));
    first.shell.settle();

    // Act
    let mut second = PanelShell::with_layout(Some(folder.path())).expect("the main window can be opened");

    // Assert
    assert_eq!((second.order(), first.order()), (vec![EXPLORER, PAD], vec![EXPLORER, PAD]));
    assert_eq!([second.place(PAD), second.place(EXPLORER)], [Some([430.0, 240.0, 300.0, 200.0]), Some([500.0, 300.0, 300.0, 200.0])]);
}

/// Covers DOCK-070 with DOCK-051: a layout with floating windows of another desktop, or without their places, opens with panels inside the main window. It is
/// kept as it was until the user moves something.
#[test]
fn render_when_the_layout_is_from_another_desktop_should_have_its_floating_windows_inside() {
    let places = [
        ("another monitor", json!({ "windows": ["pad"], "x": 4_200, "y": 2_100, "width": 300, "height": 200, "monitor": "gone" })),
        ("above and left of all", json!({ "windows": ["pad"], "x": -3_000, "y": -900, "width": 300, "height": 200, "monitor": "gone" })),
        ("an older version under Wayland", json!({ "windows": ["pad"], "width": 300, "height": 200 })),
    ];
    for (name, place) in places {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let layout = json!({ "format": 1, "toolWindows": { "docked": { "kind": "documents" }, "floating": [place] } });
        fs::write(folder.path().join(FILE), layout.to_string()).expect("the file can be written");

        // Act
        let mut shell = PanelShell::with_layout(Some(folder.path())).expect("the main window can be opened");

        // Assert
        let panel = shell.panel(PAD).unwrap_or_else(|| panic!("{name}: there is no panel"));
        assert_eq!((shell.window_count(), panel.size.width, panel.size.height), (1, px(300.0), px(200.0)), "{name}");
        assert!(
            panel.left() >= px(0.0) && panel.right() <= px(1_400.0) && panel.top() >= px(0.0) && panel.top() + title_bar() <= px(900.0),
            "{name}: {panel:?}"
        );
        let monitor = file_in(folder.path()).pointer("/toolWindows/floating/0/monitor").cloned();
        assert_eq!(monitor, layout.pointer("/toolWindows/floating/0/monitor").cloned(), "{name}");
        let title = shell.title(PAD);
        shell.drag(title, point(px(300.0), px(300.0)));
        shell.shell.settle();
        assert_eq!(file_in(folder.path()).pointer("/toolWindows/floating/0/monitor"), None, "{name}: the panel still counts on a monitor");
        assert_eq!(shell.run(SHOW_TOOL_WINDOW, PAD, &[]), CommandOutcome::Completed, "{name}");
    }
}

/// Covers DOCK-070: a tool window that is slid into view lies below a panel.
#[test]
fn render_when_a_window_is_slid_into_view_should_draw_the_panel_above_it() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("1050", "300"));
    shell.run(AUTO_HIDE, OUTPUT, &[]);
    shell.run(SHOW_TOOL_WINDOW, OUTPUT, &[]);
    let (slid_out, pad) = (shell.drawn(OUTPUT.as_str()).expect("the output is slid out"), shell.drawn(PAD.as_str()).expect("the pad is drawn"));
    let common = slid_out.intersect(&pad);

    // Act
    shell.click(common.center());

    // Assert
    assert!(common.size.width > px(0.0) && common.size.height > px(0.0), "{slid_out:?} and {pad:?} do not overlap");
    assert_eq!((shell.heard().presses, shell.has_focus(PAD)), (1, true));
}

/// Covers DOCK-070 with DOCK-064: a switch of the arrangement ends a move and a change of the size without a change, and the panel can be moved again after it.
#[test]
fn render_when_the_arrangement_changes_during_a_drag_should_end_it_and_allow_the_next_one() {
    for (name, offset) in [("the title bar", point(px(40.0), px(12.0))), ("a corner", point(px(298.0), px(198.0)))] {
        // Arrange
        let mut shell = PanelShell::new().expect("the main window can be opened");
        shell.float(PAD, ("400", "200"));
        let before = shell.place(PAD);
        let start = point(px(400.0), px(200.0)) + offset;
        shell.press(start);
        shell.move_to(start + point(px(50.0), px(50.0)), Modifiers::none());

        // Act
        shell.switch(DEBUGGING, true);
        let after_switch = (shell.place(PAD), shell.has_guides());
        shell.move_to(start + point(px(60.0), px(60.0)), Modifiers::none());
        shell.release(start + point(px(60.0), px(60.0)), Modifiers::none());
        let after_release = shell.place(PAD);
        let title = shell.title(PAD);
        shell.press(title);
        shell.move_to(title + point(px(50.0), px(50.0)), Modifiers::none());
        let is_followed = shell.has_guides();
        shell.release(title + point(px(50.0), px(50.0)), Modifiers::none());

        // Assert
        assert_eq!((after_switch, after_release), ((before, false), before), "{name}");
        assert_eq!((is_followed, shell.place(PAD)), (true, Some([450.0, 250.0, 300.0, 200.0])), "{name}: the next drag");
    }
}

/// Covers DOCK-070 with DOCK-064: the window position menu of a panel closes with a switch, and the panel in use comes in front with the focus.
#[test]
fn render_when_the_arrangement_changes_should_close_the_menu_and_have_the_panel_in_use_in_front() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.float(PAD, ("400", "200"));
    shell.float(EXPLORER, ("500", "250"));
    shell.switch(DEBUGGING, true);
    shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
    shell.run(POSITION_MENU, PAD, &[]);
    let had_menu = shell.drawn("menu-0-row-1").is_some();

    // Act
    shell.switch(DEBUGGING, false);

    // Assert
    assert_eq!((had_menu, shell.drawn("menu-0-row-1")), (true, None));
    assert_eq!((shell.order(), shell.has_focus(PAD)), (vec![EXPLORER, PAD], true));
}

/// Covers DOCK-070 with DOCK-064: a panel that comes with an arrangement leaves the focus in the document, and goes with it again.
#[test]
fn render_when_a_panel_comes_with_an_arrangement_should_leave_the_focus_in_the_document() {
    // Arrange
    let mut shell = PanelShell::new().expect("the main window can be opened");
    shell.switch(DEBUGGING, true);
    shell.float(PAD, ("400", "200"));
    shell.switch(DEBUGGING, false);
    let is_gone = shell.panel(PAD).is_none();
    shell.shell.open("first.txt");

    // Act
    shell.switch(DEBUGGING, true);

    // Assert
    let documents = shell.shell.documents.clone();
    let is_in_document = shell.window.update(|window, app| documents.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)));
    assert_eq!((is_gone, shell.place(PAD)), (true, Some([400.0, 200.0, 300.0, 200.0])));
    assert!(is_in_document, "the panel took the focus");
}
