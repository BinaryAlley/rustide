//! Integration tests for [`DockArea`] and the floating tool windows it opens, drawn in headless windows and used with
//! the mouse.

use std::time::Duration;

use gpui::{App, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use rustide_commands::{CommandArguments, CommandError, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_TOOL_WINDOW, DockArea, DockNode, DockTarget, DockingService, DocumentWell, FLOAT,
    GroupPosition, Monitor, POSITION_MENU, SHOW_TOOL_WINDOW, SLIDE_IN, ToolWindowId,
};
use serde_json::{Value, json};

use crate::{
    chosen_settings::{choose, not_registered, start_with_file},
    docking::{EXPLORER, OUTPUT, docked_tool_windows, run_for},
};

/// The setting that shows an auto-hidden window as soon as the pointer is on its tab (DOCK-033).
const SHOW_ON_HOVER: &str = "docking.show-auto-hidden-windows-on-hover";

/// Where the parts of the test layout are: the explorer docked on the right above the output, which is docked along
/// the bottom, each taking a quarter of its split.
struct TestLayout {
    /// The window's width.
    width: f32,
    /// The left edge of the explorer's pane.
    explorer_left: f32,
    /// The top of the output's pane.
    output_top: f32,
    /// The bottom of the output's pane.
    output_bottom: f32,
    /// The middle of the splitter between the document well and the explorer.
    splitter_x: f32,
}

/// Opens a dock area over `docking`, which holds the explorer and the output, and measures where their panes are.
fn dock_area(context: &mut TestAppContext, docking: Entity<DockingService>) -> (Entity<DockingService>, &mut VisualTestContext, TestLayout) {
    let area_docking = docking.clone();
    let (_area, window) =
        context.add_window_view(move |window, window_context| DockArea::new(area_docking, window_context.new(|_| DocumentWell::new()), window, window_context));
    window.run_until_parked();
    let size = window.update(|window, _| window.viewport_size());
    let metrics = Theme::dark().metrics;
    let margin = metrics.frame_margin.get();
    let splitter = metrics.splitter_width.get();
    let width = f32::from(size.width);
    let row_width = width - 2.0 * margin;
    let explorer_left = margin + (row_width - splitter) * 0.75 + splitter;
    let output_bottom = f32::from(size.height) - margin;
    let output_top = (output_bottom - splitter) * 0.75 + splitter;
    let layout = TestLayout { width, explorer_left, output_top, output_bottom, splitter_x: explorer_left - splitter / 2.0 };
    (docking, window, layout)
}

/// Returns the weights of the children of the split at the root's first child: the document well and the explorer.
fn row_weights(docking: &Entity<DockingService>, app: &App) -> Vec<f32> {
    match docking.read(app).layout().root() {
        DockNode::Split(column) => match column.children.first().map(|child| &child.node) {
            Some(DockNode::Split(row)) => row.children.iter().map(|child| child.weight).collect(),
            Some(DockNode::DocumentWell | DockNode::Group(_)) | None => Vec::new(),
        },
        DockNode::DocumentWell | DockNode::Group(_) => Vec::new(),
    }
}

/// Presses the left button at `from`, moves to `to` in two steps and lets go there.
fn drag(window: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let middle = point((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    window.simulate_mouse_move(middle, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

#[test]
fn render_when_the_splitter_is_dragged_should_resize_the_panes_beside_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let before = window.update(|_, app| row_weights(&docking, app));

    // Act
    drag(window, point(px(layout.splitter_x), px(200.0)), point(px(layout.splitter_x - 100.0), px(200.0)));

    // Assert
    let after = window.update(|_, app| row_weights(&docking, app));
    assert_eq!(before.len(), 2);
    assert!(after.last() > before.last(), "DOCK-019: the explorer grows, before {before:?}, after {after:?}");
}

#[test]
fn render_when_a_title_bar_is_dropped_on_another_panes_center_target_should_tab_the_window_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let output_center = point(px(layout.width / 2.0), px(f32::midpoint(layout.output_top, layout.output_bottom)));
    let output_group = window.update(|_, app| docking.read(app).layout().group_of(OUTPUT).map(|group| group.id));

    // Act
    drag(window, point(px(layout.explorer_left + 40.0), px(8.0)), output_center);

    // Assert
    window.update(|_, app| {
        let measured = docking.read(app).layout();
        assert_eq!(measured.group_of(EXPLORER).map(|group| group.id), output_group, "DOCK-013: dropped in the center, it joins the group");
        assert_eq!(measured.group_of(OUTPUT).map(|group| group.windows.len()), Some(2));
    });
}

#[test]
fn render_when_a_title_bar_is_dropped_away_from_the_targets_should_float_the_window_there_at_its_size() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let away = point(px(layout.width / 3.0), px(layout.output_top / 3.0));

    // Act
    drag(window, point(px(layout.explorer_left + 40.0), px(8.0)), away);

    // Assert
    window.update(|_, app| {
        let measured = docking.read(app).layout();
        assert!(measured.is_floating(EXPLORER), "DOCK-043: dropped away from every target, the window floats");
        let bounds = measured.floating().first().map(|floating| floating.bounds);
        let pane_width = layout.width - layout.explorer_left - Theme::dark().metrics.frame_margin.get();
        assert!(bounds.is_some_and(|floating| (floating.width - pane_width).abs() < 1.0), "it keeps its pane's width: {bounds:?}");
        assert!(bounds.is_some_and(|floating| floating.x < layout.explorer_left), "it floats where it was dropped: {bounds:?}");
    });
}

/// Covers DOCK-043: the window opens on the monitor where it was dropped, so the layout knows that one.
#[test]
fn render_when_a_title_bar_is_dropped_away_from_the_targets_should_keep_the_monitor_it_was_dropped_on() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let away = point(px(layout.width / 3.0), px(layout.output_top / 3.0));

    // Act
    drag(window, point(px(layout.explorer_left + 40.0), px(8.0)), away);

    // Assert
    window.update(|_, app| {
        let known = Monitor::all(app).first().map(|monitor| monitor.id.clone());
        let kept = docking.read(app).layout().floating().first().map(|floating| floating.monitor.clone());
        assert!(known.is_some());
        assert_eq!(kept, Some(known));
    });
}

#[test]
fn render_when_control_is_held_while_dropping_on_a_target_should_float_instead_of_docking() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let output_center = point(px(layout.width / 2.0), px(f32::midpoint(layout.output_top, layout.output_bottom)));
    let title = point(px(layout.explorer_left + 40.0), px(8.0));

    // Act
    window.simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    window.simulate_mouse_move(point(px(layout.width / 2.0), px(200.0)), Some(MouseButton::Left), Modifiers::control());
    window.run_until_parked();
    window.simulate_mouse_move(output_center, Some(MouseButton::Left), Modifiers::control());
    window.run_until_parked();
    window.simulate_mouse_up(output_center, MouseButton::Left, Modifiers::control());
    window.run_until_parked();

    // Assert
    window.update(|_, app| assert!(docking.read(app).layout().is_floating(EXPLORER), "DOCK-027: Ctrl keeps it from docking"));
}

