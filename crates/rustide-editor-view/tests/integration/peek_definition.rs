//! Integration tests for Peek Definition (specs/editor/peek-definition.md): the commands, the room between the lines, the editor inside and whose text
//! it shows, the entries behind the dots, keys, the click with a modifier key, status messages and state.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point};
use rustide_commands::{CommandAvailability, CommandId, CommandOutcome};
use rustide_editor::BraceStructureProvider;
use rustide_language::{LanguageServiceError, SymbolLocation, SymbolLocations, SymbolRelation, fixtures::FakeLanguageService};
use rustide_text::ByteOffset;
use rustide_user_interface::{CommandDispatcher, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    split_editor::bounds,
    text_surface_shell::{SurfaceShell, place_of, surface_of},
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\nclass Last;\n";

/// The text of the file that holds the definition: `Target` is declared on line 3, columns 7 to 13, and opens a block that ends on line 5.
const TARGET: &str = "// first\n// second\nclass Target {\n    Deeper deeper;\n}\n// after\n";

/// The text of the file that the definition in [`TARGET`] leads on to.
pub(crate) const DEEPER: &str = "class Deeper;\n";

/// Returns the place of a name in `path` from `start_line`, `start_column` to `end_column` on that line, all counted from 1.
pub(crate) fn location(path: &Path, start_line: u32, start_column: u32, end_column: u32) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line, start_column, end_line: start_line, end_column, code: Vec::new() }
}

/// Returns the state of the peek view of the active document, or null without one.
pub(crate) fn peek(fixture: &EditorFixture) -> Value {
    fixture.state().get("peekDefinition").cloned().unwrap_or(Value::Null)
}

/// Returns the state of the editor inside the peek view of the active document.
fn inside(fixture: &EditorFixture) -> Value {
    peek(fixture).get("editor").cloned().unwrap_or(Value::Null)
}

/// Returns the status bar text of `fixture`.
fn status_text(fixture: &EditorFixture) -> String {
    fixture.context.read(|app| StatusMessage::text(app).as_ref().to_owned())
}

/// Returns a fixture with a language service, the file `Target.cs` on the disk and `Use.cs` open with the caret in the name `Target`, whose definition the
/// service finds in `Target.cs`, with that service and that file's path.
///
/// # Errors
///
/// Returns why the shell could not be set up or a file could not be written or opened.
fn peeking_fixture() -> Result<(EditorFixture, Arc<FakeLanguageService>, PathBuf), String> {
    peeking_fixture_on(USE)
}

/// Returns a fixture as [`peeking_fixture`] does, with `Use.cs` open on `text`, which has the name `Target` at byte 12.
///
/// # Errors
///
/// Returns why the shell could not be set up or a file could not be written or opened.
pub(crate) fn peeking_fixture_on(text: &str) -> Result<(EditorFixture, Arc<FakeLanguageService>, PathBuf), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let target = fixture.file("Target.cs", TARGET)?;
    fixture.open("Use.cs", text)?;
    fixture.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 3, 7, 13)]);
    service.set_symbol_name("Target");
    Ok((fixture, service, target))
}

/// Runs Peek Definition and lets the answer and the file arrive.
pub(crate) fn run_peek(fixture: &EditorFixture) -> CommandOutcome {
    let outcome = fixture.run("edit.peek-definition", &[]);
    fixture.settle();
    outcome
}

/// Covers PEEK-001, PEEK-002, PEEK-004, PEEK-005, PEEK-006 and PEEK-016: the definition in a file that is not open shows between the lines, read from the
/// disk, and the document stays as it was.
#[test]
fn peek_definition_when_the_definition_is_in_a_file_that_is_not_open_should_show_it_below_the_line_of_the_caret() {
    // Arrange
    let (fixture, service, target) = peeking_fixture().expect("the fixture can be set up");
    let host = fixture.active_path();

    // Act
    let outcome = run_peek(&fixture);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let calls = service.symbol_location_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].2, calls[0].3), (ByteOffset::new(12), SymbolRelation::Definition));
    assert_eq!(fixture.active_path(), host, "PEEK-002: no other document comes to the front");
    assert_eq!(fixture.selection(), (12, 12), "PEEK-002: the caret of the document stays");
    assert_eq!(fixture.text(), USE);
    let state = peek(&fixture);
    assert_eq!(state["line"], json!(1), "PEEK-004: below the line of the caret");
    assert!(state["rows"].as_u64().is_some_and(|rows| rows > 10), "PEEK-004: many rows: {state}");
    assert_eq!((&state["hasKeyboard"], &state["current"]), (&json!(true), &json!(1)));
    let entry = &state["entries"][0];
    assert_eq!(state["entries"].as_array().map(Vec::len), Some(1));
    assert_eq!((entry["path"].as_str(), entry["file"].as_str(), entry["symbol"].as_str()), (target.to_str(), Some("Target.cs"), Some("Target")));
    assert_eq!([&entry["line"], &entry["column"], &entry["endLine"], &entry["endColumn"]], [&json!(3), &json!(7), &json!(3), &json!(13)]);
    let editor = &state["editor"];
    assert_eq!((editor["path"].as_str(), editor["status"].as_str(), editor["textFrom"].as_str()), (target.to_str(), Some("ready"), Some("file")));
    assert_eq!(editor["isReadOnly"], json!(true));
    assert_eq!(editor["caret"], json!({ "line": 3, "character": 7 }), "PEEK-005: at the start of the name");
    assert_eq!(editor["selection"], json!({ "anchor": 25, "head": 25 }), "PEEK-005: nothing is selected");
    assert_eq!(editor["firstVisibleLine"], json!(2), "PEEK-005: one line above the definition");
    assert!(editor["visibleText"].as_str().is_some_and(|text| text.starts_with("// second\nclass Target {\n")), "{editor}");
}

