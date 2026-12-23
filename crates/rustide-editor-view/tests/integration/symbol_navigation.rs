//! Integration tests for Go To Definition, Go To Base and Go To Implementation (specs/editor/go-to-definition.md): the
//! commands, keys, clicks, settings, status messages and state.

use std::{path::Path, sync::Arc};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point};
use rustide_commands::CommandOutcome;
use rustide_language::{DescriptionPart, LanguageServiceError, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, place_of, surface_of},
};

/// The setting that allows a click with a modifier key to go to a definition.
const ENABLE_CLICK: &str = "editor.enable-go-to-definition-on-click";

/// The setting that chooses the modifier key for that click.
const CLICK_MODIFIER: &str = "editor.go-to-definition-click-modifier";

/// The commands and the relations they ask the language service for.
const COMMANDS: [(&str, SymbolRelation); 3] = [
    ("edit.go-to-definition", SymbolRelation::Definition),
    ("edit.go-to-base", SymbolRelation::Base),
    ("edit.go-to-implementation", SymbolRelation::Implementation),
];

/// Returns a place in `path` from `start_line`, `start_column` to `end_line`, `end_column`, all counted from 1.
fn location(path: &Path, start_line: u32, start_column: u32, end_line: u32, end_column: u32) -> SymbolLocation {
    location_with_code(path, start_line, start_column, end_line, end_column, "class Target")
}

/// Returns a place in `path` from `start_line`, `start_column` to `end_line`, `end_column`, with `code` as its declaration label.
fn location_with_code(path: &Path, start_line: u32, start_column: u32, end_line: u32, end_column: u32, code: &str) -> SymbolLocation {
    SymbolLocation {
        path: path.to_path_buf(),
        start_line,
        start_column,
        end_line,
        end_column,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
    }
}

/// Returns the state of the Find Symbol Results window, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Returns the status bar text of `fixture`.
fn status_text(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
}

/// Presses and releases the left mouse button at `position` with `modifiers`.
fn click(shell: &mut SurfaceShell, position: Point<Pixels>, modifiers: Modifiers) {
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 });
    shell.draw();
    shell.fixture.settle();
    shell.draw();
}

/// Covers GODEF-001 and GODEF-002: a definition in another file is opened with the caret before its name, and the request went out for the symbol at the caret.
#[test]
fn go_to_definition_when_the_definition_is_in_another_file_should_open_it_with_the_caret_before_the_name() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", "class Use { Target target; }\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);

    // Act
    let outcome = fixture.run("edit.go-to-definition", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let calls = service.symbol_location_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].2, calls[0].3), (rustide_text::ByteOffset::new(12), SymbolRelation::Definition));
    assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()));
    assert_eq!(fixture.status(), "ready");
    assert_eq!(fixture.selection(), (6, 6), "the caret is before the name Target, and nothing is selected");
}

/// Covers GODEF-002 and GODEF-005: a definition in the same file only moves the caret, and the request carries the current version and text.
#[test]
fn go_to_definition_when_the_definition_is_in_the_same_file_should_put_the_caret_before_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let text = "class Target;\nclass Use { Target target; }\n";
    let source = fixture.open("Use.cs", text).expect("the file opens");
    let version = fixture.version();
    fixture.run("editor.set-selection", &[("anchor", "26"), ("head", "26")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&source, 1, 7, 1, 13)]);

    // Act
    let outcome = fixture.run("edit.go-to-definition", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let calls = service.symbol_location_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].1.version().get(), version);
    assert_eq!(calls[0].1.to_text(), text);
    assert_eq!(calls[0].2, rustide_text::ByteOffset::new(26));
    assert_eq!(fixture.active_path(), Some(source.to_string_lossy().into_owned()));
    assert_eq!(fixture.selection(), (6, 6));
}