#[test]
fn render_when_windows_share_a_group_should_draw_tabs_that_switch_between_them() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let group = window.update(|_, app| docking.read(app).layout().group_of(EXPLORER).map(|group| group.id)).expect("the explorer is docked");
    let target = CommandArguments::default().with("toolWindow", "output").with("target", format!("group:{}:center", group.0));
    let docked = window.update(|_, app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &target, app));
    window.run_until_parked();
    let tab_strip_y = f32::from(window.update(|window, _| window.viewport_size().height)) - Theme::dark().metrics.frame_margin.get() - 10.0;

    // Act
    window.simulate_click(point(px(layout.explorer_left + 12.0), px(tab_strip_y)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(docked, CommandOutcome::Completed);
    window.update(|_, app| {
        let measured = docking.read(app).layout();
        let shown = measured.group_of(EXPLORER).and_then(|shared| measured.shown_window(shared));
        assert_eq!(shown, Some(EXPLORER), "DOCK-006: clicking the first tab shows its window");
    });
}

#[test]
fn render_when_windows_are_auto_hidden_on_every_edge_should_slide_each_out_and_back() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, _layout) = dock_area(&mut context, docking);
    let _bottom = window.update(|_, app| {
        let arguments = CommandArguments::default().with("toolWindow", "output").with("target", "edge:top");
        CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app)
    });
    let sides = [(EXPLORER, "edge:left"), (OUTPUT, "edge:bottom"), (EXPLORER, "edge:right"), (OUTPUT, "edge:top")];

    for (id, edge) in sides {
        // Act
        let arguments = CommandArguments::default().with("toolWindow", id.as_str()).with("target", edge);
        let docked = window.update(|_, app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));
        let hidden = window.update(|_, app| CommandDispatcher::run(AUTO_HIDE, &CommandArguments::default().with("toolWindow", id.as_str()), app));
        window.run_until_parked();
        let shown = window.update(|_, app| CommandDispatcher::run(SHOW_TOOL_WINDOW, &CommandArguments::default().with("toolWindow", id.as_str()), app));
        window.run_until_parked();
        let slid_out = window.update(|_, app| docking.read(app).slid_out());
        let center = window.update(|window, _| point(window.viewport_size().width / 2.0, window.viewport_size().height / 2.0));
        window.simulate_click(center, Modifiers::none());
        window.run_until_parked();
        let pinned = window.update(|_, app| CommandDispatcher::run(AUTO_HIDE, &CommandArguments::default().with("toolWindow", id.as_str()), app));
        window.run_until_parked();

        // Assert
        assert_eq!(
            (docked, hidden, shown, pinned),
            (CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed),
            "{edge}"
        );
        assert_eq!(slid_out, Some(id), "DOCK-033: {edge}");
        assert_eq!(window.update(|_, app| docking.read(app).slid_out()), None, "DOCK-033: clicking elsewhere slides it in, {edge}");
    }
}

