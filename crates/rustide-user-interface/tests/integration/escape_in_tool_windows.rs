//! Integration tests for Esc in a tool window, which goes to the active document (DOCK-038, DOCK-059). The tool windows here are registered by the tests and do
//! nothing for it, as one of an extension would. What the tests had to settle:
//!
//! - The command [`GO_TO_DOCUMENT`] takes no argument. What it answers without a document is not settled: only that nothing changes.
//! - A drag of a docked window that Esc ends leaves the window where it was, as DOCK-055 says of a floating one.

use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{AUTO_HIDE, CommandDispatcher, FLOAT, POSITION_MENU, ToolWindowId};
use serde_json::{Value, json};

use crate::{
    file_command_shell::{EXPLORER, FileCommandShell, OUTPUT, UNTOUCHED},
    focus_after_closing::{FocusShell, Holder},
};

/// Goes to the active document.
const GO_TO_DOCUMENT: &str = "window.go-to-active-document";

/// The area that a dragged window would take.
const PREVIEW: &str = "drop-preview";

/// Where a tool window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In a pane of the main window.
    Docked,
    /// Hidden to the edge of the main window, and slid out.
    SlidOut,
    /// In a window of its own.
    Floating,
}

/// Every [`Place`].
const PLACES: [Place; 3] = [Place::Docked, Place::SlidOut, Place::Floating];

/// Puts the tool window `id` at `place` with the focus in it, and returns the window that has the keys then.
///
/// # Panics
///
/// Panics when it has no window of its own where it should float, which makes the test fail.
#[expect(clippy::expect_used, reason = "a tool window that does not float must fail the test that works in its window")]
fn put(focus_shell: &FocusShell, id: ToolWindowId, place: Place) -> VisualTestContext {
    let before = focus_shell.shell.context.windows();
    match place {
        Place::Docked => {}
        Place::SlidOut => focus_shell.run_for(AUTO_HIDE, id),
        Place::Floating => focus_shell.run_for(FLOAT, id),
    }
    focus_shell.shell.show(id);
    if place != Place::Floating {
        return focus_shell.window.clone();
    }
    let handle = focus_shell.shell.context.windows().into_iter().find(|window| !before.contains(window)).expect("the tool window does not float");
    let mut floating = VisualTestContext::from_window(handle, &focus_shell.shell.context);
    let content = focus_shell.shell.context.read(|app| focus_shell.shell.docking.read(app).tool_window(id).map(|window| window.entry.focus_handle().clone()));
    floating.update(|window, app| {
        window.activate_window();
        window.focus(&content.expect("the tool window is registered"), app);
    });
    floating.run_until_parked();
    floating
}

/// Presses Esc in `window`.
fn press_escape(window: &mut VisualTestContext) {
    window.simulate_keystrokes("escape");
    window.run_until_parked();
}

/// Returns whether the main window is the active one.
fn is_main_window_active(focus_shell: &mut FocusShell) -> bool {
    focus_shell.window.update(|window, _| window.is_window_active())
}

/// Returns the layout and the window that has slid out, as agents read them.
fn layout_and_slid_out(shell: &FileCommandShell) -> [Value; 2] {
    let state = shell.state("shell.docking");
    ["layout", "slidOut"].map(|field| state.get(field).cloned().unwrap_or_default())
}

/// Covers DOCK-038, DOCK-033 and DOCK-059: wherever the tool window is, the document that is active gets the focus in the main window. The tool window stays
/// open where it is, and slides back if it had slid out.
#[test]
fn escape_when_a_tool_window_has_the_focus_should_go_to_the_active_document() {
    for (id, place) in [EXPLORER, OUTPUT].into_iter().flat_map(|id| PLACES.map(|place| (id, place))) {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        focus_shell.shell.open("first.txt");
        let active = focus_shell.shell.open("second.txt");
        focus_shell.shell.open("third.txt");
        focus_shell.shell.open("second.txt");
        let mut window = put(&focus_shell, id, place);
        let [layout, slid_out] = layout_and_slid_out(&focus_shell.shell);
        let is_main_active_before = is_main_window_active(&mut focus_shell);

        // Act
        press_escape(&mut window);

        // Assert
        let case = format!("{id}, {place:?}");
        let expected = if place == Place::SlidOut { json!(id.as_str()) } else { Value::Null };
        assert_eq!((slid_out, is_main_active_before), (expected, place != Place::Floating), "{case}");
        assert_eq!(focus_shell.holder(), Holder::Document(active.clone()), "{case}: the focus is elsewhere");
        assert!(is_main_window_active(&mut focus_shell), "{case}: the main window does not get the keys");
        assert_eq!(layout_and_slid_out(&focus_shell.shell), [layout, Value::Null], "{case}");
        assert!(focus_shell.is_open(id), "{case}: the tool window is closed");
        assert_eq!(focus_shell.shell.tabs().1, Some(active), "{case}: another document is active");
    }
}