/// Covers PEEK-004: the rows below the line of the caret move down by the height of the view, and no row is hidden.
#[test]
fn peek_definition_when_it_opens_should_move_the_rows_below_down_without_hiding_text() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell().expect("the window can be set up");
    let (first_before, second_before) = (place_of(&mut shell, 0..5), place_of(&mut shell, 29..34));

    // Act
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();

    // Assert
    let (first_after, second_after) = (place_of(&mut shell, 0..5), place_of(&mut shell, 29..34));
    let view = shell.window.debug_bounds("editor-embedded").expect("the peek view is drawn");
    assert_eq!(first_after, first_before, "the line of the caret stays");
    assert!(view.top() > first_after.y && view.bottom() < second_after.y, "the view is between the two lines: {view:?}");
    assert!(second_after.y - second_before.y >= view.size.height, "the line below moved down by the view's height");
    assert!(view.size.height > gpui::px(300.0), "PEEK-004: about 366 px: {view:?}");
    assert_eq!(peek(&shell.fixture)["rows"], json!(22), "PEEK-004: 366 px in rows of 17 px, rounded up");
    assert!(shell.window.debug_bounds("peek-file-tab").is_some_and(|tab| tab.right() <= view.right() && tab.top() >= view.top()), "PEEK-009");
    assert!(shell.window.debug_bounds("peek-dot-1").is_none(), "PEEK-010: one definition has no dots");
}

/// Covers PEEK-006 and PEEK-017: a definition in the document itself shows that document's text with its unsaved changes, through the document's own
/// language document, and follows what is typed afterwards.
#[test]
fn peek_definition_when_the_definition_is_in_the_same_document_should_show_its_unsaved_text_and_follow_edits() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    fixture.classify_csharp_semantically_with(&service);
    let source = fixture.open("Use.cs", "// top\nclass Target;\nclass Use { Target target; }\n").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.type_text("// unsaved\n");
    fixture.run("editor.set-selection", &[("anchor", "45"), ("head", "45")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&source, 3, 7, 13)]);

    // Act
    let outcome = run_peek(&fixture);
    let shown = inside(&fixture);
    fixture.run("editor.peek-switch-focus", &[]);
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.type_text("// more\n");
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown["textFrom"], json!("document"));
    assert_eq!(shown["caret"], json!({ "line": 3, "character": 7 }));
    assert!(shown["visibleText"].as_str().is_some_and(|text| text.starts_with("// top\nclass Target;")), "the text with the unsaved line is shown: {shown}");
    assert_eq!(service.opened_documents().len(), 1, "PEEK-006: the language service keeps one document for the file");
    let followed = inside(&fixture);
    assert!(followed["visibleText"].as_str().is_some_and(|text| text.starts_with("// top\nclass Target;")), "the line at the top stays: {followed}");
    assert_eq!(followed["caret"], json!({ "line": 4, "character": 7 }), "the caret moved down with its text");
    assert_eq!(followed["firstVisibleLine"], json!(3));
    assert_eq!(peek(&fixture)["line"], json!(5), "PEEK-004: the view stays below its line");
    assert_eq!(fixture.text(), "// more\n// unsaved\n// top\nclass Target;\nclass Use { Target target; }\n");
}