/// Covers GODEF-001 to GODEF-003 and GODEF-005: Go To Definition and Go To Base ask for their relation and go to what the service returns.
#[test]
fn symbol_navigation_commands_when_given_a_destination_should_ask_for_their_relation_and_go_there() {
    for (command, relation, target_name) in
        [("edit.go-to-definition", SymbolRelation::Definition, "Definition.cs"), ("edit.go-to-base", SymbolRelation::Base, "Base.cs")]
    {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let target = fixture.file(target_name, "class Target;\n").expect("the target file can be written");
        fixture.open("Use.cs", "class Use;\n").expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        service.set_symbol_locations(relation, vec![location(&target, 1, 7, 1, 13)]);

        // Act
        let outcome = fixture.run(command, &[]);
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        let calls = service.symbol_location_calls();
        assert_eq!(calls.last().map(|call| call.3), Some(relation), "{command}");
        assert_eq!(calls.last().map(|call| call.2), Some(rustide_text::ByteOffset::new(0)), "{command}");
        assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()), "{command}");
        assert_eq!(fixture.selection(), (6, 6), "{command}");
    }
}

/// Covers GODEF-004 and GODEF-014: Go To Implementation shows every place in the Find Symbol Results window, grouped, with its titles and columns, and
/// moves neither the caret nor the active document. The toolbar has its own test below.
#[test]
fn go_to_implementation_when_the_service_finds_places_should_show_them_in_the_results_window() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class First;\n").expect("the first file can be written");
    let second = fixture.file("Second.cs", "class Second;\n").expect("the second file can be written");
    let source = fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    service.set_symbol_name("Target");
    service.set_symbol_locations(
        SymbolRelation::Implementation,
        vec![location_with_code(&first, 1, 7, 1, 12, "class First"), location_with_code(&second, 1, 7, 1, 13, "class Second")],
    );

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = results_state(&fixture);
    assert_eq!(state.get("symbol"), Some(&json!("Target")));
    assert_eq!(state.get("title"), Some(&json!("'Target' implementations - Entire solution")));
    assert_eq!(state.get("tabTitle"), Some(&json!("'Target' implementations")));
    assert_eq!(state.get("isShown"), Some(&json!(true)));
    assert_eq!(state.pointer("/groups/0/project"), Some(&json!("Miscellaneous Files")));
    assert_eq!(state.pointer("/groups/0/count"), Some(&json!(2)));
    assert_eq!(state.pointer("/groups/0/isCollapsed"), Some(&json!(false)));
    assert_eq!(state.pointer("/locations/0/code"), Some(&json!("class First")));
    assert_eq!(state.pointer("/locations/0/file"), Some(&json!("First.cs")));
    assert_eq!(state.pointer("/locations/0/line"), Some(&json!(1)));
    assert_eq!(state.pointer("/locations/0/column"), Some(&json!(7)));
    assert_eq!(state.pointer("/locations/0/project"), Some(&json!("Miscellaneous Files")));
    assert_eq!(state.pointer("/locations/0/path"), Some(&json!(first.to_string_lossy().into_owned())));
    assert_eq!(state.pointer("/locations/1/code"), Some(&json!("class Second")));
    assert_eq!(state.pointer("/locations/1/file"), Some(&json!("Second.cs")));
    assert_eq!(state.pointer("/locations/1/line"), Some(&json!(1)));
    assert_eq!(state.pointer("/locations/1/column"), Some(&json!(7)));
    let columns: Vec<&str> = state
        .get("columns")
        .and_then(Value::as_array)
        .map_or_default(|columns| columns.iter().filter_map(|column| column.get("heading").and_then(Value::as_str)).collect());
    assert_eq!(columns, ["Code", "File", "Line", "Col", "Project", "Path"]);
    assert_eq!(state.get("selectedRow"), Some(&Value::Null));
    assert_eq!(fixture.active_path(), Some(source.to_string_lossy().into_owned()), "the command does not move to a file");
    assert_eq!(fixture.selection(), (0, 0), "the caret stays where it was");
}