#[test]
fn render_when_a_title_is_control_double_clicked_should_float_it_in_its_own_window_until_docked() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let title = point(px(layout.explorer_left + 40.0), px(8.0));
    let windows_before = window.windows().len();

    // Act
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position: title, modifiers: Modifiers::control(), click_count: 2, first_mouse: false });
    window.run_until_parked();
    let is_floating = window.update(|_, app| docking.read(app).layout().is_floating(EXPLORER));
    let windows_while_floating = window.windows().len();
    let menu = window.update(|_, app| CommandDispatcher::run(POSITION_MENU, &CommandArguments::default().with("toolWindow", "explorer"), app));
    window.run_until_parked();
    let docked = window.update(|_, app| CommandDispatcher::run(DOCK, &CommandArguments::default().with("toolWindow", "explorer"), app));
    window.run_until_parked();

    // Assert
    assert!(is_floating, "DOCK-029: Ctrl and a double click float the window");
    assert_eq!(windows_while_floating, windows_before + 1, "DOCK-009: a floating window has its own window");
    assert_eq!((menu, docked), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(window.windows().len(), windows_before, "docked again, its window closes");
    assert!(window.update(|_, app| !docking.read(app).layout().is_floating(EXPLORER)));
}

#[test]
fn render_when_the_title_is_right_clicked_should_open_the_window_position_menu() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (_docking, window, layout) = dock_area(&mut context, docking);
    let title = point(px(layout.explorer_left + 40.0), px(8.0));
    let focused_before = window.update(|window, app| window.focused(app));

    // Act
    window.simulate_mouse_down(title, MouseButton::Right, Modifiers::none());
    window.run_until_parked();
    let focused_after = window.update(|window, app| window.focused(app));

    // Assert
    assert_ne!(focused_before, focused_after, "DOCK-022: the menu opens and takes the focus");
    assert!(focused_after.is_some());
}

/// Covers FILECMD-020 and NAVHIST-024: a press on a tool window's title bar focuses its content, so the keyboard works where
/// the user just clicked.
#[test]
fn render_when_a_title_bar_is_pressed_should_focus_the_tool_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, layout) = dock_area(&mut context, docking);
    let is_focused = |measured: &mut VisualTestContext| {
        measured.update(|drawn, app| docking.read(app).tool_window(EXPLORER).is_some_and(|registered| registered.entry.focus_handle().is_focused(drawn)))
    };
    let is_focused_before = is_focused(window);

    // Act
    window.simulate_click(point(px(layout.explorer_left + 40.0), px(8.0)), Modifiers::none());

    // Assert
    assert!(!is_focused_before);
    assert!(is_focused(window));
}

/// The docking service, the window that shows it, and where the pointer is on the tabs of the explorer and the output.
type AutoHiddenArea = (Entity<DockingService>, VisualTestContext, [Point<Pixels>; 2]);

/// Opens a dock area with the explorer auto-hidden to the right edge and the output to the bottom one. Returns the service, the window, and where the pointer
/// is on the tab of each.
///
/// # Errors
///
/// Returns why the docking commands could not be registered.
fn auto_hidden(context: &mut TestAppContext) -> Result<AutoHiddenArea, CommandError> {
    let docking = docked_tool_windows(context)?;
    for id in [EXPLORER, OUTPUT] {
        run_for(context, AUTO_HIDE, id);
    }
    let (docking, window, _layout) = dock_area(context, docking);
    let size = window.update(|drawn, _| drawn.viewport_size());
    let into_strip = px(Theme::dark().metrics.auto_hide_strip.get() / 2.0);
    let tabs = [point(size.width - into_strip, px(12.0)), point(px(24.0), size.height - into_strip)];
    Ok((docking, window.clone(), tabs))
}

