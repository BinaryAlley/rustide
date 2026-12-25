//! Integration tests for Peek Definition through automation (specs/editor/peek-definition.md, AGENTS.md rules 22, 61 and 62): an agent runs its commands
//! and reads its state as it reads every other.

use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_language::{SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use serde_json::{Value, json};

use crate::{
    edit_shell::{EditShell, Place},
    editor_context_menu::{read_state, use_language_service},
    focus_after_closing::is_explorer_open,
};

/// The text of the document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\n";

/// The text of the file that holds the first definition: `Target` on line 2, and a use of `Deeper` at byte 28.
const TARGET: &str = "// first\nclass Target {\n    Deeper deeper;\n}\n";

/// The text of the file that holds the second definition.
const DEEPER: &str = "class Deeper;\n";

/// Runs the command `id` with the arguments `pairs` as an agent does, lets what it started arrive, and returns how it ended.
fn run_as_agent(shell: &EditShell, id: &str, pairs: &[(&str, &str)]) -> Option<RunOutcome> {
    let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let response = shell.context.update(|app| answer_request(AutomationRequest::RunCommand { command: id.to_owned(), arguments }, app));
    shell.settle();
    match response {
        AutomationResponse::CommandRun { outcome } => Some(outcome),
        AutomationResponse::Commands { .. } | AutomationResponse::States { .. } | AutomationResponse::State { .. } | AutomationResponse::Error { .. } => None,
    }
}

/// Returns whether the command that ended with `outcome` did what it is for.
const fn is_completed(outcome: Option<&RunOutcome>) -> bool {
    matches!(outcome, Some(RunOutcome::Completed { .. }))
}

/// Returns the state of the document at `path`, as an agent reads it.
fn document_state(shell: &EditShell, path: &str) -> Value {
    let documents = read_state(shell, "shell.documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().find(|document| document.get("path") == Some(&json!(path))).and_then(|document| document.get("state")).cloned().unwrap_or_default()
}

/// Returns the place of a name of six letters at `line` and column 7 of the file at `path`.
fn location(path: &Path, line: u32) -> SymbolLocation {
    SymbolLocation { path: path.to_path_buf(), start_line: line, start_column: 7, end_line: line, end_column: 13, code: Vec::new() }
}

/// Covers PEEK-001, PEEK-002, PEEK-010, PEEK-011, PEEK-013 and PEEK-016: an agent peeks at a definition, peeks again from inside the view, moves between the
/// two, reads what the view shows, and promotes the view to a document.
#[test]
fn answer_request_when_an_agent_peeks_should_show_the_definitions_in_state_and_promote_the_view() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    let source = shell.open("Use.cs", USE).expect("the source opens");
    let (target, deeper) = (shell.folder().join("Target.cs"), shell.folder().join("Deeper.cs"));
    fs::write(&target, TARGET).expect("the target can be written");
    fs::write(&deeper, DEEPER).expect("the second target can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 2)]);
    service.set_symbol_name("Target");

    // Act
    let selected = run_as_agent(&shell, "editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    let peeked = run_as_agent(&shell, "edit.peek-definition", &[]);
    let first = document_state(&shell, &source)["peekDefinition"].clone();
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&deeper, 1)]);
    service.set_symbol_name("Deeper");
    let selected_inside = run_as_agent(&shell, "editor.set-selection", &[("anchor", "29"), ("head", "29")]);
    let peeked_again = run_as_agent(&shell, "edit.peek-definition", &[]);
    let second = document_state(&shell, &source)["peekDefinition"].clone();
    let went_back = run_as_agent(&shell, "editor.peek-previous", &[]);
    let back = document_state(&shell, &source)["peekDefinition"].clone();
    let shown = run_as_agent(&shell, "editor.peek-show", &[("index", "2")]);
    let promoted = run_as_agent(&shell, "editor.peek-promote", &[]);
    let documents = read_state(&shell, "shell.documents");

    // Assert
    for (name, outcome) in [
        ("set-selection", &selected),
        ("peek-definition", &peeked),
        ("set-selection inside", &selected_inside),
        ("peek-definition inside", &peeked_again),
        ("peek-previous", &went_back),
        ("peek-show", &shown),
        ("peek-promote", &promoted),
    ] {
        assert!(is_completed(outcome.as_ref()), "{name}: {outcome:?}");
    }
    assert_eq!((&first["line"], &first["current"], &first["hasKeyboard"]), (&json!(1), &json!(1), &json!(true)), "{first}");
    assert_eq!((&first["entries"][0]["file"], &first["entries"][0]["symbol"]), (&json!("Target.cs"), &json!("Target")));
    assert_eq!((&first["editor"]["status"], &first["editor"]["textFrom"], &first["editor"]["isReadOnly"]), (&json!("ready"), &json!("file"), &json!(true)));
    assert!(
        first["editor"]["visibleText"].as_str().is_some_and(|text| text.contains("class Target {")),
        "PEEK-016: an agent reads what a person sees: {first}"
    );
    assert_eq!(second["entries"].as_array().map(Vec::len), Some(2), "PEEK-010: peeking from inside adds an entry: {second}");
    assert_eq!((&second["current"], &second["editor"]["path"]), (&json!(2), &json!(deeper.to_string_lossy())));
    assert_eq!((&back["current"], &back["editor"]["path"]), (&json!(1), &json!(target.to_string_lossy())));
    assert_eq!(back["editor"]["selection"], json!({ "anchor": 29, "head": 29 }), "the first entry kept its caret");
    assert_eq!(documents.get("active"), Some(&json!(deeper.to_string_lossy())), "PEEK-011: the promoted file is the active document");
    assert_eq!(document_state(&shell, &source)["peekDefinition"], Value::Null, "PEEK-011: promoting closes the view");
    assert_eq!(service.symbol_location_calls().len(), 2);
}

