//! Behavior tests for the button that runs the program to the statement under the pointer (specs/debugger/running-and-stepping.md, DEBUGRUN-122;
//! specs/options/pages/debugging.md, OPTDEBUG-030).

use std::path::Path;

use gpui::{Bounds, Modifiers, Pixels, VisualTestContext, point, px};
use rustide_user_interface::SettingsRegistry;
use serde_json::{Value, json};

use crate::{
    breakpoints_shell::{BreakpointsShell, draw},
    run_to_place::{paused_program, told_lines, wait_until},
};

/// The setting that switches the button off.
const SHOW_RUN_TO_CLICK: &str = "debug.show-run-to-click";

/// Returns where the button is, if it is there.
fn button(window: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    draw(window);
    window.debug_bounds("editor-statement-button")
}

/// Rests the pointer on the text of the line whose margin is called `margin`, and returns where the button is then, if it is there.
fn point_at(window: &mut VisualTestContext, margin: &'static str) -> Option<Bounds<Pixels>> {
    draw(window);
    let margin = window.debug_bounds(margin).unwrap_or_default();
    window.simulate_mouse_move(point(margin.right() + px(300.0), margin.center().y), None, Modifiers::none());
    button(window)
}

/// Covers DEBUGRUN-122: while the program is paused the button stands on a line with a statement, and a click runs the program to it without a breakpoint and
/// without moving the caret. It is not there without a session and once the program runs.
#[test]
fn run_to_click_when_the_program_is_paused_should_run_to_the_line_of_the_pointer() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.put_caret("count");
    let without_a_session = point_at(&mut window, "editor-indicator-margin-7");
    let (_fake_adapter, program) = paused_program(&shell).expect("the program pauses");
    let caret = shell.state("shell.documents").pointer("/documents/0/state/caret").cloned();

    // Act
    let on_an_empty_line = point_at(&mut window, "editor-indicator-margin-6");
    let on_a_statement = point_at(&mut window, "editor-indicator-margin-7");
    let position = on_a_statement.map_or_default(|bounds| bounds.center());
    window.simulate_mouse_move(position, None, Modifiers::none());
    draw(&mut window);
    window.simulate_click(position, Modifiers::none());
    let has_run = wait_until(&shell, || told_lines(&program) == [[7]] && shell.state("debug.session").get("state") == Some(&json!("running")));
    let while_it_runs = point_at(&mut window, "editor-indicator-margin-8");

    // Assert
    assert_eq!((without_a_session, on_an_empty_line, on_a_statement.is_some()), (None, None, true));
    assert!(has_run, "{:?}, status bar: {}", told_lines(&program), shell.status());
    assert_eq!(while_it_runs, None);
    assert_eq!(shell.breakpoints(), Vec::<Value>::new());
    assert!(caret.is_some() && shell.state("shell.documents").pointer("/documents/0/state/caret").cloned() == caret, "the caret moved from {caret:?}");
}

/// Covers OPTDEBUG-030: the button is there at first, and a change of the setting counts at once.
#[test]
fn run_to_click_when_the_setting_changes_should_come_and_go_at_once() {
    // Arrange
    let mut shell = BreakpointsShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let (_fake_adapter, _program) = paused_program(&shell).expect("the program pauses");
    let is_registered = shell.context.read(|app| SettingsRegistry::settings(app).iter().any(|(name, text)| *name == SHOW_RUN_TO_CLICK && !text.is_empty()));

    // Act
    let at_first = point_at(&mut window, "editor-indicator-margin-7").is_some();
    shell.choose_setting(SHOW_RUN_TO_CLICK, json!(false));
    let while_off = button(&mut window).is_some();
    shell.choose_setting(SHOW_RUN_TO_CLICK, json!(true));
    let while_on = button(&mut window).is_some();

    // Assert
    assert!(is_registered);
    assert_eq!((at_first, while_off, while_on), (true, false, true));
}

/// Covers AGENTS.md rule 16: the icon of the button was drawn.
#[test]
fn run_to_click_when_registered_should_have_an_icon_that_was_drawn() {
    // Arrange
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source/run-to-click.pcraft");

    // Act
    let is_drawn = source.is_file();

    // Assert
    assert!(is_drawn, "{}", source.display());
}
