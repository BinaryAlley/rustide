//! Integration tests for the sweep of the Find Symbol Results window (specs/editor/go-to-definition.md: GODEF-004 and GODEF-014): the commands
//! `symbol-results.select` and `symbol-results.toggle-group` with every kind of argument, the mouse and the Enter key on a place and on a heading, and
//! what new results do to the old ones.

use std::{path::Path, sync::Arc};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext};
use rustide_commands::{AgentAccess, CommandId, CommandOutcome};
use rustide_language::{DescriptionPart, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::editor_fixture::EditorFixture;

/// The heading of the group that the places of these tests stand under, since no solution is open.
const GROUP: &str = "Miscellaneous Files";

/// Returns the place of the name on line `line` of `path`, columns 7 to 10, labelled `code`.
fn location(path: &Path, line: u32, code: &str) -> SymbolLocation {
    let code = vec![DescriptionPart { text: code.to_owned(), classification: None }];
    SymbolLocation { path: path.to_path_buf(), start_line: line, start_column: 7, end_line: line, end_column: 10, code }
}

/// Returns a shell in which Go To Implementation has shown three places of `Places.cs`, with the path of that file.
///
/// # Errors
///
/// Returns why the shell could not be set up or a file could not be written or opened.
fn shell_with_results() -> Result<(EditorFixture, Arc<FakeLanguageService>, String), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let places = fixture.file("Places.cs", "class One;\nclass Two;\nclass Six;\n")?;
    fixture.open("Use.cs", "class Use;\n")?;
    service.set_symbol_name("Target");
    let found = vec![location(&places, 1, "class One"), location(&places, 2, "class Two"), location(&places, 3, "class Six")];
    service.set_symbol_locations(SymbolRelation::Implementation, found);
    fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();
    Ok((fixture, service, places.to_string_lossy().into_owned()))
}

/// Returns the state of the Find Symbol Results window, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Returns the field `selectedRow` of the state of the results.
fn selected_row(fixture: &EditorFixture) -> Value {
    results_state(fixture).get("selectedRow").cloned().unwrap_or(Value::Null)
}

/// Returns whether the state says that the group of the results is collapsed.
fn is_collapsed(fixture: &EditorFixture) -> Value {
    results_state(fixture).pointer("/groups/0/isCollapsed").cloned().unwrap_or(Value::Null)
}

/// Returns the field `isSelected` of every item of the list `name` in the state of the results, `locations` or `groups`, in the order of the list.
fn selected_flags(fixture: &EditorFixture, name: &str) -> Vec<Value> {
    let state = results_state(fixture);
    let items = state.get(name).and_then(Value::as_array).cloned().unwrap_or_default();
    items.iter().map(|item| item.get("isSelected").cloned().unwrap_or(Value::Null)).collect()
}

/// Presses and releases the left mouse button `click_count` times in the middle of the row of the results that is drawn under the name `row`.
///
/// # Panics
///
/// Panics when the row is not drawn, which makes the test fail.
#[expect(clippy::expect_used, reason = "a row that is not drawn must fail the test that clicks it")]
fn click_row(window: &mut VisualTestContext, row: &'static str, click_count: usize) {
    let drawn = window.debug_bounds(row).expect("the row is drawn");
    let (position, modifiers) = (drawn.center(), Modifiers::none());
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    window.run_until_parked();
}

/// Covers GODEF-014 and AGENTS.md rule 63: the commands of the results are registered with their arguments, work, and need no permission of an agent.
#[test]
fn command_when_a_command_of_the_results_is_looked_up_should_have_its_arguments_and_no_permission() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let cases = [
        ("symbol-results.open", vec![("row", false)]),
        ("symbol-results.toggle-group", vec![("project", true)]),
        ("symbol-results.select", vec![("row", false), ("group", false), ("selection", false)]),
    ];

    for (id, expected) in cases {
        // Act
        let command = fixture.command(id).expect("the command is registered");

        // Assert
        let parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect();
        assert_eq!(parameters, expected, "{id}");
        assert_eq!(command.agent_access, AgentAccess::Harmless, "{id}");
        assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))), "{id}");
    }
}