/// Covers PEEK-007 and PEEK-013: the editor inside takes the commands that name no document, but changes no text and says so.
#[test]
fn editor_commands_when_the_peek_view_has_the_keyboard_should_act_on_it_without_changing_text() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    let use_path = fixture.active_path().expect("a document is active");

    // Act
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "8")]);
    let selected = inside(&fixture)["selection"].clone();
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    fixture.run("editor.set-selection", &[("anchor", "3"), ("head", "3"), ("path", &use_path)]);

    // Assert
    assert_eq!(selected, json!({ "anchor": 0, "head": 8 }), "PEEK-013: the selection of the editor inside changed");
    assert!(matches!(typed, CommandOutcome::Failed { .. }), "PEEK-007: {typed:?}");
    assert_eq!(fs::read_to_string(&target).expect("the file is there"), TARGET);
    assert!(inside(&fixture)["visibleText"].as_str().is_some_and(|text| !text.contains('x')));
    assert_eq!(fixture.text(), USE, "the document did not get the text either");
    assert_eq!(fixture.selection(), (3, 3), "PEEK-013: with a path the document's own text is meant");
    assert_eq!(inside(&fixture)["selection"], json!({ "anchor": 0, "head": 8 }));
    let CommandOutcome::Failed { message } = typed else { return };
    assert!(message.contains("Target.cs") && message.contains("read-only"), "{message}");
}

/// Covers PEEK-010 and PEEK-016: peeking again inside adds an entry, the commands of the dots move between the entries, each of which keeps its caret,
/// and peeking from an earlier entry drops the later ones.
#[test]
fn peek_definition_when_run_inside_the_peek_view_should_add_an_entry_and_let_the_dots_move_between_them() {
    // Arrange
    let (fixture, service, target) = peeking_fixture().expect("the fixture can be set up");
    let deeper = fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    run_peek(&fixture);
    fixture.run("editor.set-selection", &[("anchor", "39"), ("head", "39")]);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);
    service.set_symbol_name("Deeper");

    // Act
    let again = run_peek(&fixture);
    let second = peek(&fixture);
    let back = fixture.run("editor.peek-previous", &[]);
    let first = peek(&fixture);
    let back_again = fixture.run("editor.peek-previous", &[]);
    let forward = fixture.run("editor.peek-next", &[]);
    let forward_again = fixture.run("editor.peek-next", &[]);
    let chosen = fixture.run("editor.peek-show", &[("index", "1")]);
    let wrong = [fixture.run("editor.peek-show", &[("index", "3")]), fixture.run("editor.peek-show", &[("index", "one")])];
    let third = run_peek(&fixture);

    // Assert
    assert_eq!([again, back, forward, chosen, third], [const { CommandOutcome::Completed }; 5]);
    let calls = service.symbol_location_calls();
    assert_eq!(calls.get(1).map(|call| call.2), Some(ByteOffset::new(39)), "the second request is about the caret of the editor inside");
    assert_eq!((&second["current"], second["entries"].as_array().map(Vec::len)), (&json!(2), Some(2)));
    assert_eq!((second["entries"][1]["path"].as_str(), second["entries"][1]["symbol"].as_str()), (deeper.to_str(), Some("Deeper")));
    assert_eq!(second["editor"]["path"].as_str(), deeper.to_str());
    assert_eq!(second["line"], json!(1), "the view stays where it is");
    assert_eq!((&first["current"], first["editor"]["path"].as_str()), (&json!(1), target.to_str()));
    assert_eq!(first["editor"]["selection"], json!({ "anchor": 39, "head": 39 }), "the first entry has its caret where it was left");
    assert!(matches!(back_again, CommandOutcome::Failed { .. }) && matches!(forward_again, CommandOutcome::Failed { .. }), "there is no entry beyond the ends");
    assert!(wrong.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{wrong:?}");
    let last = peek(&fixture);
    assert_eq!((&last["current"], last["entries"].as_array().map(Vec::len)), (&json!(2), Some(2)), "the entry after the first was replaced");
    assert_eq!(last["hasKeyboard"], json!(true));
}

/// Covers PEEK-012 and PEEK-003: closing removes the view, gives the rows back, cancels the request of the editor inside and returns the keyboard.
#[test]
fn peek_close_when_a_view_is_open_should_remove_it_and_cancel_its_request() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    service.hold_symbol_locations();
    fixture.run("edit.peek-definition", &[]);
    let asked = service.symbol_location_calls().len();

    // Act
    let closed = fixture.run("editor.peek-close", &[]);
    fixture.settle();
    let again = fixture.run("editor.peek-close", &[]);

    // Assert
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(asked, 2, "the editor inside asked");
    assert!(service.is_symbol_locations_cancelled(1), "PEEK-003: closing the view cancels its request");
    assert_eq!(peek(&fixture), Value::Null);
    assert!(matches!(again, CommandOutcome::Failed { .. }), "without a view there is nothing to close: {again:?}");
    let typed = fixture.run("editor.insert-text", &[("text", "x")]);
    assert_eq!(typed, CommandOutcome::Completed, "PEEK-012: the keyboard is back in the document");
    assert!(fixture.text().starts_with("class Use { xTarget"));
}

