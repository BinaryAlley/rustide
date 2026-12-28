//! Integration tests for the toolbar of the Error List's window (ERRORLIST-002, ERRORLIST-062).

use gpui::{px, size};
use rustide_commands::CommandOutcome;
use rustide_workspace::Severity;
use serde_json::{Value, json};

use crate::error_list_shell::{ErrorListShell, bounds_of, click, control_selector, homeless, text_in};

/// The controls of later stages: each is there and drawn in the red.
const LATER: [&str; 2] = ["error-list.clear-all-filters", "error-list.search"];

/// The box with the scope.
const SCOPE: &str = "error-list.set-scope";

/// The box with the sources.
const SOURCE: &str = "error-list.select-source";

/// The buttons of this stage.
const TOGGLES: [&str; 3] = ["error-list.toggle-errors", "error-list.toggle-warnings", "error-list.toggle-messages"];

/// Covers ERRORLIST-002 and NOTDONE-006: every control in its order, with its command and text, and whether it works yet.
#[test]
fn toolbar_when_read_should_list_every_control_of_the_spec() {
    // Arrange
    let shell = ErrorListShell::with_entries([homeless(Severity::Error, "error")]).expect("the shell can be set up");

    // Act
    let toolbar = shell.window_state("toolbar").as_array().cloned().unwrap_or_default();

    // Assert
    let listed: Vec<Value> = toolbar
        .iter()
        .map(|control| json!([control.get("kind"), text_in(control, "command"), text_in(control, "text"), control.get("isImplemented")]))
        .collect();
    let separator = json!(["separator", "", "", null]);
    let expected = [
        json!(["dropDownBox", SCOPE, "Entire Solution", true]),
        separator.clone(),
        json!(["button", "error-list.toggle-errors", "1 Error", true]),
        json!(["button", "error-list.toggle-warnings", "0 Warnings", true]),
        json!(["button", "error-list.toggle-messages", "0 Messages", true]),
        separator.clone(),
        json!(["button", "error-list.clear-all-filters", "", false]),
        separator,
        json!(["dropDownBox", SOURCE, "Build + Live Analysis", true]),
        json!(["searchBox", "error-list.search", "Search Error List", false]),
    ];
    assert_eq!(listed, expected);
}

/// Covers ERRORLIST-062: the tooltips, and that the buttons of this stage can be used. The spec has no tooltip for the search box.
#[test]
fn toolbar_when_read_should_give_the_tooltip_of_each_control() {
    // Arrange
    let shell = ErrorListShell::new().expect("the shell can be set up");
    let expected = [
        ("error-list.set-scope", "Scope of the list"),
        ("error-list.toggle-errors", "Show or hide errors"),
        ("error-list.toggle-warnings", "Show or hide warnings"),
        ("error-list.toggle-messages", "Show or hide messages"),
        ("error-list.clear-all-filters", "Clear All Filters"),
        ("error-list.select-source", "Source of the entries"),
    ];

    for (command, tooltip) in expected {
        // Act
        let control = shell.control(command);

        // Assert
        assert_eq!(text_in(&control, "tooltip"), tooltip, "command: {command}");
        assert!(control.get("isEnabled").is_some_and(Value::is_boolean), "command: {command}, control: {control}");
    }
    for command in TOGGLES {
        assert_eq!(shell.control(command).get("isEnabled"), Some(&json!(true)), "command: {command}");
    }
}

/// Covers ERRORLIST-002: the controls stand in their order, the search box at the right end.
#[test]
fn toolbar_when_drawn_should_place_the_controls_from_left_to_right() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let [clear, search] = LATER.map(|command| bounds_of(&mut window, control_selector(command)));
    let [scope, source] = [SCOPE, SOURCE].map(|command| bounds_of(&mut window, control_selector(command)));
    let [errors, warnings, messages] = TOGGLES.map(|command| bounds_of(&mut window, control_selector(command)));
    let bounds = [scope, errors, warnings, messages, clear, source, search];
    for pair in bounds.windows(2) {
        assert!(pair[0].right() <= pair[1].left(), "controls overlap or are out of order: {bounds:?}");
    }
    assert_eq!(scope.size.width, source.size.width, "both boxes are as wide");
    assert!(search.left() - source.right() > source.left() - clear.right(), "the search box is not at the right end: {bounds:?}");
}

/// Covers ERRORLIST-002: in a narrow window the search box shrinks, down to 80 px, before anything else changes.
#[test]
fn toolbar_when_the_window_is_narrow_should_shrink_the_search_box_first() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let others = ["error-list.set-scope", "error-list.toggle-errors", "error-list.toggle-messages", "error-list.select-source"].map(control_selector);
    let widest = others.map(|control| bounds_of(&mut window, control).size.width);
    let search_box = control_selector("error-list.search");
    let mut search_widths = vec![bounds_of(&mut window, search_box).size.width];

    for step in 0..=16_u8 {
        // Act
        let width = px(1_500.0) - px(50.0) * f32::from(step);
        window.simulate_resize(size(width, px(1_000.0)));
        window.run_until_parked();

        // Assert
        assert_eq!(others.map(|control| bounds_of(&mut window, control).size.width), widest, "a control shrank in a window {width:?} wide");
        search_widths.push(bounds_of(&mut window, search_box).size.width);
    }
    assert!(search_widths.is_sorted_by(|wider, narrower| wider >= narrower), "widths: {search_widths:?}");
    assert!(search_widths.iter().any(|width| *width < search_widths[0] && *width > px(80.0)), "it does not shrink step by step: {search_widths:?}");
    assert_eq!(search_widths.last(), Some(&px(80.0)), "widths: {search_widths:?}");
}

/// Covers NOTDONE-003 and AGENTS.md rule 30: the controls of later stages say that they do nothing yet, and change nothing, whether run or clicked.
#[test]
fn run_when_a_control_is_of_a_later_stage_should_say_that_it_is_not_implemented() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "error")]).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.select("error", "only");

    for command in LATER {
        // Act
        let outcome = shell.run(command, &[]);
        click(&mut window, control_selector(command));

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "command: {command}, outcome: {outcome:?}");
        assert_eq!((shell.descriptions(), shell.selected()), (vec!["error".to_owned()], vec!["error".to_owned()]), "command: {command}");
    }
}

/// Covers DIAG-055 and ERRORLIST-061: the box says whose entries are shown, and a name that is no source changes nothing.
#[test]
fn run_when_sources_are_chosen_should_say_so_in_the_box() {
    // Arrange
    let shell = ErrorListShell::with_entries([homeless(Severity::Error, "error")]).expect("the shell can be set up");

    for (name, box_text) in [("Build Only", "Build Only"), ("nothing", "Build Only"), ("Live Analysis Only", "Live Analysis Only")] {
        // Act
        let outcome = shell.run(SOURCE, &[("name", name)]);

        // Assert
        assert_eq!(outcome == CommandOutcome::Completed, name == box_text, "name: {name}, outcome: {outcome:?}");
        assert_eq!(text_in(&shell.control(SOURCE), "text"), box_text, "name: {name}");
    }
}

/// Covers DIAG-055: a click on the box opens the list of the sources, and Down and Enter choose the next one.
#[test]
fn click_when_the_box_with_the_sources_is_clicked_should_open_the_list_of_them() {
    // Arrange
    let mut shell = ErrorListShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, control_selector(SOURCE));

    // Assert
    window.simulate_keystrokes("down down enter");
    window.run_until_parked();
    assert_ne!(text_in(&shell.control(SOURCE), "text"), "Build + Live Analysis");
}
