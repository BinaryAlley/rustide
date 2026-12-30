//! Integration tests for the sweep of Go To Definition, Go To Base and Go To Implementation (specs/editor/go-to-definition.md: GODEF-001, GODEF-002,
//! GODEF-004 to GODEF-007 and GODEF-013): requirements that had no test, and what the sweep found built otherwise than written.

use std::{cell::RefCell, path::Path, rc::Rc, sync::Arc};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point};
use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOutcome};
use rustide_language::{DescriptionPart, LanguageServiceError, SymbolLocation, SymbolLocations, SymbolRelation, fixtures::FakeLanguageService};
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, place_of, surface_of},
};

/// The text of the document that the commands run in: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The commands, each with its label, its shortcut and the relation it asks the language service for.
const COMMANDS: [(&str, &str, &str, SymbolRelation); 3] = [
    ("edit.go-to-definition", "Go To Definition", "F12", SymbolRelation::Definition),
    ("edit.go-to-base", "Go To Base", "Alt+Home", SymbolRelation::Base),
    ("edit.go-to-implementation", "Go To Implementation", "Ctrl+F12", SymbolRelation::Implementation),
];

/// Returns a place in `path` from `start_line`, `start_column` to `end_line`, `end_column`, all counted from 1, labelled `class Target`.
fn location(path: &Path, start_line: u32, start_column: u32, end_line: u32, end_column: u32) -> SymbolLocation {
    let code = vec![DescriptionPart { text: "class Target".to_owned(), classification: None }];
    SymbolLocation { path: path.to_path_buf(), start_line, start_column, end_line, end_column, code }
}

/// Returns a shell whose C# files have the language service that is returned with it.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn shell() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    Ok((fixture, service))
}

/// Returns the state of the Find Symbol Results window, as automation reads it.
fn results_state(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "symbol-results.window")).unwrap_or(Value::Null)
}

/// Returns the status bar text of `fixture`.
fn status_text(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
}

/// Clicks the left mouse button at `position` while the keys `modifiers` are held, and lets what the click started come to its end.
fn click(shell: &mut SurfaceShell, position: Point<Pixels>, modifiers: Modifiers) {
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 });
    shell.draw();
    shell.fixture.settle();
    shell.draw();
}

/// Returns how many documents are open.
fn document_count(fixture: &EditorFixture) -> usize {
    let documents = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
    documents.get("documents").and_then(Value::as_array).map_or(0, Vec::len)
}

/// Covers GODEF-001: the three commands are registered with their labels and shortcuts in the key context of the text editor, take the optional argument
/// `path`, work, and need no permission of an agent.
#[test]
fn command_when_a_navigation_command_is_looked_up_should_have_its_label_shortcut_argument_and_no_permission() {
    // Arrange
    let (fixture, _) = shell().expect("the shell can be set up");

    for (id, label, shortcut, _) in COMMANDS {
        // Act
        let command = fixture.command(id).expect("the command is registered");

        // Assert
        assert_eq!((command.label, command.shortcut), (label, Some(shortcut)), "{id}");
        assert!(command.shortcut_context.is_some(), "{id}: the shortcut belongs to the text editor");
        let parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect();
        assert_eq!(parameters, [("path", false)], "{id}");
        assert_eq!(command.agent_access, AgentAccess::Harmless, "{id}");
        assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))), "{id}");
    }
}

/// Covers GODEF-001: the commands are enabled only while a document that the text editor shows is active.
#[test]
fn is_enabled_when_no_document_is_open_should_be_false_and_true_once_one_is() {
    // Arrange
    let (fixture, _) = shell().expect("the shell can be set up");
    let enabled = |shown: &EditorFixture| COMMANDS.map(|(id, ..)| shown.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id))));

    // Act
    let without_a_document = enabled(&fixture);
    fixture.open("Use.cs", USE).expect("the file opens");
    let with_a_document = enabled(&fixture);

    // Assert
    assert_eq!(without_a_document, [false; 3]);
    assert_eq!(with_a_document, [true; 3]);
}