/// Covers GODEF-016 and GODEF-014: the toolbar of the results has the controls of the capture in its order, with the separators where the capture has
/// them. Only Clear All Filters is shown as pressed, and every control is a placeholder.
#[test]
fn go_to_implementation_when_the_results_show_should_list_the_toolbar_in_the_order_of_the_capture() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class First;\n").expect("the first file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_name("Target");
    let found = vec![location_with_code(&first, 1, 7, 1, 12, "class First"), location_with_code(&first, 1, 7, 1, 12, "class First")];
    service.set_symbol_locations(SymbolRelation::Implementation, found);

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let state = results_state(&fixture);
    let items = state.get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
    let text_of = |item: &Value, key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let commands: Vec<String> = items.iter().filter_map(|item| text_of(item, "command")).collect();
    let expected_commands = ["scope", "copy", "previous-location", "next-location", "clear-all-filters", "group-by", "keep-results", "list-view", "search"];
    assert_eq!(commands, expected_commands.map(|name| format!("symbol-results.{name}")), "GODEF-016");
    let kinds: Vec<String> = items.iter().filter_map(|item| text_of(item, "kind")).collect();
    let boxes_and_buttons = "dropDownBox separator button separator button button separator button separator dropDownBox separator button button";
    assert_eq!(kinds.join(" "), format!("{boxes_and_buttons} searchBox"), "GODEF-016: the separators stand where the capture has them");
    let pressed: Vec<String> = items.iter().filter(|item| item.get("isChecked") == Some(&json!(true))).filter_map(|item| text_of(item, "command")).collect();
    assert_eq!(pressed, ["symbol-results.clear-all-filters"], "GODEF-016");
    let mut controls = items.iter().filter(|item| item.get("command").is_some());
    assert!(controls.all(|item| item.get("isImplemented") == Some(&json!(false))), "the toolbar controls are placeholders: {state}");
}

/// Covers GODEF-004 and GODEF-014: opening a row goes to that place, and opening without a row opens the selected place.
#[test]
fn symbol_results_open_when_given_a_row_or_a_selection_should_open_that_place() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let first = fixture.file("First.cs", "class First;\n").expect("the first file can be written");
    let second = fixture.file("Second.cs", "class Second;\n").expect("the second file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    service.set_symbol_name("Target");
    service.set_symbol_locations(
        SymbolRelation::Implementation,
        vec![location_with_code(&first, 1, 7, 1, 12, "class First"), location_with_code(&second, 1, 7, 1, 13, "class Second")],
    );
    fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Act: a row given directly
    let opened_by_row = fixture.run("symbol-results.open", &[("row", "1")]);
    fixture.settle();
    let after_row = (fixture.active_path(), fixture.selection());

    // Act: a row selected first, then opened without a row
    let selected = fixture.run("symbol-results.select", &[("row", "0")]);
    fixture.settle();
    let selected_row = results_state(&fixture).get("selectedRow").cloned().unwrap_or(Value::Null);
    let opened_selected = fixture.run("symbol-results.open", &[]);
    fixture.settle();

    // Assert
    assert_eq!(opened_by_row, CommandOutcome::Completed);
    assert_eq!(after_row, (Some(second.to_string_lossy().into_owned()), (6, 6)));
    assert_eq!(selected, CommandOutcome::Completed);
    assert_eq!(selected_row, json!(0));
    assert_eq!(opened_selected, CommandOutcome::Completed);
    assert_eq!(fixture.active_path(), Some(first.to_string_lossy().into_owned()));
    assert_eq!(fixture.selection(), (6, 6), "the caret is before the name First");
}

/// Covers GODEF-014: opening without a row or a selection, or a row that does not exist, fails with a message and moves nothing.
#[test]
fn symbol_results_open_when_there_is_no_such_row_should_fail_and_move_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    let source = fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_name("Target");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&target, 1, 7, 1, 13), location(&target, 1, 7, 1, 13)]);
    fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();
    let before = (fixture.active_path(), fixture.selection());

    // Act
    let without_selection = fixture.run("symbol-results.open", &[]);
    let absent_row = fixture.run("symbol-results.open", &[("row", "7")]);

    // Assert
    assert!(matches!(without_selection, CommandOutcome::Failed { .. }), "{without_selection:?}");
    assert!(matches!(absent_row, CommandOutcome::Failed { .. }), "{absent_row:?}");
    assert_eq!(fixture.active_path(), before.0);
    assert_eq!(fixture.active_path(), Some(source.to_string_lossy().into_owned()));
    assert_eq!(fixture.selection(), before.1);
}

