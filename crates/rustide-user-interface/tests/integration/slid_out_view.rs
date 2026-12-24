//! Integration tests for what slides a tool window back that is slid into view, what leaves it there (DOCK-061), and how it comes back after it was closed
//! (DOCK-062).

use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px, size};
use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{AUTO_HIDE, DOCK_TOOL_WINDOW, DockSide, RESIZE_SLID_OUT_WINDOW, SHOW_TOOL_WINDOW};
use serde_json::{Value, json};

use crate::{
    auto_hidden_windows::{FIRST, GroupShell, TOOL_WINDOWS},
    file_command_shell::{EXPLORER, OUTPUT},
    focus_after_closing::{FocusShell, Holder},
};

/// The name of the explorer on the edge of the main window.
const EXPLORER_TAB: &str = "auto-hide-tab-explorer";

/// The name of the output there.
const OUTPUT_TAB: &str = "auto-hide-tab-output";

/// The bar of the explorer's name while that has the accent color.
const EXPLORER_MARK: &str = "tool-window-shown-mark-explorer";

/// Something that the user does, with its name.
type Deed = (&'static str, fn(&mut FocusShell));

/// Opens the main window with a document and with the explorer hidden at the bottom and slid into view; it has the focus if `is_in_use`, and otherwise the
/// document. The output is docked at the right.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn explorer_in_view(is_in_use: bool) -> Result<FocusShell, String> {
    let mut focus_shell = FocusShell::new()?;
    focus_shell.shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", EXPLORER.as_str()), ("target", "edge:bottom")]);
    focus_shell.run_for(AUTO_HIDE, EXPLORER);
    focus_shell.shell.open("first.txt");
    if is_in_use {
        focus_shell.shell.show(EXPLORER);
    } else {
        let docking = focus_shell.shell.docking.clone();
        let shown = focus_shell.shell.context.update(|app| docking.update(app, |service, context| service.bring_forward(EXPLORER, context)));
        shown.map_err(|error| error.to_string())?;
    }
    focus_shell.window.run_until_parked();
    if is_drawn(&mut focus_shell, EXPLORER.as_str()) { Ok(focus_shell) } else { Err("the explorer is not in view".to_owned()) }
}

/// Returns whether the element with the debug selector `selector` is drawn.
fn is_drawn(focus_shell: &mut FocusShell, selector: &'static str) -> bool {
    focus_shell.window.debug_bounds(selector).is_some()
}

/// Presses the left button at `position` and lets it go.
fn click_at(focus_shell: &mut FocusShell, position: Point<Pixels>) {
    focus_shell.window.simulate_click(position, Modifiers::none());
    focus_shell.window.run_until_parked();
}

/// Clicks `offset` from the corner of the element with the debug selector `selector`, or nowhere when it is not drawn: the test that needs the click fails
/// then.
fn click_near(focus_shell: &mut FocusShell, selector: &'static str, offset: Point<Pixels>) {
    if let Some(bounds) = focus_shell.window.debug_bounds(selector) {
        click_at(focus_shell, bounds.origin + offset);
    }
}

/// Returns the middle of the empty right end of the toolbar row.
fn empty_toolbar(focus_shell: &mut FocusShell) -> Point<Pixels> {
    let metrics = Theme::dark().metrics;
    let width = focus_shell.window.update(|window, _| window.viewport_size().width);
    point(width - px(8.0), px(metrics.menu_strip_height.get() + metrics.toolbar_row_height.get() / 2.0))
}

/// Covers DOCK-061: going on in a document or in another tool window slides the window back, whether it had the focus or came into view without it.
#[test]
fn simulate_click_when_the_user_goes_on_elsewhere_should_slide_the_window_back() {
    let deeds: [Deed; 2] = [
        ("a click into the text", |focus_shell| click_near(focus_shell, "fake-document", point(px(5.0), px(5.0)))),
        ("a click on the title bar of the output", |focus_shell| click_near(focus_shell, "output", point(px(10.0), px(-6.0)))),
    ];
    for (index, (name, act)) in deeds.into_iter().enumerate() {
        for is_in_use in [true, false] {
            // Arrange
            let mut focus_shell = explorer_in_view(is_in_use).expect("the explorer can be shown");

            // Act
            act(&mut focus_shell);

            // Assert
            let case = format!("{name}, in use before: {is_in_use}");
            assert!(!is_drawn(&mut focus_shell, EXPLORER.as_str()), "{case}: it is still in view");
            let holder = focus_shell.holder();
            let is_right = if index == 0 { matches!(holder, Holder::Document(_)) } else { holder == Holder::ToolWindow(OUTPUT) };
            assert!(is_right, "{case}: the focus is in {holder:?}");
        }
    }
}