/// Moves the pointer to the middle of the window, where no tab is, and then to `position`.
fn move_onto(window: &mut VisualTestContext, position: Point<Pixels>) {
    let middle = window.update(|drawn, _| point(drawn.viewport_size().width / 2.0, drawn.viewport_size().height / 2.0));
    for next in [middle, position] {
        window.simulate_mouse_move(next, None, Modifiers::none());
        window.run_until_parked();
    }
}

/// Returns the auto-hidden window that is out, and whether it has the focus.
fn slid_out(window: &mut VisualTestContext, docking: &Entity<DockingService>) -> Option<(ToolWindowId, bool)> {
    window.update(|drawn, app| {
        let service = docking.read(app);
        let id = service.slid_out()?;
        Some((id, service.tool_window(id).is_some_and(|registered| registered.entry.focus_handle().is_focused(drawn))))
    })
}

/// Covers DOCK-033 and ADR 0004.
#[test]
fn register_docking_commands_when_called_should_register_the_setting_of_the_auto_hidden_windows() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    docked_tool_windows(&context).expect("the commands are new");

    // Assert
    assert_eq!(not_registered(&context, &[SHOW_ON_HOVER]), Vec::<&str>::new());
}

/// Covers DOCK-033 with the default: the pointer on a tab shows nothing, however long it rests there, and a click shows the window with the focus.
#[test]
fn render_when_the_pointer_rests_on_an_auto_hide_tab_should_show_nothing_until_a_click() {
    // Arrange
    let mut context = TestAppContext::single();
    let (docking, mut window, tabs) = auto_hidden(&mut context).expect("the commands are new");

    for (id, tab) in [EXPLORER, OUTPUT].into_iter().zip(tabs) {
        // Act
        move_onto(&mut window, tab);
        let moved_onto = slid_out(&mut window, &docking);
        window.executor().advance_clock(Duration::from_secs(10));
        window.run_until_parked();
        let rested = slid_out(&mut window, &docking);
        window.simulate_click(tab, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!((moved_onto, rested), (None, None), "{id}: the pointer alone shows nothing");
        assert_eq!(slid_out(&mut window, &docking), Some((id, true)), "{id}: a click slides it out and focuses it");
        window.update(|_, app| CommandDispatcher::run(SLIDE_IN, &CommandArguments::default(), app));
        window.run_until_parked();
    }
}

/// Covers DOCK-033: clicking the tab of the auto-hidden window that is out collapses it, and clicking it again shows it again.
#[test]
fn render_when_the_tab_of_a_slid_out_window_is_clicked_again_should_slide_it_in() {
    // Arrange
    let mut context = TestAppContext::single();
    let (docking, mut window, tabs) = auto_hidden(&mut context).expect("the commands are new");
    window.simulate_click(tabs[0], Modifiers::none());
    window.run_until_parked();
    let shown = slid_out(&mut window, &docking);

    // Act
    window.simulate_click(tabs[0], Modifiers::none());
    window.run_until_parked();
    let collapsed = slid_out(&mut window, &docking);
    window.simulate_click(tabs[0], Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(shown, Some((EXPLORER, true)));
    assert_eq!(collapsed, None, "a click on the tab of the window that is out collapses it");
    assert_eq!(slid_out(&mut window, &docking), Some((EXPLORER, true)), "another click shows it again");
}

/// Covers DOCK-033: clicking the tab of another auto-hidden window while one is out shows that other window.
#[test]
fn render_when_another_auto_hide_tab_is_clicked_while_one_is_out_should_show_the_other() {
    // Arrange
    let mut context = TestAppContext::single();
    let (docking, mut window, tabs) = auto_hidden(&mut context).expect("the commands are new");
    window.simulate_click(tabs[0], Modifiers::none());
    window.run_until_parked();
    let first = slid_out(&mut window, &docking);

    // Act
    window.simulate_click(tabs[1], Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(first, Some((EXPLORER, true)));
    assert_eq!(slid_out(&mut window, &docking), Some((OUTPUT, true)));
}

/// Covers DOCK-033 with the setting on: the pointer on a tab does what a click does, and the setting takes effect at once.
#[test]
fn render_when_auto_hidden_windows_show_on_hover_should_slide_out_the_one_under_the_pointer_with_the_focus() {
    // Arrange
    let mut context = TestAppContext::single();
    let (docking, mut window, tabs) = auto_hidden(&mut context).expect("the commands are new");
    choose(&context, SHOW_ON_HOVER, json!(true));

    for (id, tab) in [EXPLORER, OUTPUT].into_iter().zip(tabs) {
        // Act
        move_onto(&mut window, tab);

        // Assert
        assert_eq!(slid_out(&mut window, &docking), Some((id, true)), "{id}");
        window.update(|_, app| CommandDispatcher::run(SLIDE_IN, &CommandArguments::default(), app));
        window.run_until_parked();
    }
    choose(&context, SHOW_ON_HOVER, json!(false));
    move_onto(&mut window, tabs[0]);
    assert_eq!(slid_out(&mut window, &docking), None, "off again, the pointer shows nothing");
}

/// Covers DOCK-033 and ADR 0004: what the settings file says counts, unless it is neither on nor off.
#[test]
fn render_when_the_settings_file_says_whether_windows_show_on_hover_should_follow_it() {
    // Arrange
    let cases = [
        ("on", json!(true), true),
        ("off", json!(false), false),
        ("a word", json!("true"), false),
        ("a number", json!(1), false),
        ("nothing", Value::Null, false),
    ];

    for (case, value, shows) in cases {
        let mut context = TestAppContext::single();
        let _folder = start_with_file(&context, &json!({ SHOW_ON_HOVER: value })).expect("the settings file can be written");
        let (docking, mut window, tabs) = auto_hidden(&mut context).expect("the commands are new");

        // Act
        move_onto(&mut window, tabs[0]);

        // Assert
        assert_eq!(slid_out(&mut window, &docking).is_some(), shows, "case: {case}");
    }
}

/// Covers BUILD-052 for a group that floats: the window that covers the one the user works in gets the focus of the floating window.
#[test]
fn bring_forward_when_it_covers_the_window_in_use_in_a_floating_group_should_move_the_focus_on_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    let (docking, window, _) = dock_area(&mut context, docking);
    let main_window = window.update(|drawn, _| drawn.window_handle());
    run_for(window, FLOAT, EXPLORER);
    let group = window.read(|app| docking.read(app).layout().group_of(EXPLORER).map(|found| found.id)).expect("the explorer is open");
    let target = DockTarget::Group { group, position: GroupPosition::Center };
    window.update(|_, app| docking.update(app, |service, service_context| service.dock(OUTPUT, target, service_context))).expect("the group is there");
    window.run_until_parked();
    run_for(window, SHOW_TOOL_WINDOW, EXPLORER);
    window.run_until_parked();
    let floating = window.windows().into_iter().find(|handle| *handle != main_window).expect("the group has a window");
    let mut async_context = window.to_async();
    let mut focused = || floating.update(&mut async_context, |_, drawn, app| drawn.focused(app)).expect("the window is open");
    let focused_before = focused();

    // Act
    let result = window.update(|_, app| docking.update(app, |service, service_context| service.bring_forward(OUTPUT, service_context)));
    window.run_until_parked();

    // Assert
    let handle_of = |id| window.read(|app| docking.read(app).tool_window(id).map(|registered| registered.entry.focus_handle().clone()));
    assert_eq!(result, Ok(()));
    assert_eq!((focused_before, focused()), (handle_of(EXPLORER), handle_of(OUTPUT)));
}

/// Covers DOCK-002 and DOCK-047: a title that does not fit is cut off, so that the buttons behind it stay where they are.
#[test]
fn render_when_the_title_is_longer_than_the_pane_should_leave_room_for_the_buttons() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docked_tool_windows(&context).expect("the commands are new");
    run_for(&context, CLOSE_TOOL_WINDOW, OUTPUT);
    let (docking, window, layout) = dock_area(&mut context, docking);
    let before = window.debug_bounds("tool-window-title-text").expect("the title is drawn");

    // Act
    let outcome = window.update(|_, app| docking.update(app, |service, docking_context| service.set_title(EXPLORER, "long ".repeat(200), docking_context)));
    window.run_until_parked();
    let title = window.debug_bounds("tool-window-title-text").expect("the title is drawn");
    window.simulate_click(point(px(layout.width - Theme::dark().metrics.frame_margin.get() - 10.0), title.center().y), Modifiers::none());

    // Assert
    assert_eq!(outcome, Ok(()));
    assert!(title.left() == before.left() && title.right() > before.right() && title.right() < px(layout.width), "{before:?}, {title:?}");
    assert!(!window.update(|_, app| docking.read(app).layout().is_open(EXPLORER)), "the button at the right end does not close the window");
}