/// Covers PEEK-011: promoting opens the file of the entry as a document, with the caret where the editor inside had it, and closes the view.
#[test]
fn peek_promote_when_a_view_is_open_should_open_the_file_as_a_document_at_the_caret() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture().expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    run_peek(&fixture);
    fixture.run("editor.set-selection", &[("anchor", "39"), ("head", "39")]);

    // Act
    let outcome = fixture.run("editor.peek-promote", &[]);
    fixture.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(fixture.active_path().as_deref(), target.to_str());
    assert_eq!(fixture.selection(), (39, 39));
    assert_eq!(peek(&fixture), Value::Null, "the document of the file has no peek view");
    fixture.run("file.open-file", &[("path", &use_path)]);
    assert_eq!(peek(&fixture), Value::Null, "PEEK-011: the view is closed");
    assert!(matches!(fixture.run("editor.peek-promote", &[]), CommandOutcome::Failed { .. }));
}

/// Covers PEEK-003 and PEEK-015: without a place nothing opens and the status bar says why, differently for a symbol whose definition is not in source.
#[test]
fn peek_definition_when_the_answer_has_no_place_or_fails_should_open_nothing_and_say_why() {
    let cases: [(Result<SymbolLocations, LanguageServiceError>, &str); 4] = [
        (Ok(SymbolLocations { symbol: String::new(), locations: Vec::new() }), "No definition found in source."),
        (
            Ok(SymbolLocations { symbol: "IEquatable".to_owned(), locations: Vec::new() }),
            "The definition of 'IEquatable' is not in source. Peeking at definitions from metadata is not supported yet.",
        ),
        (Err(LanguageServiceError::Failed { message: "the host stopped".to_owned() }), "Peek Definition failed: "),
        (Err(LanguageServiceError::Outdated), ""),
    ];
    for (answer, message) in cases {
        // Arrange
        let (fixture, service, _target) = peeking_fixture().expect("the fixture can be set up");
        service.hold_symbol_locations();
        let case = format!("{answer:?}");

        // Act
        let outcome = fixture.run("edit.peek-definition", &[]);
        service.answer_symbol_locations_with(0, answer);
        fixture.settle();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{case}");
        assert_eq!(peek(&fixture), Value::Null, "{case}");
        let status = status_text(&fixture);
        assert!(if message.is_empty() { !status.contains("efinition") } else { status.starts_with(message) }, "{case}: {status}");
    }
}

/// Covers PEEK-003 (AGENTS.md rule 25): an answer for a text that changed since is dropped, and a new request cancels the one under way.
#[test]
fn peek_definition_when_the_text_changed_before_the_answer_should_drop_the_answer() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture().expect("the fixture can be set up");
    service.hold_symbol_locations();

    // Act
    fixture.run("edit.peek-definition", &[]);
    fixture.run("edit.peek-definition", &[]);
    fixture.type_text("x");
    service.answer_symbol_locations(1);
    fixture.settle();

    // Assert
    assert!(service.is_symbol_locations_cancelled(0), "the second request replaced the first");
    assert_eq!(peek(&fixture), Value::Null, "the answer was for the text before the edit");
    assert!(!status_text(&fixture).contains("Peek"), "nothing is reported");
}

/// Covers PEEK-001 and PEEK-003: a file without a language service cannot be peeked from, and a named document is peeked from by its own text.
#[test]
fn peek_definition_when_no_language_service_serves_the_file_should_fail_with_a_message() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "Target\n").expect("the file opens");

    // Act
    let outcome = fixture.run("edit.peek-definition", &[]);

    // Assert
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("notes.txt")), "{outcome:?}");
    assert_eq!(peek(&fixture), Value::Null);
    for id in ["editor.peek-previous", "editor.peek-next", "editor.peek-show", "editor.peek-promote", "editor.peek-close", "editor.peek-switch-focus"] {
        assert!(matches!(fixture.run(id, &[("index", "1")]), CommandOutcome::Failed { .. }), "{id} has no view to act on");
    }
}

/// Covers PEEK-001: the commands are registered with their labels, shortcuts and icon, and none is marked as not implemented.
#[test]
fn register_peek_definition_when_the_editor_is_registered_should_register_the_commands_with_their_keys() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let expected = [
        ("edit.peek-definition", "Peek Definition", Some("Alt+F12")),
        ("editor.peek-previous", "Previous Peeked Definition", Some("Ctrl+Alt+-")),
        ("editor.peek-next", "Next Peeked Definition", Some("Ctrl+Alt+=")),
        ("editor.peek-show", "Show Peeked Definition", None),
        ("editor.peek-promote", "Promote Peek View to Document", Some("Ctrl+Alt+Home")),
        ("editor.peek-close", "Close Peek View", Some("Esc")),
        ("editor.peek-switch-focus", "Switch Between Peek View and Document", Some("Shift+Esc")),
    ];

    for (id, label, shortcut) in expected {
        // Act
        let command = fixture.command(id).expect("the command is registered");

        // Assert
        assert_eq!((command.label, command.shortcut), (label, shortcut), "{id}");
        assert_eq!(command.availability, CommandAvailability::Available, "{id}");
        assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))), "{id} has a handler (AGENTS.md rule 30)");
    }
    assert_eq!(fixture.command("edit.peek-definition").and_then(|command| command.icon), Some("peek-definition"));
    assert!(fixture.setting_names().contains(&"editor.open-definition-in-peek-view"), "PEEK-014");
}