/// Covers GODEF-004 and GODEF-014: toggling a project collapses and expands its rows, and an unknown group fails.
#[test]
fn symbol_results_toggle_group_when_called_should_collapse_and_expand_the_project() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.set_symbol_name("Target");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&target, 1, 7, 1, 13), location(&target, 1, 7, 1, 13)]);
    fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Act
    let collapsed = fixture.run("symbol-results.toggle-group", &[("project", "Miscellaneous Files")]);
    fixture.settle();
    let while_collapsed = results_state(&fixture).pointer("/groups/0/isCollapsed").cloned().unwrap_or(Value::Null);
    let expanded = fixture.run("symbol-results.toggle-group", &[("project", "Miscellaneous Files")]);
    fixture.settle();
    let while_expanded = results_state(&fixture).pointer("/groups/0/isCollapsed").cloned().unwrap_or(Value::Null);
    let unknown = fixture.run("symbol-results.toggle-group", &[("project", "No Such Project")]);

    // Assert
    assert_eq!(collapsed, CommandOutcome::Completed);
    assert_eq!(while_collapsed, json!(true));
    assert_eq!(expanded, CommandOutcome::Completed);
    assert_eq!(while_expanded, json!(false));
    assert!(matches!(unknown, CommandOutcome::Failed { .. }), "{unknown:?}");
}

/// Covers GODEF-014: selecting a place whose group is collapsed expands the group and selects the place, in each way of selecting, so that the selected row
/// is on the screen.
#[test]
fn symbol_results_select_when_the_group_of_the_place_is_collapsed_should_expand_the_group_and_select_the_place() {
    for selection in ["only", "toggle", "range"] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        let first = fixture.file("First.cs", "class First;\n").expect("the first file can be written");
        let second = fixture.file("Second.cs", "class Second;\n").expect("the second file can be written");
        fixture.open("Use.cs", "class Use;\n").expect("the file opens");
        service.set_symbol_name("Target");
        service.set_symbol_locations(
            SymbolRelation::Implementation,
            vec![location_with_code(&first, 1, 7, 1, 12, "class First"), location_with_code(&second, 1, 7, 1, 13, "class Second")],
        );
        fixture.run("edit.go-to-implementation", &[]);
        fixture.settle();
        fixture.run("symbol-results.toggle-group", &[("project", "Miscellaneous Files")]);
        let was_collapsed = results_state(&fixture).pointer("/groups/0/isCollapsed").cloned();

        // Act
        let outcome = fixture.run("symbol-results.select", &[("row", "1"), ("selection", selection)]);
        fixture.settle();

        // Assert
        let state = results_state(&fixture);
        assert_eq!(was_collapsed, Some(json!(true)), "{selection}");
        assert_eq!(outcome, CommandOutcome::Completed, "{selection}");
        assert_eq!(state.pointer("/groups/0/isCollapsed"), Some(&json!(false)), "{selection}: the group of the place is expanded");
        assert_eq!(state.get("selectedRow"), Some(&json!(1)), "{selection}: the place is selected");
        assert_eq!(fixture.run("symbol-results.open", &[]), CommandOutcome::Completed, "{selection}: the selected place can be opened");
        fixture.settle();
        assert_eq!(fixture.active_path(), Some(second.to_string_lossy().into_owned()), "{selection}");
    }
}