/// Covers PEEK-001 and AGENTS.md rules 22 and 30: an agent finds every command of the peek view among the commands, as implemented, and is told plainly when
/// one of them has nothing to act on.
#[test]
fn answer_request_when_an_agent_lists_the_commands_should_find_those_of_the_peek_view() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Use.cs", USE).expect("the source opens");
    let expected = [
        "edit.peek-definition",
        "editor.peek-close",
        "editor.peek-next",
        "editor.peek-previous",
        "editor.peek-promote",
        "editor.peek-show",
        "editor.peek-switch-focus",
    ];

    // Act
    let listed = shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let closed = run_as_agent(&shell, "editor.peek-close", &[]);

    // Assert
    let AutomationResponse::Commands { commands } = listed else {
        panic!("automation lists the commands");
    };
    for id in expected {
        let command = commands.iter().find(|command| command.id == id).expect("the command is registered");
        assert!(command.is_implemented, "{id}");
    }
    assert!(!is_completed(closed.as_ref()), "without a peek view, closing it does not look like it worked: {closed:?}");
}

/// Covers PEEK-027 and PEEK-016: an agent finds the command for the height of the peek view, which needs no permission, changes the height with it, reads the
/// new one in the state, and is told why when it names no number or no view is open.
#[test]
fn answer_request_when_an_agent_sets_the_height_of_the_peek_view_should_change_it_and_show_it_in_state() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    let source = shell.open("Use.cs", USE).expect("the source opens");
    let target = shell.folder().join("Target.cs");
    fs::write(&target, TARGET).expect("the target can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 2)]);
    let set_height = |rows: &str| run_as_agent(&shell, "editor.peek-set-height", &[("rows", rows)]);
    let rows = || document_state(&shell, &source)["peekDefinition"]["rows"].clone();

    // Act
    let listed = shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let without_view = set_height("12");
    run_as_agent(&shell, "editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    run_as_agent(&shell, "edit.peek-definition", &[]);
    let (usual, set, now) = (rows(), set_height("12"), rows());
    let (refused, after) = (set_height("high"), rows());

    // Assert
    let AutomationResponse::Commands { commands } = listed else {
        panic!("automation lists the commands");
    };
    let command = commands.iter().find(|command| command.id == "editor.peek-set-height").expect("the command is registered");
    assert!(command.is_implemented);
    assert_eq!(command.agent_access, AgentAccessDescription::Harmless);
    assert!(!is_completed(without_view.as_ref()), "{without_view:?}");
    assert!(is_completed(set.as_ref()), "{set:?}");
    assert_ne!(usual, json!(12));
    assert_eq!((now, after), (json!(12), json!(12)));
    assert!(matches!(&refused, Some(RunOutcome::Failed { message }) if message.contains("rows")), "{refused:?}");
}

/// Covers PEEK-001 and PEEK-013: with a peek view open, Shift+Esc moves the keyboard between the view and the document while the editor has the focus, and
/// still closes a tool window that has it.
#[test]
fn press_when_a_peek_view_is_open_should_switch_the_keyboard_in_the_editor_and_close_a_tool_window_elsewhere() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    shell.open("Use.cs", USE).expect("the source opens");
    let target = shell.folder().join("Target.cs");
    fs::write(&target, TARGET).expect("the target can be written");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(&target, 2)]);
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    shell.settle();
    shell.focus(Place::Document);
    let has_keyboard = |shown: &EditShell| shown.editor()["peekDefinition"]["hasKeyboard"].clone();

    // Act
    let at_first = has_keyboard(&shell);
    shell.press("shift-escape");
    let after_switch = has_keyboard(&shell);
    let was_open = is_explorer_open(&shell);
    shell.focus(Place::Tree);
    shell.press("shift-escape");

    // Assert
    assert_eq!((at_first, after_switch), (json!(true), json!(false)), "PEEK-013: Shift+Esc in the editor moves the keyboard");
    assert!(was_open, "Shift+Esc in the editor closes no tool window while a peek view is open");
    assert!(!is_explorer_open(&shell), "PEEK-001: Shift+Esc closes the tool window that has the focus, as before");
    assert_eq!(has_keyboard(&shell), json!(false), "and leaves the peek view as it was");
}