/// Covers PEEK-014: the setting is off by default, a check box on the Text Editor > General page, and agents may change it.
#[test]
fn options_settings_when_read_should_list_the_peek_setting_on_its_page() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);

    // Assert
    let all = settings.as_array().cloned().unwrap_or_default();
    let setting = all.iter().find(|each| each.get("name") == Some(&json!("editor.open-definition-in-peek-view"))).expect("the setting is listed");
    assert_eq!((setting.get("value"), setting.get("default")), (Some(&json!(false)), Some(&json!(false))));
    assert_eq!(setting.get("page"), Some(&json!("text-editor.general")));
    assert_eq!(setting.get("label"), Some(&json!("Open definition in peek view")));
    assert_eq!(setting.get("allowed"), Some(&json!({ "kind": "boolean" })));
    assert_eq!(setting.get("isForUserOnly"), Some(&json!(false)));
}

/// Covers PEEK-006: when a document tab opens on the file of the editor inside, that document's text is shown from then on, through its language
/// document, and when the tab closes the file is read again.
#[test]
fn peek_definition_when_a_tab_opens_on_the_file_later_should_show_the_text_of_that_document() {
    // Arrange
    let (fixture, service, target) = peeking_fixture().expect("the fixture can be set up");
    let use_path = fixture.active_path().expect("a document is active");
    run_peek(&fixture);
    let from_file = inside(&fixture)["textFrom"].clone();
    let own_document = service.opened_documents().len().saturating_sub(1);

    // Act
    fixture.run("file.open-file", &[("path", &target.to_string_lossy())]);
    fixture.settle();
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.type_text("// typed in the tab\n");
    fixture.run("file.open-file", &[("path", &use_path)]);
    fixture.settle();
    let following = inside(&fixture);
    let was_closed = service.is_closed(own_document);
    let opened_for_the_file = service.opened_documents().iter().filter(|(path, _)| *path == target).count();
    let asked = fixture.run("window.close-document", &[("path", &target.to_string_lossy())]);
    fixture.answer_question(&asked, "dont-save").expect("closing a document with unsaved changes asks first");
    fixture.settle();

    // Assert
    assert_eq!(from_file, json!("file"));
    assert_eq!(following["textFrom"], json!("document"));
    assert!(was_closed, "PEEK-006: the editor inside gave up its own language document");
    assert_eq!(following["caret"], json!({ "line": 4, "character": 7 }), "the caret follows the text that the tab got");
    assert_eq!(opened_for_the_file, 2, "its own, then that of the tab");
    let state = inside(&fixture);
    assert_eq!(state["textFrom"], json!("file"), "the tab is closed: {state}");
    assert_eq!(state["status"], json!("ready"));
}

/// Presses and releases the left mouse button at `position` with `modifiers`.
pub(crate) fn click(shell: &mut SurfaceShell, position: Point<Pixels>, modifiers: Modifiers) {
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 });
    shell.draw();
    shell.fixture.settle();
    shell.draw();
}

/// Returns a window with `Use.cs` open, a language service that finds `Target` in `Target.cs`, and that file's path.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
fn peeking_shell() -> Result<(SurfaceShell, Arc<FakeLanguageService>, PathBuf), String> {
    peeking_shell_on(USE)
}

/// Returns a window with `Use.cs` open on `text`, a language service that finds `Target` in `Target.cs`, and that file's path.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
pub(crate) fn peeking_shell_on(text: &str) -> Result<(SurfaceShell, Arc<FakeLanguageService>, PathBuf), String> {
    let mut shell = SurfaceShell::new("Other.txt", "x")?;
    let service = Arc::new(FakeLanguageService::default());
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.register_structure_provider(|path| path.extension().is_some_and(|extension| extension == "cs"), Arc::new(BraceStructureProvider));
    let target = shell.fixture.file("Target.cs", TARGET)?;
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 3, 7, 13)]);
    service.set_symbol_name("Target");
    shell.fixture.open("Use.cs", text)?;
    shell.draw();
    shell.surface = surface_of(&shell.fixture)?;
    Ok((shell, service, target))
}