/// Covers GODEF-001 and GODEF-004: F12, Alt+Home and Ctrl+F12 run the commands while the editor has the focus.
#[test]
fn simulate_keystrokes_when_the_navigation_keys_are_pressed_should_run_their_commands() {
    for (keys, relation, is_panel) in
        [("f12", SymbolRelation::Definition, false), ("alt-home", SymbolRelation::Base, false), ("ctrl-f12", SymbolRelation::Implementation, true)]
    {
        // Arrange
        let mut shell = SurfaceShell::new("Other.txt", "x").expect("the document opens");
        let service = Arc::new(FakeLanguageService::default());
        shell.fixture.classify_csharp_semantically_with(&service);
        let target = shell.fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
        let source = shell.fixture.open("Use.cs", "class Use;\n").expect("the file opens");
        shell.draw();
        shell.surface = surface_of(&shell.fixture).expect("the document shows its text");
        shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        service.set_symbol_name("Target");
        service.set_symbol_locations(relation, vec![location(&target, 1, 7, 1, 13), location(&target, 1, 7, 1, 13)]);

        // Act
        shell.window.simulate_keystrokes(keys);
        shell.draw();
        shell.fixture.settle();
        shell.draw();

        // Assert
        assert_eq!(service.symbol_location_calls().last().map(|call| call.3), Some(relation), "keys: {keys}");
        if is_panel {
            assert_eq!(shell.fixture.active_path(), Some(source.to_string_lossy().into_owned()), "keys: {keys}: the results open instead of moving");
            assert_eq!(results_state(&shell.fixture).get("isShown"), Some(&json!(true)), "keys: {keys}");
        } else {
            assert_eq!(shell.fixture.active_path(), Some(target.to_string_lossy().into_owned()), "keys: {keys}");
            assert_eq!(shell.fixture.selection(), (6, 6), "keys: {keys}");
        }
    }
}

/// Covers GODEF-001: a path argument acts on that open document.
#[test]
fn symbol_navigation_when_given_a_path_should_act_on_that_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    let source = fixture.open("Use.cs", "class Use;\n").expect("the source file opens");
    let source_text = source.to_string_lossy().into_owned();
    fixture.open("Other.cs", "class Other;\n").expect("the other file opens");
    fixture.run("editor.set-selection", &[("path", &source_text), ("anchor", "3"), ("head", "3")]);
    service.set_symbol_locations(SymbolRelation::Base, vec![location(&target, 1, 7, 1, 13)]);

    // Act
    let outcome = fixture.run("edit.go-to-base", &[("path", &source_text)]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let calls = service.symbol_location_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].1.to_text(), "class Use;\n");
    assert_eq!(calls[0].2, rustide_text::ByteOffset::new(3));
    assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()));
    assert_eq!(fixture.selection(), (6, 6));
}

/// Covers GODEF-001: without a language service the command fails and nothing moves.
#[test]
fn symbol_navigation_when_the_file_has_no_language_service_should_fail_and_move_nothing() {
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "plain text").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "2"), ("head", "2")]);
    let before = fixture.selection();

    for (command, _) in COMMANDS {
        // Act
        let outcome = fixture.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command}: {outcome:?}");
        assert_eq!(fixture.selection(), before, "{command}");
    }
}

/// Covers GODEF-002 to GODEF-004: when the service finds no destination, nothing moves and the status bar says so.
#[test]
fn symbol_navigation_when_there_is_no_destination_should_say_so_and_move_nothing() {
    let cases = [
        ("edit.go-to-definition", "No definition found in source."),
        ("edit.go-to-base", "No base symbol found in source."),
        ("edit.go-to-implementation", "No implementation found in source."),
    ];

    for (command, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let service = Arc::new(FakeLanguageService::default());
        fixture.classify_csharp_semantically_with(&service);
        fixture.open("Use.cs", "class Use;\n").expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", "2"), ("head", "2")]);
        let before = (fixture.active_path(), fixture.selection());

        // Act
        let outcome = fixture.run(command, &[]);
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!((fixture.active_path(), fixture.selection()), before, "{command}");
        assert_eq!(status_text(&fixture), expected, "{command}");
    }
}

/// Covers GODEF-005: a failure from the language service is reported and moves nothing.
#[test]
fn symbol_navigation_when_the_language_service_fails_should_report_it_and_move_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.hold_symbol_locations();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    let before = (fixture.active_path(), fixture.selection());
    let outcome = fixture.run("edit.go-to-definition", &[]);

    // Act
    service.answer_symbol_locations_with(0, Err(LanguageServiceError::Failed { message: "the document is not compiled".to_owned() }));
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.active_path(), before.0);
    assert_eq!(fixture.selection(), before.1);
    let message = status_text(&fixture);
    assert!(message.contains("Go To Definition failed") && message.contains("the document is not compiled"), "{message}");
}