/// Covers PEEK-028 and AGENTS.md rules 61 to 63: an agent reads the rows of the menu of the file's tab, copies the path, and saves the document that has the
/// file open, without a permission, as with Save.
#[test]
fn answer_request_when_an_agent_uses_the_menu_of_the_tab_should_save_and_copy_the_file_in_the_view() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    let target = shell.open("Target.cs", TARGET).expect("the target opens");
    run_as_agent(&shell, "editor.insert-text", &[("text", "// new\n")]);
    let source = shell.open("Use.cs", USE).expect("the source opens");
    service.set_symbol_locations(SymbolRelation::Definition, vec![location(Path::new(&target), 2)]);
    run_as_agent(&shell, "editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    run_as_agent(&shell, "edit.peek-definition", &[]);
    let on_disk = || fs::read_to_string(&target).unwrap_or_default().contains("// new");

    // Act
    let labels: Vec<Value> =
        document_state(&shell, &source)["peekDefinition"]["tabMenu"].as_array().into_iter().flatten().map(|row| row["label"].clone()).collect();
    let was_saved = on_disk();
    let saved = run_as_agent(&shell, "editor.peek-save", &[]);
    let copied = run_as_agent(&shell, "editor.peek-copy-full-path", &[]);
    let opened = run_as_agent(&shell, "editor.peek-open-containing-folder", &[]);

    // Assert
    assert_eq!(labels, [json!("Save Target.cs"), json!("Copy Full Path"), json!("Open Containing Folder"), json!("Keep Tab Open")]);
    assert!(matches!(saved, Some(RunOutcome::Started { .. })) && is_completed(copied.as_ref()), "{saved:?}, {copied:?}");
    assert_eq!((was_saved, on_disk()), (false, true));
    assert_eq!(shell.context.read_from_clipboard().and_then(|item| item.text()), Some(target));
    assert!(!is_completed(opened.as_ref()), "a command that does nothing yet says so: {opened:?}");
}