/// Covers GODEF-001: while the text of the document is still loading, the commands are not enabled, fail with a message, ask the language service nothing
/// and move nothing.
#[test]
fn symbol_navigation_when_the_document_is_still_loading_should_fail_with_a_message_and_ask_nothing() {
    for (command, ..) in COMMANDS {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        let path = fixture.file("Use.cs", USE).expect("the file can be written");
        let opening = CommandArguments::default().with("path", path.to_string_lossy().as_ref());
        fixture.context.update(|app| CommandDispatcher::run(CommandId::new("file.open-file"), &opening, app));
        let status_before = fixture.status();
        let is_enabled_before = fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(command)));

        // Act
        let outcome = fixture.context.update(|app| CommandDispatcher::run(CommandId::new(command), &CommandArguments::default(), app));
        fixture.settle();

        // Assert
        assert_eq!((status_before.as_str(), is_enabled_before), ("loading", false), "{command}");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{command}: {outcome:?}");
        assert_eq!(service.symbol_location_calls().len(), 0, "{command}");
        assert_eq!((fixture.status().as_str(), fixture.selection()), ("ready", (0, 0)), "{command}");
    }
}

/// Covers GODEF-002: the caret stands before the first character of the name, and nothing is selected.
#[test]
fn go_to_definition_when_the_place_spans_a_name_should_put_the_caret_before_it_and_select_nothing() {
    // Arrange
    let (fixture, service) = shell().expect("the shell can be set up");
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", USE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);

    // Act
    fixture.run("edit.go-to-definition", &[]);
    fixture.settle();

    // Assert
    assert_eq!(fixture.selection(), (6, 6), "the caret is before the name Target, and nothing is selected");
}

/// Covers GODEF-002: a file that is open already is brought to the front, and no second copy of it opens.
#[test]
fn go_to_definition_when_the_file_of_the_place_is_open_already_should_activate_it_without_a_second_copy() {
    // Arrange
    let (fixture, service) = shell().expect("the shell can be set up");
    let target = fixture.open("Target.cs", "class Target;\n").expect("the target file opens");
    fixture.open("Use.cs", USE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    let count_before = document_count(&fixture);

    // Act
    let outcome = fixture.run("edit.go-to-definition", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()));
    assert_eq!(document_count(&fixture), count_before);
}

/// Covers GODEF-002 and GODEF-003: the move is a jump in the navigation history, so Navigate Backward returns to where the caret was, from another file
/// and from a place far away in the same file.
#[test]
fn navigate_backward_when_a_command_went_to_a_place_should_return_to_where_the_caret_was() {
    let far_text = format!("{USE}{}class Target;\n", "// a line between\n".repeat(40));
    let cases = [("edit.go-to-definition", SymbolRelation::Definition, false), ("edit.go-to-base", SymbolRelation::Base, true)];

    for (command, relation, is_in_the_same_file) in cases {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        let other = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
        let source = fixture.open("Use.cs", &far_text).expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        let place = if is_in_the_same_file { location(&source, 42, 7, 42, 13) } else { location(&other, 1, 7, 1, 13) };
        service.set_symbol_locations(relation, vec![place]);
        fixture.run(command, &[]);
        fixture.settle();
        let after_going = (fixture.active_path(), fixture.selection());

        // Act
        let outcome = fixture.run("view.navigate-backward", &[]);
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_ne!(after_going, (Some(source.to_string_lossy().into_owned()), (12, 12)), "{command}: the command went somewhere");
        assert_eq!((fixture.active_path(), fixture.selection()), (Some(source.to_string_lossy().into_owned()), (12, 12)), "{command}");
    }
}

/// Covers GODEF-004: Go To Definition and Go To Base go to their place directly and leave the results window closed and empty.
#[test]
fn symbol_navigation_when_definition_or_base_finds_places_should_not_open_the_results_window() {
    for (command, _, _, relation) in COMMANDS.into_iter().take(2) {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        let target = fixture.file("Target.cs", "class Target;\nclass Target2;\n").expect("the target file can be written");
        fixture.open("Use.cs", USE).expect("the file opens");
        service.set_symbol_name("Target");
        service.set_symbol_locations(relation, vec![location(&target, 1, 7, 1, 13), location(&target, 2, 7, 2, 14)]);

        // Act
        fixture.run(command, &[]);
        fixture.settle();

        // Assert
        let state = results_state(&fixture);
        assert_eq!((state.get("isShown"), state.get("locations")), (Some(&json!(false)), Some(&json!([]))), "{command}: {state}");
        assert_eq!(state.get("tabTitle"), Some(&json!("Find Symbol Results")), "{command}");
        assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()), "{command}: the first place is gone to");
    }
}