/// Covers GODEF-005: an answer for a text that changed meanwhile is dropped.
#[test]
fn symbol_navigation_when_the_text_changes_before_the_answer_should_drop_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    let source = fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.hold_symbol_locations();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    let outcome = fixture.run("edit.go-to-definition", &[]);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.active_path(), Some(source.to_string_lossy().into_owned()), "the late answer moved nothing");
}

/// Covers GODEF-005: a second request cancels the first, and a closed document cancels its request.
#[test]
fn symbol_navigation_when_a_new_request_starts_or_the_document_closes_should_cancel_the_old_one() {
    // Arrange: a second request replaces the first.
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.hold_symbol_locations();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    service.set_symbol_locations(SymbolRelation::Base, vec![location(&target, 1, 7, 1, 13)]);
    fixture.run("edit.go-to-definition", &[]);
    let first_started = service.symbol_location_calls().len();

    // Act
    fixture.run("edit.go-to-base", &[]);
    let first_cancelled = service.is_symbol_locations_cancelled(0);
    service.answer_symbol_locations(1);
    fixture.settle();

    // Assert
    assert_eq!(first_started, 1);
    assert!(first_cancelled, "the first request is cancelled when the second starts");
    assert_eq!(fixture.selection(), (6, 6), "the second request still went to its destination");

    // Arrange: closing the document cancels its pending request.
    let closing_fixture = EditorFixture::new().expect("the shell can be set up");
    let closing_service = Arc::new(FakeLanguageService::default());
    closing_fixture.classify_csharp_semantically_with(&closing_service);
    let source = closing_fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    closing_service.hold_symbol_locations();
    closing_service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    closing_fixture.run("edit.go-to-definition", &[]);

    // Act
    closing_fixture.run("window.close-document", &[("path", &source.to_string_lossy())]);

    // Assert
    assert!(closing_service.is_symbol_locations_cancelled(0), "closing the document cancels its request");
}

/// Covers GODEF-005: a change of the text cancels the request under way also when it takes an earlier change back.
#[test]
fn undo_when_a_request_for_places_is_under_way_should_cancel_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "x")]);
    service.hold_symbol_locations();
    fixture.run("edit.go-to-definition", &[]);
    let was_cancelled_before = service.is_symbol_locations_cancelled(0);

    // Act
    let undone = fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(undone, CommandOutcome::Completed);
    assert!(!was_cancelled_before, "the request is under way until the text changes");
    assert!(service.is_symbol_locations_cancelled(0), "taking the change back cancels the request for the text with it");
}

/// Covers GODEF-005: what leaves the text as it is cancels nothing. A request stays under way while the caret moves, and its answer is gone to.
#[test]
fn set_selection_when_a_request_for_places_is_under_way_should_leave_it_under_way() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", "class Use;\n").expect("the file opens");
    service.hold_symbol_locations();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    fixture.run("edit.go-to-definition", &[]);

    // Act
    fixture.run("editor.set-selection", &[("anchor", "3"), ("head", "3")]);
    let is_cancelled = service.is_symbol_locations_cancelled(0);
    service.answer_symbol_locations(0);
    fixture.settle();

    // Assert
    assert!(!is_cancelled, "moving the caret changes no text");
    assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()), "the answer is gone to");
}

/// Covers GODEF-007: the two settings are registered with their defaults, choices and page.
#[test]
fn options_settings_when_read_should_list_the_click_settings_with_their_values() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);
    let find = |name: &str| settings.as_array().and_then(|all| all.iter().find(|setting| setting.get("name") == Some(&json!(name)))).cloned();

    // Assert
    let enabled = find(ENABLE_CLICK).expect("the click setting is listed");
    assert_eq!(enabled.get("value"), Some(&json!(true)));
    assert_eq!(enabled.get("default"), Some(&json!(true)));
    assert_eq!(enabled.get("page"), Some(&json!("text-editor.general")));
    assert_eq!(enabled.get("label"), Some(&json!("Enable mouse click to perform Go to Definition")));
    assert_eq!(enabled.get("allowed"), Some(&json!({ "kind": "boolean" })));
    let modifier = find(CLICK_MODIFIER).expect("the modifier setting is listed");
    assert_eq!(modifier.get("value"), Some(&json!("ctrl")));
    assert_eq!(modifier.get("default"), Some(&json!("ctrl")));
    assert_eq!(modifier.get("allowed"), Some(&json!({ "kind": "choice", "values": ["alt", "ctrl", "ctrl-alt"] })));
}