/// Covers PEEK-014: with the setting on, the click that goes to a definition peeks at it instead; with it off, it goes there.
#[test]
fn click_with_the_modifier_key_when_the_setting_is_on_should_peek_instead_of_going_there() {
    for (is_on, expected_active, has_view) in [(true, "Use.cs", true), (false, "Target.cs", false)] {
        // Arrange
        let (mut shell, _service, _target) = peeking_shell().expect("the window can be set up");
        shell.fixture.choose_setting("editor.open-definition-in-peek-view", json!(is_on));
        let name = place_of(&mut shell, 12..18);

        // Act
        click(&mut shell, name, Modifiers { control: true, ..Modifiers::default() });

        // Assert
        let active = shell.fixture.active_path().unwrap_or_default();
        assert!(active.ends_with(expected_active), "{is_on}: {active}");
        let host_state = shell.fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
        let has_any_view = host_state.to_string().contains("\"peekDefinition\":{");
        assert_eq!(has_any_view, has_view, "{is_on}: {host_state}");
    }
}

/// Covers PEEK-001, PEEK-012 and PEEK-013: the keys open the view, move the keyboard between it and the document, and Esc closes it only while it has
/// the keyboard.
#[test]
fn keys_when_pressed_in_the_editor_should_open_switch_and_close_the_peek_view() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell().expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "18")]);

    // Act
    shell.window.simulate_keystrokes("alt-f12");
    shell.draw();
    let opened = peek(&shell.fixture);
    shell.window.simulate_keystrokes("shift-escape");
    shell.draw();
    let in_document = peek(&shell.fixture)["hasKeyboard"].clone();
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    let after_escape_in_document = (peek(&shell.fixture).is_object(), shell.fixture.selection());
    shell.window.simulate_keystrokes("shift-escape");
    shell.draw();
    let back_inside = peek(&shell.fixture)["hasKeyboard"].clone();
    shell.window.simulate_keystrokes("escape");
    shell.draw();

    // Assert
    assert_eq!(opened["hasKeyboard"], json!(true), "Alt+F12 opens the view and gives it the keyboard: {opened}");
    assert_eq!(in_document, json!(false), "Shift+Esc moves the keyboard to the document");
    assert_eq!(after_escape_in_document, (true, (18, 18)), "Esc in the document clears its selection and leaves the view");
    assert_eq!(back_inside, json!(true));
    assert_eq!(peek(&shell.fixture), Value::Null, "Esc in the view closes it");
}

/// Covers PEEK-005, PEEK-008, PEEK-009, PEEK-010 and PEEK-013: what is drawn of the view, and that a click in it gives it the keyboard.
#[test]
fn peek_view_when_drawn_with_two_entries_should_show_the_dots_the_tab_and_the_editor_inside() {
    // Arrange
    let (mut shell, service, _target) = peeking_shell().expect("the window can be set up");
    let deeper = shell.fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);
    shell.run("editor.set-selection", &[("anchor", "39"), ("head", "39")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    shell.run("editor.peek-switch-focus", &[]);

    // Act
    let view = shell.window.debug_bounds("editor-embedded").expect("the peek view is drawn");
    let dots = [shell.window.debug_bounds("peek-dot-1"), shell.window.debug_bounds("peek-dot-2")];
    let tab = shell.window.debug_bounds("peek-file-tab").expect("the file tab is drawn");
    let first_dot = dots[0].expect("the first dot is drawn");
    shell.window.simulate_click(first_dot.center(), Modifiers::default());
    shell.draw();
    let after_dot = peek(&shell.fixture);
    shell.window.simulate_click(gpui::point(view.center().x, view.bottom() - gpui::px(80.0)), Modifiers::default());
    shell.draw();
    let after_click = peek(&shell.fixture);
    let close = shell.window.debug_bounds("peek-close").expect("the Close button is drawn");
    shell.window.simulate_click(close.center(), Modifiers::default());
    shell.draw();

    // Assert
    let second_dot = dots[1].expect("the second dot is drawn");
    assert!(first_dot.right() < second_dot.left() && second_dot.right() < tab.left(), "PEEK-010: the dots stand in order, left of the tab");
    assert!(first_dot.top() >= view.top() && first_dot.bottom() <= tab.bottom(), "the dots are in the strip");
    assert_eq!(after_dot["current"], json!(1), "PEEK-010: a click on a dot shows its entry: {after_dot}");
    assert_eq!(after_dot["editor"]["definitionLines"], json!([3, 5]), "PEEK-008: the bar spans the block of the definition: {after_dot}");
    assert_eq!(after_click["hasKeyboard"], json!(true), "PEEK-013: a click in the view gives it the keyboard");
    assert_eq!(peek(&shell.fixture), Value::Null, "PEEK-009: the Close button closes the view");
}

/// Covers PEEK-008 and PEEK-017: the bar beside the definition is drawn in the view, and nothing of the view is drawn once its room is scrolled out of sight.
#[test]
fn peek_view_when_its_room_is_scrolled_out_of_view_should_draw_nothing_of_the_editor_inside() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell().expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    let view = shell.window.debug_bounds("editor-embedded");
    let bar = shell.window.debug_bounds("editor-marked-block");
    shell.run("editor.peek-switch-focus", &[]);

    // Act
    for _ in 0..40 {
        shell.run("editor.scroll-line-down", &[]);
    }
    shell.draw();

    // Assert
    let view = view.expect("the peek view is drawn while its room is in view");
    let bar = bar.expect("PEEK-008: the bar beside the definition is drawn");
    assert!(bar.top() > view.top() && bar.bottom() < view.bottom() && bar.left() >= view.left(), "the bar is inside the view: {bar:?} in {view:?}");
    assert!(bar.size.height > bar.size.width * 6.0, "PEEK-008: it spans the three lines of the block: {bar:?}");
    assert!(shell.window.debug_bounds("editor-embedded").is_none(), "PEEK-017: nothing of the view is drawn out of sight");
    assert!(shell.window.debug_bounds("editor-marked-block").is_none());
    assert_eq!(peek(&shell.fixture)["rows"], json!(22), "the view is still there");
}

