//! Integration tests for choosing in [`rustide_output_window::OutputWindow`] which output it shows, and for what each output keeps (OUTPUT-010, OUTPUT-011,
//! OUTPUT-013).

use gpui::Modifiers;
use serde_json::{Value, json};

use crate::output_window_shell::{OutputWindowShell, SOURCE_BOX, numbered, plain};

/// The fields of the state `output.text` that show what is visible of the chosen output.
const VISIBLE_FIELDS: [&str; 7] = ["selected", "lineCount", "lines", "isFollowing", "firstVisibleLine", "caret", "openedLine"];

/// Returns what is visible of the chosen output, and the lines that are laid out.
fn visible(shell: &mut OutputWindowShell) -> (Vec<Value>, Vec<usize>) {
    (VISIBLE_FIELDS.iter().map(|name| shell.field(name)).collect(), shell.drawn_lines())
}

/// Covers OUTPUT-010: the box lists the outputs that were written to by name, and choosing one shows it.
#[test]
fn source_box_when_clicked_should_list_the_outputs_by_name_and_show_the_one_chosen() {
    // Arrange
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    for (name, text) in [("Tests", Some("tested")), ("Build", Some("built")), ("Git", None), ("Debug", Some("debugged"))] {
        let output = shell.register(name).expect("the name is new");
        output.append(text.map(plain));
        shell.settle();
    }
    let chosen_before = shell.field("selected");

    // Act
    shell.click(SOURCE_BOX);
    let rows = ["menu-choice-0", "menu-choice-1", "menu-choice-2", "menu-choice-3"].map(|row| shell.window.debug_bounds(row).is_some());
    shell.click("menu-choice-1");

    // Assert
    assert_eq!(chosen_before, json!("Tests"));
    assert_eq!(shell.field("outputs"), json!(["Build", "Debug", "Tests"]));
    assert_eq!(rows, [true, true, true, false], "the box lists the outputs that were written to");
    assert_eq!((shell.field("selected"), shell.line_text(0)), (json!("Debug"), Some("debugged".to_owned())));
    assert!(shell.window.debug_bounds("menu-choice-0").is_none(), "the list is still open");
}

/// Covers OUTPUT-011: writing to an output that is not chosen, or emptying it, changes nothing that is visible.
#[test]
fn render_when_another_output_is_written_to_should_change_nothing_visible() {
    // Arrange
    let (mut shell, _build) = OutputWindowShell::with_lines(numbered(200)).expect("the shell can be set up");
    let git = shell.register("Git").expect("the name is new");
    shell.turn_wheel(50.0);
    let before = visible(&mut shell);

    // Act
    git.append(numbered(500));
    shell.settle();
    let after_writing = visible(&mut shell);
    drop(git.clear());
    shell.settle();

    // Assert
    assert!(!before.1.is_empty(), "nothing is drawn");
    assert_eq!(after_writing, before);
    assert_eq!(visible(&mut shell), before);
}

/// Covers OUTPUT-011: each output keeps its scroll position, its selection and whether it follows its end, also while lines arrive in it.
#[test]
fn render_when_the_user_returns_to_an_output_should_show_it_as_it_was_left() {
    // Arrange
    let (mut shell, build) = OutputWindowShell::with_lines(numbered(200)).expect("the shell can be set up");
    let git = shell.register("Git").expect("the name is new");
    git.append(numbered(300));
    shell.settle();
    shell.turn_wheel(50.0);
    let first = shell.number("firstVisibleLine").expect("the state says which line is first");
    shell.drag((first + 2, 0), (first + 3, 4));
    let left = (shell.number("firstVisibleLine"), shell.caret(), shell.field("isFollowing"));

    // Act
    shell.run("output.select-source", &[("name", "Git")]);
    let other = (shell.field("isFollowing"), shell.drawn_lines().contains(&299));
    build.append(numbered(100));
    shell.settle();
    shell.run("output.select-source", &[("name", "Build")]);

    // Assert
    assert_eq!(other, (json!(true), true), "the other output follows its own end");
    assert_eq!((shell.number("firstVisibleLine"), shell.caret(), shell.field("isFollowing")), left);
    assert_eq!(left.2, json!(false));
    assert_eq!(shell.copy(), format!("line {}\nline", first + 2));
    git.append(numbered(100));
    shell.settle();
    shell.run("output.select-source", &[("name", "Git")]);
    assert!(shell.drawn_lines().contains(&399), "an output that follows does not show its end after it was away");
}

/// Covers OUTPUT-013: closing the solution empties the window, and what an output is like afterwards does not depend on how it was left.
#[test]
fn render_when_the_solution_was_closed_should_be_blank_and_begin_anew() {
    // Arrange
    let (mut shell, build) = OutputWindowShell::with_lines(numbered(200)).expect("the shell can be set up");
    shell.turn_wheel(50.0);
    let first = shell.number("firstVisibleLine").expect("the state says which line is first");
    shell.click_text((first + 1, 2), Modifiers::none());

    // Act
    shell.open_and_close_a_solution();
    let when_closed = (shell.field("outputs"), shell.field("selected"), shell.drawn_lines());
    let is_box_enabled = shell.toolbar_entry("output.select-source").get("isEnabled").cloned();
    build.append(numbered(300));
    shell.settle();

    // Assert
    assert_eq!(when_closed, (json!([]), Value::Null, vec![]));
    assert_eq!(is_box_enabled, Some(json!(false)));
    assert_eq!((shell.field("selected"), shell.field("isFollowing")), (json!("Build"), json!(true)));
    assert!(shell.drawn_lines().contains(&299), "the end is not in view");
}