/// Covers GODEF-007: with the setting on, a click with the chosen modifier key goes to the definition; otherwise it does what a click does.
#[test]
fn pointer_down_when_a_click_carries_the_chosen_modifier_should_go_to_the_definition() {
    let cases = [
        ("default settings, Ctrl+click", None, Modifiers { control: true, ..Modifiers::default() }, true),
        ("default settings, plain click", None, Modifiers::none(), false),
        ("click off, Ctrl+click", Some((ENABLE_CLICK, json!(false))), Modifiers { control: true, ..Modifiers::default() }, false),
        ("Alt chosen, Ctrl+click", Some((CLICK_MODIFIER, json!("alt"))), Modifiers { control: true, ..Modifiers::default() }, false),
        ("Alt chosen, Alt+click", Some((CLICK_MODIFIER, json!("alt"))), Modifiers { alt: true, ..Modifiers::default() }, true),
        ("Ctrl+Alt chosen, Alt+click", Some((CLICK_MODIFIER, json!("ctrl-alt"))), Modifiers { alt: true, ..Modifiers::default() }, false),
        ("Ctrl+Alt chosen, Ctrl+Alt+click", Some((CLICK_MODIFIER, json!("ctrl-alt"))), Modifiers { control: true, alt: true, ..Modifiers::default() }, true),
    ];

    for (case, setting, modifiers, should_navigate) in cases {
        // Arrange
        let mut shell = SurfaceShell::new("Other.txt", "x").expect("the document opens");
        let service = Arc::new(FakeLanguageService::default());
        shell.fixture.classify_csharp_semantically_with(&service);
        let target = shell.fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
        let source = shell.fixture.open("Use.cs", "class Shelf { void Fill() { Shelf s; } }\n").expect("the file opens").to_string_lossy().into_owned();
        shell.draw();
        shell.surface = surface_of(&shell.fixture).expect("the document shows its text");
        if let Some((name, value)) = setting {
            shell.fixture.choose_setting(name, value);
        }
        service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
        let position = place_of(&mut shell, 6..7);

        // Act
        click(&mut shell, position, modifiers);

        // Assert
        let active = shell.fixture.active_path().unwrap_or_default();
        let calls = service.symbol_location_calls().len();
        if should_navigate {
            assert_eq!(active, target.to_string_lossy(), "case: {case}");
            assert_eq!(shell.fixture.selection(), (6, 6), "case: {case}");
            assert_eq!(calls, 1, "case: {case}");
        } else {
            assert_eq!(active, source, "case: {case}");
            assert_eq!(calls, 0, "case: {case}");
        }
    }
}

/// Covers EDCTX-003 and GODEF-002: choosing Go To Definition from the menu opened by a right click runs the command.
#[test]
fn context_menu_when_go_to_definition_is_chosen_should_go_to_the_definition() {
    // Arrange
    let mut shell = SurfaceShell::new("Other.txt", "x").expect("the document opens");
    let service = Arc::new(FakeLanguageService::default());
    shell.fixture.classify_csharp_semantically_with(&service);
    let target = shell.fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    shell.fixture.open("Use.cs", "class Shelf { void Fill() { Shelf s; } }\n").expect("the file opens");
    shell.draw();
    shell.surface = surface_of(&shell.fixture).expect("the document shows its text");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    let position = place_of(&mut shell, 6..7);
    let modifiers = Modifiers::none();
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 });
    shell.draw();
    let row = shell.window.debug_bounds("menu-0-row-5").expect("the Go To Definition row is drawn");

    // Act
    shell.window.simulate_click(row.center(), Modifiers::none());
    shell.draw();
    shell.fixture.settle();
    shell.draw();

    // Assert
    assert_eq!(shell.fixture.active_path(), Some(target.to_string_lossy().into_owned()));
    assert_eq!(shell.fixture.selection(), (6, 6));
    assert_eq!(service.symbol_location_calls().len(), 1);
}