/// Covers DOCK-059 and DOCK-061: Esc slides the window back and goes to the document.
#[test]
fn simulate_keystrokes_when_escape_is_pressed_should_slide_the_window_back_and_go_to_the_document() {
    // Arrange
    let mut focus_shell = explorer_in_view(true).expect("the explorer can be shown");

    // Act
    focus_shell.press("escape");

    // Assert
    assert!(!is_drawn(&mut focus_shell, EXPLORER.as_str()));
    assert!(matches!(focus_shell.holder(), Holder::Document(_)));
}

/// Covers DOCK-061: what is no work elsewhere leaves the window in view, and the focus where it is.
#[test]
fn simulate_click_when_the_user_does_not_go_on_elsewhere_should_leave_the_window_in_view() {
    let deeds: [Deed; 5] = [
        ("a menu is opened", |focus_shell| focus_shell.click("menu-strip-Edit")),
        ("a menu is opened and closed", |focus_shell| {
            focus_shell.click("menu-strip-Edit");
            focus_shell.press("escape");
        }),
        ("a click on the empty toolbar", |focus_shell| {
            let position = empty_toolbar(focus_shell);
            click_at(focus_shell, position);
        }),
        ("a click on the bare strip", |focus_shell| click_near(focus_shell, EXPLORER_TAB, point(px(300.0), px(8.0)))),
        ("the main window is resized", |focus_shell| {
            focus_shell.window.simulate_resize(size(px(900.0), px(640.0)));
            focus_shell.window.run_until_parked();
        }),
    ];
    for (name, act) in deeds {
        for is_in_use in [true, false] {
            // Arrange
            let mut focus_shell = explorer_in_view(is_in_use).expect("the explorer can be shown");
            let holder_before = focus_shell.holder();

            // Act
            act(&mut focus_shell);

            // Assert
            let case = format!("{name}, in use before: {is_in_use}");
            assert!(is_drawn(&mut focus_shell, EXPLORER.as_str()), "{case}: it slid back");
            assert_eq!(holder_before == Holder::ToolWindow(EXPLORER), is_in_use, "{case}");
            if name != "a menu is opened" {
                assert_eq!(focus_shell.holder(), holder_before, "{case}: the focus moved");
            }
        }
    }
}

/// Covers DOCK-061: a press on the bare strip with another button leaves the window in view, too, and so does the pointer that rests on another tab.
#[test]
fn simulate_mouse_move_when_the_pointer_rests_on_another_tab_should_leave_the_window_in_view() {
    // Arrange
    let mut focus_shell = explorer_in_view(true).expect("the explorer can be shown");
    focus_shell.run_for(AUTO_HIDE, OUTPUT);
    focus_shell.shell.show(EXPLORER);
    let other = focus_shell.window.debug_bounds(OUTPUT_TAB).expect("the output has its name on the edge").center();

    // Act
    focus_shell.window.simulate_mouse_move(other, None, Modifiers::none());
    focus_shell.window.run_until_parked();
    let is_in_view_while_resting = is_drawn(&mut focus_shell, EXPLORER.as_str());
    let beside = focus_shell.window.debug_bounds(EXPLORER_TAB).expect("the explorer has its name on the edge").origin + point(px(300.0), px(8.0));
    focus_shell.window.simulate_mouse_down(beside, MouseButton::Right, Modifiers::none());
    focus_shell.window.simulate_mouse_up(beside, MouseButton::Right, Modifiers::none());
    focus_shell.window.run_until_parked();

    // Assert
    assert_eq!((is_in_view_while_resting, is_drawn(&mut focus_shell, EXPLORER.as_str())), (true, true));
    assert!(!is_drawn(&mut focus_shell, OUTPUT.as_str()));
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(EXPLORER));
}