/// Covers GODEF-005: when a later answer holds no place, the results window stays as it was and the status bar says that nothing was found.
#[test]
fn go_to_implementation_when_a_later_answer_holds_no_place_should_leave_the_results_as_they_were() {
    // Arrange
    let (fixture, service) = shell().expect("the shell can be set up");
    let target = fixture.file("Target.cs", "class Target;\nclass Target2;\n").expect("the target file can be written");
    fixture.open("Use.cs", USE).expect("the file opens");
    service.set_symbol_name("Target");
    service.set_symbol_locations(SymbolRelation::Implementation, vec![location(&target, 1, 7, 1, 13), location(&target, 2, 7, 2, 14)]);
    fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();
    fixture.run("symbol-results.select", &[("row", "1")]);
    let shown_before = results_state(&fixture);
    service.set_symbol_name("Other");
    service.set_symbol_locations(SymbolRelation::Implementation, Vec::new());

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown_before.get("selectedRow"), Some(&json!(1)));
    assert_eq!(results_state(&fixture), shown_before);
    assert_eq!(status_text(&fixture), "No implementation found in source.");
}

/// Covers GODEF-004 and GODEF-005: a symbol that nothing implements is gone to where it is declared, by a second question about the same text and position,
/// and nothing is said.
#[test]
fn go_to_implementation_when_nothing_implements_the_symbol_should_go_to_its_declaration_and_say_nothing() {
    // Arrange
    let (fixture, service) = shell().expect("the shell can be set up");
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    fixture.open("Use.cs", USE).expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_name("Target");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
    let said_before = status_text(&fixture);

    // Act
    let outcome = fixture.run("edit.go-to-implementation", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let calls = service.symbol_location_calls();
    let asked: Vec<SymbolRelation> = calls.iter().map(|call| call.3).collect();
    assert_eq!(asked, [SymbolRelation::Implementation, SymbolRelation::Definition]);
    assert_eq!((calls[0].1.version(), calls[0].2), (calls[1].1.version(), calls[1].2), "both questions are about the same place");
    assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()));
    assert_eq!(fixture.selection(), (6, 6), "the caret is before the name");
    assert_eq!(status_text(&fixture), said_before);
    assert_eq!(results_state(&fixture).get("isShown"), Some(&json!(false)), "no window opens");
}

/// Covers GODEF-005: a change of the text while the declaration is asked for cancels that question too, and nothing moves.
#[test]
fn go_to_implementation_when_the_text_changes_while_the_declaration_is_asked_for_should_move_nothing() {
    // Arrange
    let (fixture, service) = shell().expect("the shell can be set up");
    let target = fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
    let source = fixture.open("Use.cs", USE).expect("the file opens");
    service.hold_symbol_locations();
    fixture.run("edit.go-to-implementation", &[]);
    service.answer_symbol_locations_with(0, Ok(SymbolLocations { symbol: "Target".to_owned(), locations: Vec::new() }));
    fixture.settle();
    let question_count = service.symbol_location_calls().len();

    // Act
    fixture.run("editor.insert-text", &[("text", "/")]);
    service.answer_symbol_locations_with(1, Ok(SymbolLocations { symbol: "Target".to_owned(), locations: vec![location(&target, 1, 7, 1, 13)] }));
    fixture.settle();

    // Assert
    assert_eq!(question_count, 2, "the declaration was asked for");
    assert_eq!(fixture.active_path(), Some(source.to_string_lossy().into_owned()));
}

/// Covers GODEF-005 and GODEF-006: an answer that says the request is outdated or was cancelled changes nothing and says nothing.
#[test]
fn symbol_navigation_when_the_answer_is_outdated_should_change_nothing_and_say_nothing() {
    for (command, ..) in COMMANDS {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        fixture.open("Use.cs", USE).expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        service.hold_symbol_locations();
        fixture.run(command, &[]);
        let before = (fixture.active_path(), fixture.selection(), status_text(&fixture), results_state(&fixture));

        // Act
        service.answer_symbol_locations_with(0, Err(LanguageServiceError::Outdated));
        fixture.settle();

        // Assert
        assert_eq!((fixture.active_path(), fixture.selection(), status_text(&fixture), results_state(&fixture)), before, "{command}");
    }
}

