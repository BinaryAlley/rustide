//! Integration tests for the window of the box: its keys, its field and where it goes (GOTOALL-002, GOTOALL-006, GOTOALL-012 to GOTOALL-017).

use gpui::{AppContext as _, VisualTestContext, px, size};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{DockingService, MainWindow, install_key_bindings, register_docking_commands, to_color};
use serde_json::json;

use crate::go_shell::{GO_TO_ALL, GO_TO_FILE, GoShell, shop};

/// Opens the main window of `shell`.
///
/// # Panics
///
/// Panics when the commands of the docking are registered already, which makes the test fail.
#[expect(clippy::expect_used, reason = "without its commands the window cannot be tested")]
fn open_main_window(shell: &mut GoShell) -> VisualTestContext {
    let docking = shell.context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        register_docking_commands(app, &docking).expect("nothing else registers them");
        install_key_bindings(app);
        docking
    });
    let (solution, documents) = (shell.solution.clone(), shell.documents.clone());
    let (_, window) = shell.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
    window.simulate_resize(size(px(1_600.0), px(1_000.0)));
    let mut main = window.clone();
    main.update(|opened, _| opened.activate_window());
    main.run_until_parked();
    main
}

/// Returns the window of the box, or `None` when it is closed.
fn box_window(shell: &GoShell, main: &mut VisualTestContext) -> Option<VisualTestContext> {
    let main_window = main.update(|window, _| window.window_handle());
    let handle = shell.context.windows().into_iter().find(|handle| *handle != main_window)?;
    let mut opened = VisualTestContext::from_window(handle, &shell.context);
    opened.update(|window, _| window.activate_window());
    opened.run_until_parked();
    Some(opened)
}

/// Covers GOTOALL-002, GOTOALL-004, GOTOALL-012 and GOTOALL-014: the field has the keyboard and its text selected, and keeps it while the arrows move the
/// selection.
#[test]
fn run_when_a_person_types_and_walks_in_the_box_should_search_and_select() {
    // Arrange
    let files = shop();
    let mut shell = GoShell::new(&files).expect("the shell can be set up");
    let mut main = open_main_window(&mut shell);
    shell.run(GO_TO_FILE, &[("text", "price")]);
    let mut window = box_window(&shell, &mut main).expect("the box is a window of its own");

    // Act
    window.simulate_input("cart");
    shell.settle();
    let typed = shell.go_to_all()["text"].clone();
    window.simulate_keystrokes("down");
    shell.settle();
    let after_down = shell.selected();
    window.simulate_keystrokes("up up");
    shell.settle();
    let after_up = shell.selected();
    window.simulate_input("v");
    shell.settle();

    // Assert
    assert_eq!((typed, after_down, after_up), (json!("f:cart"), Some(1), Some(0)), "typing replaces the text but not the prefix");
    assert_eq!(shell.go_to_all()["text"], "f:cartv", "the field still has the keyboard");
}

/// Covers GOTOALL-013: the preview has the background of the editor, and not that of a peek view.
#[test]
fn run_when_a_row_has_a_preview_should_draw_it_on_the_background_of_the_editor() {
    // Arrange
    let files = shop();
    let mut shell = GoShell::new(&files).expect("the shell can be set up");
    let mut main = open_main_window(&mut shell);
    shell.run(GO_TO_FILE, &[("text", "cart")]);
    let mut window = box_window(&shell, &mut main).expect("the box is a window of its own");

    // Act
    shell.settle();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
    let quads = window.update(|drawn, _| drawn.painted_quads());

    // Assert
    let count = |color: ThemeColor| quads.iter().filter(|quad| quad.background.as_solid() == Some(to_color(color))).count();
    let colors = Theme::dark().colors;
    assert!(count(colors.editor_surface) > 0, "the preview is drawn");
    assert_eq!(count(colors.embedded_editor_surface), 0, "nothing in the box looks like a peek view");
}

/// Covers GOTOALL-006: Ctrl+A leaves the prefix, and Backspace removes it like other characters.
#[test]
fn run_when_everything_is_selected_in_the_field_should_leave_the_prefix() {
    // Arrange
    let files = shop();
    let mut shell = GoShell::new(&files).expect("the shell can be set up");
    let mut main = open_main_window(&mut shell);
    shell.run(GO_TO_FILE, &[("text", "price")]);
    let mut window = box_window(&shell, &mut main).expect("the box is a window of its own");
    let mut texts = Vec::new();

    // Act
    window.simulate_keystrokes("end secondary-a backspace");
    shell.settle();
    texts.push(shell.go_to_all()["text"].clone());
    window.simulate_keystrokes("backspace");
    shell.settle();
    texts.push(shell.go_to_all()["text"].clone());

    // Assert
    assert_eq!(texts, ["f:", "f"]);
}

/// Covers GOTOALL-016 and GOTOALL-017: Enter goes to the row and Esc goes nowhere. Both close the window.
#[test]
fn run_when_enter_or_escape_is_pressed_should_close_the_window() {
    for (key, open_files) in [("enter", 1), ("escape", 0)] {
        // Arrange
        let files = shop();
        let mut shell = GoShell::new(&files).expect("the shell can be set up");
        let mut main = open_main_window(&mut shell);
        shell.run(GO_TO_ALL, &[("text", "cart")]);
        let mut window = box_window(&shell, &mut main).expect("the box is a window of its own");

        // Act
        window.simulate_keystrokes(key);
        shell.settle();

        // Assert
        assert_eq!((&shell.go_to_all()["isOpen"], shell.open_files().len()), (&json!(false), open_files), "{key}");
        assert!(box_window(&shell, &mut main).is_none(), "{key}");
    }
}

/// Covers GOTOALL-020: nothing is drawn for an agent.
#[test]
fn run_when_an_agent_opens_the_box_should_open_no_window() {
    // Arrange
    let files = shop();
    let mut shell = GoShell::new(&files).expect("the shell can be set up");
    let mut main = open_main_window(&mut shell);

    // Act
    shell.run_as_agent(GO_TO_ALL, &[("text", "cart")]);

    // Assert
    assert_eq!(shell.go_to_all()["isOpen"], true);
    assert!(box_window(&shell, &mut main).is_none());
}