/// Covers DOCK-059: without a document nothing happens: the focus stays, and so does a window that has slid out.
#[test]
fn escape_when_no_document_is_open_should_leave_everything_as_it_is() {
    for place in PLACES {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let mut window = put(&focus_shell, EXPLORER, place);
        let handle = focus_shell.shell.explorer_focus();
        let before = (layout_and_slid_out(&focus_shell.shell), is_main_window_active(&mut focus_shell));

        // Act
        press_escape(&mut window);

        // Assert
        assert!(window.update(|shown, _| handle.is_focused(shown)), "{place:?}: the tool window lost the focus");
        assert_eq!((layout_and_slid_out(&focus_shell.shell), is_main_window_active(&mut focus_shell)), before, "{place:?}");
    }
}

/// Covers DOCK-059: the window position menu has Esc first, and the next Esc goes to the document.
#[test]
fn escape_when_the_position_menu_is_open_should_close_it_first() {
    for place in PLACES {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let path = focus_shell.shell.open("first.txt");
        let mut window = put(&focus_shell, EXPLORER, place);
        let content = focus_shell.shell.explorer_focus();
        focus_shell.run_for(POSITION_MENU, EXPLORER);
        let is_open_before = window.debug_bounds("menu-0").is_some();

        // Act
        press_escape(&mut window);
        let after_one = (window.debug_bounds("menu-0").is_some(), window.update(|shown, _| content.is_focused(shown)));
        press_escape(&mut window);

        // Assert
        assert_eq!((is_open_before, after_one), (true, (false, true)), "{place:?}");
        assert_eq!((focus_shell.holder(), is_main_window_active(&mut focus_shell)), (Holder::Document(path), true), "{place:?}");
    }
}

/// Covers DOCK-059: a drag of the tool window has Esc first: it ends, and nothing docks or floats when the button is released. The next Esc goes to the
/// document.
#[test]
fn escape_when_the_tool_window_is_dragged_should_end_the_drag_first() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let path = focus_shell.shell.open("first.txt");
    let mut window = put(&focus_shell, EXPLORER, Place::Docked);
    let before = layout_and_slid_out(&focus_shell.shell);
    let content = window.debug_bounds(EXPLORER.as_str()).expect("the explorer is drawn");
    let documents = window.debug_bounds("document-area").expect("the documents are drawn");
    let title = point(content.left() + px(12.0), content.top() - px(8.0));
    window.simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
    // The first move begins the drag, and the second one is part of it.
    for _ in 0..2 {
        window.simulate_mouse_move(documents.origin + point(px(10.0), px(10.0)), Some(MouseButton::Left), Modifiers::none());
    }
    let target = window.debug_bounds("dock-target-documents:outside:left").expect("the guides are drawn").center();
    window.simulate_mouse_move(target, Some(MouseButton::Left), Modifiers::none());
    window.run_until_parked();
    let is_drawn_before = window.debug_bounds(PREVIEW).is_some();

    // Act
    press_escape(&mut window);
    let after_one = (window.debug_bounds(PREVIEW).is_some(), focus_shell.holder());
    window.simulate_mouse_up(target, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let after_the_release = layout_and_slid_out(&focus_shell.shell);
    press_escape(&mut window);

    // Assert
    assert_eq!((is_drawn_before, after_one), (true, (false, Holder::ToolWindow(EXPLORER))));
    assert_eq!(after_the_release, before, "the window went elsewhere");
    assert_eq!(focus_shell.holder(), Holder::Document(path));
}

/// Covers DOCK-059: the command does the same without any window: what has slid out slides back. Without a document nothing changes.
#[test]
fn go_to_active_document_when_rustide_has_no_window_should_still_work() {
    for has_document in [true, false] {
        // Arrange
        let shell = FileCommandShell::new().expect("the shell can be set up");
        let path = has_document.then(|| shell.open("first.txt"));
        shell.run(AUTO_HIDE.as_str(), &[("toolWindow", EXPLORER.as_str())]);
        shell.show(EXPLORER);
        shell.set_status(UNTOUCHED);
        let [layout, slid_out] = layout_and_slid_out(&shell);
        let tabs = shell.tabs();

        // Act
        let outcome = shell.run(GO_TO_DOCUMENT, &[]);

        // Assert
        let case = format!("with a document: {has_document}, {outcome:?}");
        assert_eq!((&slid_out, &tabs.1), (&json!(EXPLORER.as_str()), &path), "{case}");
        assert!(!has_document || outcome == CommandOutcome::Completed, "{case}");
        assert_eq!(layout_and_slid_out(&shell), [layout, if has_document { Value::Null } else { slid_out }], "{case}");
        assert_eq!(shell.tabs(), tabs, "{case}");
        let commands = shell.context.read(CommandDispatcher::commands);
        assert!(commands.iter().any(|command| command.id.as_str() == GO_TO_DOCUMENT), "{case}: there is no such command");
    }
}