/// Covers GODEF-005 and the edge case of a missing or crashed host: the status bar names the command and why it failed, and nothing moves.
#[test]
fn symbol_navigation_when_the_language_service_is_not_available_should_name_the_command_and_move_nothing() {
    for (command, label, ..) in COMMANDS {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        fixture.open("Use.cs", USE).expect("the file opens");
        fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
        service.hold_symbol_locations();
        fixture.run(command, &[]);
        let before = (fixture.active_path(), fixture.selection(), results_state(&fixture));

        // Act
        service.answer_symbol_locations_with(0, Err(LanguageServiceError::Unavailable { reason: "the host stopped".to_owned() }));
        fixture.settle();

        // Assert
        let message = status_text(&fixture);
        assert!(message.starts_with(&format!("{label} failed: ")) && message.contains("the host stopped"), "{command}: {message}");
        assert_eq!((fixture.active_path(), fixture.selection(), results_state(&fixture)), before, "{command}");
    }
}

/// Covers GODEF-005: the status bar gives as the reason of a failed search that the language service "could not classify the text", which is not what
/// was asked of it.
#[test]
fn symbol_navigation_when_the_language_service_fails_should_give_its_reason_without_speaking_of_classifying() {
    for (command, label, ..) in COMMANDS {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        fixture.open("Use.cs", USE).expect("the file opens");
        service.hold_symbol_locations();
        fixture.run(command, &[]);

        // Act
        service.answer_symbol_locations_with(0, Err(LanguageServiceError::Failed { message: "the document is not compiled".to_owned() }));
        fixture.settle();

        // Assert
        let message = status_text(&fixture);
        assert!(message.starts_with(&format!("{label} failed: ")) && message.contains("the document is not compiled"), "{command}: {message}");
        assert!(!message.contains("classify"), "{command}: nothing was to be classified: {message}");
    }
}

/// Covers GODEF-005 and AGENTS.md rule 26: a request whose answer can only be dropped, because the text has changed since, is not cancelled, so the
/// language host goes on searching for nobody.
#[test]
fn insert_text_when_a_request_for_places_is_under_way_should_cancel_it() {
    for (command, ..) in COMMANDS {
        // Arrange
        let (fixture, service) = shell().expect("the shell can be set up");
        fixture.open("Use.cs", USE).expect("the file opens");
        service.hold_symbol_locations();
        fixture.run(command, &[]);
        let asked = service.symbol_location_calls().len();

        // Act
        fixture.run("editor.insert-text", &[("text", "x")]);

        // Assert
        assert_eq!(asked, 1, "{command}");
        assert!(service.is_symbol_locations_cancelled(0), "{command}: the request for the old text is cancelled when the text changes");
    }
}

/// Covers GODEF-007: a click that holds Shift, the platform key or the function key beside the chosen modifier key does what a click always does.
#[test]
fn pointer_down_when_the_click_holds_another_modifier_key_too_should_not_go_to_the_definition() {
    let control = Modifiers { control: true, ..Modifiers::default() };
    let cases = [
        ("Ctrl+Shift+click", Modifiers { shift: true, ..control }),
        ("Ctrl+platform+click", Modifiers { platform: true, ..control }),
        ("Ctrl+function+click", Modifiers { function: true, ..control }),
    ];

    for (case, modifiers) in cases {
        // Arrange
        let mut shell = SurfaceShell::new("Other.txt", "x").expect("the document opens");
        let service = Arc::new(FakeLanguageService::default());
        shell.fixture.classify_csharp_semantically_with(&service);
        let target = shell.fixture.file("Target.cs", "class Target;\n").expect("the target file can be written");
        let source = shell.fixture.open("Use.cs", "class Shelf { void Fill() { Shelf s; } }\n").expect("the file opens").to_string_lossy().into_owned();
        shell.draw();
        shell.surface = surface_of(&shell.fixture).expect("the document shows its text");
        service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 7, 1, 13)]);
        let position = place_of(&mut shell, 6..7);

        // Act
        click(&mut shell, position, modifiers);

        // Assert
        assert_eq!(service.symbol_location_calls().len(), 0, "case: {case}");
        assert_eq!(shell.fixture.active_path(), Some(source), "case: {case}");
    }
}