/// Covers PEEK-004: a view that stands below the last line can be scrolled through to its end.
#[test]
fn peek_view_when_it_stands_below_the_last_line_should_scroll_through_to_its_end() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on("class Use { Target target; }").expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    let before = shell.window.debug_bounds("editor-embedded").expect("the peek view is drawn");
    shell.run("editor.peek-switch-focus", &[]);

    // Act
    for _ in 0..40 {
        shell.run("editor.scroll-line-down", &[]);
    }
    shell.draw();

    // Assert
    let after = shell.window.debug_bounds("editor-embedded").expect("the end of the peek view stays in view");
    assert!(after.bottom() <= before.top() + gpui::px(1.0), "the last row of the view reaches where its first row was: {after:?} after {before:?}");
    assert!(after.bottom() > before.top() - before.size.height / 10.0, "and no further");
}

/// Covers PEEK-002 and PEEK-010: peeking from the document while a view is open replaces the view and all its entries.
#[test]
fn peek_definition_when_run_from_the_document_with_a_view_open_should_replace_the_view_and_its_entries() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture().expect("the fixture can be set up");
    let deeper = fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    run_peek(&fixture);
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1, 7, 13)]);
    fixture.run("editor.set-selection", &[("anchor", "39"), ("head", "39")]);
    run_peek(&fixture);
    let before = peek(&fixture);
    fixture.run("editor.peek-switch-focus", &[]);
    fixture.run("editor.set-selection", &[("anchor", "36"), ("head", "36")]);

    // Act
    let outcome = run_peek(&fixture);

    // Assert
    let after = peek(&fixture);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before["entries"].as_array().map(Vec::len), Some(2));
    assert_eq!(after["entries"].as_array().map(Vec::len), Some(1), "PEEK-002: the entries of the view before are gone: {after}");
    assert_eq!((&after["line"], &after["current"], &after["hasKeyboard"]), (&json!(2), &json!(1), &json!(true)), "the view stands below the new line");
    assert_eq!(after["entries"][0]["file"], json!("Deeper.cs"));
    assert_eq!(fixture.selection(), (36, 36), "the caret of the document stays");
}

/// Covers PEEK-004 and PEEK-016: zooming the document changes how many of its rows the view takes, and the editor inside zooms by itself.
#[test]
fn peek_view_when_the_document_or_the_editor_inside_is_zoomed_should_take_the_rows_that_hold_its_height() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    let normal = peek(&fixture);

    // Act
    fixture.run("editor.set-zoom", &[("percent", "150")]);
    let zoomed_inside = (peek(&fixture), fixture.state()["zoomPercent"].clone());
    fixture.run("editor.peek-switch-focus", &[]);
    fixture.run("editor.set-zoom", &[("percent", "200")]);
    let zoomed_document = (peek(&fixture), fixture.state()["zoomPercent"].clone());

    // Assert
    assert_eq!(normal["editor"]["zoomPercent"], json!(100));
    assert_eq!((&zoomed_inside.0["editor"]["zoomPercent"], &zoomed_inside.1), (&json!(150), &json!(100)), "the editor inside zooms by itself");
    assert_eq!(zoomed_inside.0["rows"], normal["rows"], "which changes nothing of the room it has");
    assert_eq!((&zoomed_document.0["editor"]["zoomPercent"], &zoomed_document.1), (&json!(150), &json!(200)));
    let rows = [&normal, &zoomed_document.0].map(|state| state["rows"].as_u64().unwrap_or_default());
    assert!(rows[1] < rows[0] && rows[1] >= rows[0] / 2, "PEEK-004: the same height takes fewer rows of a zoomed document: {rows:?}");
}