/// Covers DOCK-044 and DOCK-061: after a click on its own tab the window is gone and the document does not have the focus, but shortcuts work.
#[test]
fn simulate_click_when_the_tab_of_the_window_in_view_is_clicked_should_leave_the_focus_in_the_main_window() {
    // Arrange
    let mut focus_shell = explorer_in_view(true).expect("the explorer can be shown");

    // Act
    focus_shell.click(EXPLORER_TAB);

    // Assert
    assert!(!is_drawn(&mut focus_shell, EXPLORER.as_str()));
    focus_shell.check(None, "after the click on its tab");
}

/// Covers DOCK-062: the close button closes the window alone, and its command brings it back hidden at the same edge, at the same place among the tabs, slid
/// into view at the size it had, and with the focus.
#[test]
fn show_when_a_window_was_closed_while_it_was_slid_into_view_should_bring_it_back_as_it_was() {
    for side in [DockSide::Bottom, DockSide::Right] {
        // Arrange
        let [first, second, third] = TOOL_WINDOWS.map(|(id, ..)| id);
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, TOOL_WINDOWS.len()).expect("the windows can be docked");
        shell.run(AUTO_HIDE, FIRST);
        shell.run(SHOW_TOOL_WINDOW, second);
        let resized = shell.run_with(RESIZE_SLID_OUT_WINDOW, &CommandArguments::default().with("size", "297"));
        let hidden = |shown: &GroupShell| {
            let state = shown.docking_state();
            ["/layout/autoHidden", "/slidOut", "/slidOutSize"].map(|pointer| state.pointer(pointer).cloned().unwrap_or_default())
        };
        let (before, contents) = (hidden(&shell), shell.contents());
        let close = shell.window.debug_bounds("icon-close").expect("the title bar has a close button").center();

        // Act
        shell.click(close);
        let (closed, contents_while_closed) = (hidden(&shell), shell.contents());
        let shown = shell.run_with(TOOL_WINDOWS[1].2, &CommandArguments::default());

        // Assert
        let edge = if side == DockSide::Bottom { "bottom" } else { "right" };
        assert_eq!((resized, shown), (CommandOutcome::Completed, CommandOutcome::Completed), "{side:?}");
        assert_eq!(before, [json!({ edge: [first.as_str(), second.as_str(), third.as_str()] }), json!(second.as_str()), json!(297.0)], "{side:?}");
        assert_eq!(closed, [json!({ edge: [first.as_str(), third.as_str()] }), Value::Null, Value::Null], "{side:?}");
        assert_eq!(contents_while_closed, [], "{side:?}: no other window comes into view");
        assert_eq!((hidden(&shell), shell.contents()), (before, contents), "{side:?}: back as it was");
        assert!(shell.has_focus(second), "{side:?}");
    }
}

/// Covers DOCK-073: a click on a name at the edge gives the bar under it the accent color, and a second click takes it away again.
#[test]
fn simulate_click_when_a_name_at_the_edge_is_clicked_should_mark_it_while_its_window_is_in_view() {
    // Arrange
    let mut focus_shell = explorer_in_view(false).expect("the explorer can be shown");
    focus_shell.press("escape");
    focus_shell.shell.open("first.txt");
    let mut marks = Vec::new();

    // Act
    for _ in 0..2 {
        focus_shell.click(EXPLORER_TAB);
        focus_shell.window.run_until_parked();
        marks.push((is_drawn(&mut focus_shell, EXPLORER.as_str()), is_drawn(&mut focus_shell, EXPLORER_MARK)));
    }

    // Assert
    marks.sort_unstable();
    assert_eq!(marks, [(false, false), (true, true)], "whether the window is in view, and whether its name is marked");
}

/// Covers DOCK-073: the mark lies under the name, as long as that, at the side of the main window's edge.
#[test]
fn render_when_a_window_is_slid_into_view_should_draw_the_mark_along_its_name() {
    // Arrange
    let mut focus_shell = explorer_in_view(true).expect("the explorer can be shown");

    // Act
    let [tab, mark] = [EXPLORER_TAB, EXPLORER_MARK].map(|selector| focus_shell.window.debug_bounds(selector));

    // Assert
    let (tab, mark) = (tab.expect("the name is drawn"), mark.expect("the mark is drawn"));
    assert_eq!((mark.left(), mark.right(), mark.bottom()), (tab.left(), tab.right(), tab.bottom()));
    assert!(mark.top() > tab.top(), "the name stands above the mark: {tab:?}, {mark:?}");
}