/// Covers GODEF-014: `symbol-results.select` fails when neither or both of `row` and `group` are given, when there is no such place or group, and when
/// `selection` is unknown; the selection stays as it was.
#[test]
fn symbol_results_select_when_the_arguments_name_no_row_should_fail_and_keep_the_selection() {
    // Arrange
    let (fixture, _, _) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.select", &[("row", "1")]);
    let cases: [(&str, &[(&str, &str)]); 7] = [
        ("neither a row nor a group", &[]),
        ("both a row and a group", &[("row", "0"), ("group", GROUP)]),
        ("a row past the last place", &[("row", "3")]),
        ("a row that is no number", &[("row", "first")]),
        ("a negative row", &[("row", "-1")]),
        ("a group that is not there", &[("group", "No Such Project")]),
        ("a selection that is not known", &[("row", "0"), ("selection", "all")]),
    ];

    for (case, arguments) in cases {
        // Act
        let outcome = fixture.run("symbol-results.select", arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {outcome:?}");
        assert_eq!(selected_row(&fixture), json!(1), "case: {case}");
    }
}

/// Covers GODEF-014: `symbol-results.select` with `group` selects the heading in place of the place that was selected, so no place is selected then.
#[test]
fn symbol_results_select_when_given_a_group_should_select_its_heading_in_place_of_the_place() {
    // Arrange
    let (fixture, _, _) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.select", &[("row", "1")]);
    let selected_before = selected_row(&fixture);

    // Act
    let outcome = fixture.run("symbol-results.select", &[("group", GROUP)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((selected_before, selected_row(&fixture)), (json!(1), Value::Null));
    assert_eq!(is_collapsed(&fixture), json!(false), "selecting a heading collapses nothing");
}

/// Covers GODEF-014: `selection` takes `only`, `toggle` and `range`, and the row that was selected last is the one that `symbol-results.open` opens.
#[test]
fn symbol_results_select_when_the_selection_is_only_toggle_or_range_should_make_the_row_the_selected_one() {
    for selection in ["only", "toggle", "range"] {
        // Arrange
        let (fixture, _, places) = shell_with_results().expect("the shell can be set up");
        fixture.run("symbol-results.select", &[("row", "0")]);

        // Act
        let outcome = fixture.run("symbol-results.select", &[("row", "2"), ("selection", selection)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{selection}");
        assert_eq!(selected_row(&fixture), json!(2), "{selection}");
        assert_eq!(fixture.run("symbol-results.open", &[]), CommandOutcome::Completed, "{selection}");
        fixture.settle();
        assert_eq!(fixture.active_path(), Some(places), "{selection}");
        assert_eq!(fixture.selection(), (28, 28), "{selection}: the caret is before the name Six on line 3");
    }
}

/// Covers GODEF-014 and AGENTS.md rule 30: selecting a place whose group is collapsed completes although no row is selected afterwards, as the state says;
/// it must select the place or fail.
#[test]
fn symbol_results_select_when_the_place_is_in_a_collapsed_group_should_select_it_or_fail() {
    // Arrange
    let (fixture, _, _) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.toggle-group", &[("project", GROUP)]);

    // Act
    let outcome = fixture.run("symbol-results.select", &[("row", "1")]);

    // Assert
    let selected = selected_row(&fixture);
    let has_selected_it = outcome == CommandOutcome::Completed && selected == json!(1);
    let has_failed = matches!(outcome, CommandOutcome::Failed { .. }) && selected == Value::Null;
    assert!(has_selected_it || has_failed, "the command ended with {outcome:?} and the selected row is {selected}");
}

/// Covers GODEF-014: `symbol-results.toggle-group` fails without its argument `project` and collapses nothing.
#[test]
fn symbol_results_toggle_group_when_no_project_is_given_should_fail_and_collapse_nothing() {
    // Arrange
    let (fixture, _, _) = shell_with_results().expect("the shell can be set up");

    // Act
    let outcome = fixture.run("symbol-results.toggle-group", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(is_collapsed(&fixture), json!(false));
}

/// Covers GODEF-014: collapsing the group of the selected place leaves no place selected, so `symbol-results.open` without a row fails and moves nothing,
/// while a row given by its position still opens.
#[test]
fn symbol_results_open_when_the_group_of_the_selected_place_is_collapsed_should_fail_without_a_row_and_open_a_given_row() {
    // Arrange
    let (fixture, _, places) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.select", &[("row", "1")]);
    fixture.run("symbol-results.toggle-group", &[("project", GROUP)]);
    let before = (fixture.active_path(), fixture.selection());

    // Act
    let without_a_row = fixture.run("symbol-results.open", &[]);
    fixture.settle();
    let after_without_a_row = (fixture.active_path(), fixture.selection());
    let with_a_row = fixture.run("symbol-results.open", &[("row", "1")]);
    fixture.settle();

    // Assert
    assert_eq!(selected_row(&fixture), Value::Null);
    assert!(matches!(without_a_row, CommandOutcome::Failed { .. }), "{without_a_row:?}");
    assert_eq!(after_without_a_row, before);
    assert_eq!(with_a_row, CommandOutcome::Completed);
    assert_eq!((fixture.active_path(), fixture.selection()), (Some(places), (17, 17)), "the caret is before the name Two on line 2");
}

/// Covers GODEF-004 and GODEF-014: new results expand every group and select nothing, whatever was collapsed and selected before.
#[test]
fn go_to_implementation_when_new_results_replace_old_ones_should_expand_the_groups_and_select_nothing() {
    // Arrange
    let (fixture, service, _) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.select", &[("row", "2")]);
    fixture.run("symbol-results.toggle-group", &[("project", GROUP)]);
    let other = fixture.file("Other.cs", "class Ten;\nclass Won;\n").expect("the file can be written");
    service.set_symbol_name("Other");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&other, 1, "class Ten"), location(&other, 2, "class Won")]);

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Assert
    let state = results_state(&fixture);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.get("symbol"), Some(&json!("Other")));
    assert_eq!(state.pointer("/groups/0/count"), Some(&json!(2)));
    assert_eq!((is_collapsed(&fixture), selected_row(&fixture)), (json!(false), Value::Null));
    assert_eq!(state.get("locations").and_then(Value::as_array).map(Vec::len), Some(2));
}

/// Covers GODEF-004: a single click on a place selects it and opens nothing, and Enter then opens its file at the place.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_on_a_place_that_a_click_selected_should_open_it() {
    // Arrange
    let (mut fixture, _, places) = shell_with_results().expect("the shell can be set up");
    let mut window = fixture.open_dock_window();
    let before = fixture.active_path();

    // Act
    click_row(&mut window, "symbol-results-row-2", 1);
    let after_the_click = (selected_row(&fixture), fixture.active_path());
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    fixture.settle();

    // Assert
    assert_eq!(after_the_click, (json!(1), before), "the click selects the second place and opens nothing");
    assert_eq!((fixture.active_path(), fixture.selection()), (Some(places), (17, 17)), "Enter opens the place, with the caret before the name Two on line 2");
}

/// Covers GODEF-004: a single click on a heading selects it and collapses nothing; Enter on it collapses its rows, Enter again expands them, and a
/// double-click collapses them too.
#[test]
fn simulate_keystrokes_when_enter_is_pressed_on_a_heading_should_collapse_and_expand_its_rows_as_a_double_click_does() {
    // Arrange
    let (mut fixture, _, _) = shell_with_results().expect("the shell can be set up");
    let mut window = fixture.open_dock_window();
    let before = fixture.active_path();

    // Act
    click_row(&mut window, "symbol-results-row-0", 1);
    let after_the_click = (is_collapsed(&fixture), selected_row(&fixture));
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let after_enter = is_collapsed(&fixture);
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let after_enter_again = is_collapsed(&fixture);
    click_row(&mut window, "symbol-results-row-0", 2);
    let after_the_double_click = is_collapsed(&fixture);

    // Assert
    assert_eq!(after_the_click, (json!(false), Value::Null), "the click selects the heading, collapses nothing and selects no place");
    assert_eq!((after_enter, after_enter_again), (json!(true), json!(false)));
    assert_eq!(after_the_double_click, json!(true));
    assert_eq!(fixture.active_path(), before, "a heading opens no file");
}

/// Covers GODEF-014 and AGENTS.md rule 61: the state says of every place whether it is selected, so that a selection of several rows is read whole, and
/// `selectedRow` names the place that was selected last.
#[test]
fn symbol_results_select_when_several_places_are_selected_should_say_of_each_place_whether_it_is_selected() {
    let cases = [("toggle", [true, false, true]), ("range", [true, true, true])];

    for (selection, expected) in cases {
        // Arrange
        let (fixture, _, _) = shell_with_results().expect("the shell can be set up");
        let before = selected_flags(&fixture, "locations");
        fixture.run("symbol-results.select", &[("row", "0")]);

        // Act
        let outcome = fixture.run("symbol-results.select", &[("row", "2"), ("selection", selection)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{selection}");
        assert_eq!(before, [json!(false), json!(false), json!(false)], "{selection}: new results have no selected place");
        assert_eq!(selected_flags(&fixture, "locations"), expected.map(Value::Bool), "{selection}");
        assert_eq!(selected_flags(&fixture, "groups"), [json!(false)], "{selection}: the heading is not selected");
        assert_eq!(selected_row(&fixture), json!(2), "{selection}: the place that was selected last");
    }
}

/// Covers GODEF-014 and AGENTS.md rule 61: the state says that a heading is selected, also beside a selected place; `symbol-results.open` without a row
/// then has no place to open, because the row that was selected last is the heading: it fails, moves nothing, and `selectedRow` is null.
#[test]
fn symbol_results_select_when_a_heading_is_selected_beside_a_place_should_say_so_and_leave_no_place_to_open() {
    // Arrange
    let (fixture, _, _) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.select", &[("row", "1")]);
    let before = (fixture.active_path(), fixture.selection());

    // Act
    let selected = fixture.run("symbol-results.select", &[("group", GROUP), ("selection", "toggle")]);
    let opened = fixture.run("symbol-results.open", &[]);
    fixture.settle();

    // Assert
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(selected_flags(&fixture, "groups"), [json!(true)], "the heading is selected");
    assert_eq!(selected_flags(&fixture, "locations"), [json!(false), json!(true), json!(false)], "the place stays selected beside it");
    assert_eq!(selected_row(&fixture), Value::Null, "the row that was selected last is no place");
    assert!(matches!(opened, CommandOutcome::Failed { .. }), "{opened:?}");
    assert_eq!((fixture.active_path(), fixture.selection()), before, "nothing opens and nothing moves");
}

/// Covers GODEF-014: a selected place whose group is collapsed is not on the screen, so the state does not call it selected; it is selected again, and the
/// one that `symbol-results.open` opens, when the group is expanded.
#[test]
fn symbol_results_toggle_group_when_the_group_of_a_selected_place_is_collapsed_and_expanded_should_hide_and_show_its_selection() {
    // Arrange
    let (fixture, _, _) = shell_with_results().expect("the shell can be set up");
    fixture.run("symbol-results.select", &[("row", "1")]);

    // Act
    fixture.run("symbol-results.toggle-group", &[("project", GROUP)]);
    let while_collapsed = (selected_flags(&fixture, "locations"), selected_flags(&fixture, "groups"), selected_row(&fixture));
    fixture.run("symbol-results.toggle-group", &[("project", GROUP)]);
    let expanded_again = (selected_flags(&fixture, "locations"), selected_flags(&fixture, "groups"), selected_row(&fixture));

    // Assert
    assert_eq!(while_collapsed, (vec![json!(false), json!(false), json!(false)], vec![json!(false)], Value::Null));
    assert_eq!(expanded_again, (vec![json!(false), json!(true), json!(false)], vec![json!(false)], json!(1)));
}