/// Covers PEEK-006 and PEEK-016: a file that cannot be read shows why in place of the text, and the view still closes.
#[test]
fn peek_definition_when_the_file_of_the_definition_cannot_be_read_should_say_why_in_the_view() {
    // Arrange
    let (fixture, service, target) = peeking_fixture().expect("the fixture can be set up");
    let missing = target.with_file_name("Missing.cs");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&missing, 1, 7, 13)]);

    // Act
    let outcome = run_peek(&fixture);
    let shown = peek(&fixture);
    let closed = fixture.run("editor.peek-close", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shown["editor"]["status"], json!("failed"), "{shown}");
    assert!(shown["editor"]["error"].as_str().is_some_and(|error| !error.is_empty()), "the view says why: {shown}");
    assert_eq!(shown["editor"].get("visibleText"), None, "there is no text to show");
    assert_eq!(shown["entries"][0]["file"], json!("Missing.cs"));
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(peek(&fixture), Value::Null);
}

/// Covers PEEK-011 and AGENTS.md rule 30: when the file of the entry cannot be opened as a document, promoting fails and the view stays as it is.
#[test]
fn peek_promote_when_the_file_cannot_be_opened_as_a_document_should_fail_and_keep_the_view() {
    // Arrange
    let (fixture, service, _target) = peeking_fixture().expect("the fixture can be set up");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(Path::new("Relative.cs"), 1, 7, 13)]);
    run_peek(&fixture);
    let before = peek(&fixture);
    let active = fixture.active_path();

    // Act
    let outcome = fixture.run("editor.peek-promote", &[]);
    fixture.settle();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "a path that no document can open: {outcome:?}");
    assert_eq!(before["entries"][0]["file"], json!("Relative.cs"));
    assert_eq!(peek(&fixture)["entries"], before["entries"], "the view is still there");
    assert_eq!(peek(&fixture)["hasKeyboard"], json!(true));
    assert_eq!(fixture.active_path(), active, "no other document came to the front");
}

/// Covers PEEK-006 and PEEK-010: a second definition in the file of the first is shown from the text that the first entry read, and the language service
/// still has one document for the file.
#[test]
fn peek_definition_when_the_second_definition_is_in_the_file_of_the_first_should_share_its_text_and_its_language_document() {
    // Arrange
    let (fixture, service, target) = peeking_fixture().expect("the fixture can be set up");
    run_peek(&fixture);
    let documents_of_the_file = || service.opened_documents().iter().filter(|(path, _)| *path == target).count();
    let opened_before = documents_of_the_file();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 4, 12, 18)]);
    service.set_symbol_name("deeper");

    // Act
    let again = run_peek(&fixture);
    let second = peek(&fixture);

    // Assert
    assert_eq!(again, CommandOutcome::Completed);
    assert_eq!((&second["current"], second["entries"].as_array().map(Vec::len)), (&json!(2), Some(2)));
    assert_eq!((second["editor"]["path"].as_str(), &second["editor"]["status"]), (target.to_str(), &json!("ready")));
    assert_eq!(second["editor"]["caret"], json!({ "line": 4, "character": 12 }));
    assert!(second["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("Deeper deeper;")), "{second}");
    assert_eq!(second["editor"]["textFrom"], json!("file"), "no document has the file open");
    assert_eq!((opened_before, documents_of_the_file()), (1, 1), "the language service has one document for the file");
}

/// Covers PEEK-019: of the several places of a symbol, the first one is shown.
#[test]
fn peek_definition_when_the_symbol_has_several_definitions_should_show_the_first() {
    // Arrange
    let (fixture, service, target) = peeking_fixture().expect("the fixture can be set up");
    let deeper = fixture.file("Deeper.cs", DEEPER).expect("the file can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 3, 7, 13), location(&deeper, 1, 7, 13)]);

    // Act
    let outcome = run_peek(&fixture);
    let view = peek(&fixture);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(view["entries"].as_array().map(Vec::len), Some(1), "one entry for the symbol");
    assert_eq!((view["entries"][0]["path"].as_str(), view["editor"]["path"].as_str()), (target.to_str(), target.to_str()));
}

/// Covers PEEK-009: the button Promote to Document has an icon of its own, not the pin of a tab, beside the cross of the button Close.
#[test]
fn promote_button_when_drawn_should_have_an_icon_of_its_own() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on("class Use { Target target; }\n").expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);

    // Act
    let (promote, close) = (bounds(&mut shell, "peek-promote"), bounds(&mut shell, "peek-close"));
    let (promote_icon, close_icon) = (bounds(&mut shell, "icon-promote-to-document"), bounds(&mut shell, "icon-close"));

    // Assert
    assert!(promote.contains(&promote_icon.center()), "{promote_icon:?} in {promote:?}");
    assert!(close.contains(&close_icon.center()), "{close_icon:?} in {close:?}");
    assert!(promote.right() <= close.left());
    let pins = [shell.window.debug_bounds("icon-pin-lying"), shell.window.debug_bounds("icon-pin")];
    assert!(pins.iter().flatten().all(|pin| !promote.contains(&pin.center())), "a pin is for the tab of the document alone: {pins:?} in {promote:?}");
}