/// Covers GODEF-007: in a document that no language service serves, a click with the chosen modifier key does what it does while the setting is off: it asks
/// nothing and reports nothing.
#[test]
fn pointer_down_when_no_language_service_serves_the_document_should_do_what_a_click_always_does() {
    // Arrange
    let is_on_cases = [true, false];

    // Act
    let [with_the_setting, without_the_setting] = is_on_cases.map(|is_on| {
        let mut shell = SurfaceShell::new("Notes.txt", "one two three\n").expect("the document opens");
        let service = Arc::new(FakeLanguageService::default());
        shell.fixture.classify_csharp_semantically_with(&service);
        shell.fixture.choose_setting("editor.enable-go-to-definition-on-click", json!(is_on));
        shell.draw();
        let position = place_of(&mut shell, 4..5);
        click(&mut shell, position, Modifiers { control: true, ..Modifiers::default() });
        (shell.fixture.selection(), status_text(&shell.fixture), service.symbol_location_calls().len())
    });

    // Assert
    assert_eq!(with_the_setting.2, 0, "nothing is asked of a language service");
    assert_eq!(with_the_setting, without_the_setting);
}

/// Covers GODEF-007 and AGENTS.md rule 22: a click with the chosen modifier key places the caret where it was made and runs the registered command there
/// for the user, as the key of the command does: Go To Definition, or Peek Definition while the setting of PEEK-014 is on.
#[test]
fn pointer_down_when_a_click_carries_the_chosen_modifier_should_run_the_command_for_the_user_at_the_clicked_position() {
    for (peeks, command) in [(false, "edit.go-to-definition"), (true, "edit.peek-definition")] {
        // Arrange
        let mut shell = SurfaceShell::new("Other.txt", "x").expect("the document opens");
        let service = Arc::new(FakeLanguageService::default());
        shell.fixture.classify_csharp_semantically_with(&service);
        shell.fixture.open("Use.cs", "class Shelf { void Fill() { Shelf s; } }\n").expect("the file opens");
        shell.draw();
        shell.surface = surface_of(&shell.fixture).expect("the document shows its text");
        shell.fixture.choose_setting("editor.open-definition-in-peek-view", json!(peeks));
        service.hold_symbol_locations();
        let caret_before = shell.fixture.selection();
        let run_for_the_user = Rc::new(RefCell::new(Vec::new()));
        let noted = Rc::clone(&run_for_the_user);
        shell.fixture.context.update(|app| CommandDispatcher::listen_to_user_commands(app, Rc::new(move |id, _| noted.borrow_mut().push(id))));
        let position = place_of(&mut shell, 28..32);

        // Act
        click(&mut shell, position, Modifiers { control: true, ..Modifiers::default() });

        // Assert
        let (anchor, head) = shell.fixture.selection();
        let asked: Vec<u64> = service.symbol_location_calls().into_iter().filter_map(|(_, _, asked_at, _)| u64::try_from(asked_at.get()).ok()).collect();
        assert_eq!(*run_for_the_user.borrow(), [CommandId::new(command)], "the click runs the command as the user's");
        assert_eq!(caret_before, (0, 0), "{command}: the caret stood at the start of the text before the click");
        assert!(anchor == head && (28..=32).contains(&head), "{command}: the caret stands in the clicked name: {anchor} to {head}");
        assert_eq!(asked, [head], "{command}: the language service is asked once, at the caret");
    }
}

/// Covers GODEF-013: the returned columns count UTF-16 code units, so the caret is before the name also behind characters of two and of four bytes on its
/// line.
#[test]
fn go_to_definition_when_characters_that_are_not_ascii_stand_before_the_name_should_put_the_caret_before_the_name() {
    // Arrange
    let (fixture, service) = shell().expect("the shell can be set up");
    let text = "/* é𝄞 */ class Target;\n";
    let target = fixture.file("Target.cs", text).expect("the target file can be written");
    fixture.open("Use.cs", USE).expect("the file opens");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 1, 17, 1, 23)]);
    let name_start = text.find("Target").and_then(|start| u64::try_from(start).ok()).expect("the text holds the name");

    // Act
    fixture.run("edit.go-to-definition", &[]);
    fixture.settle();

    // Assert
    assert_eq!(fixture.active_path(), Some(target.to_string_lossy().into_owned()));
    assert_eq!(fixture.selection(), (name_start, name_start));
}
