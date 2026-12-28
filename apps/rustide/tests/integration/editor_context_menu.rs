//! Integration tests for the editor's context menu and symbol navigation through automation (specs/editor/editor-context-menu.md,
//! specs/editor/go-to-definition.md, AGENTS.md rules 22, 61 and 62).

use std::{collections::BTreeMap, fs, sync::Arc};

use gpui::TestAppContext;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{DescriptionPart, LanguageService, SymbolLocation, SymbolRelation, fixtures::FakeLanguageService};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// Returns `state`, as an agent reads it through automation, or null when it cannot be read.
pub(crate) fn read_state(shell: &EditShell, state: &str) -> Value {
    match shell.context.update(|app| answer_request(AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }, app)) {
        AutomationResponse::State { value, .. } => value,
        AutomationResponse::Commands { .. } | AutomationResponse::CommandRun { .. } | AutomationResponse::States { .. } | AutomationResponse::Error { .. } => {
            Value::Null
        }
    }
}

/// Registers `service` as the language service of C# files, after the workbench's own registrations.
pub(crate) fn use_language_service(shell: &EditShell, service: &Arc<FakeLanguageService>) {
    register_language_service(&shell.context, service);
}

/// Registers `service` as the language service of C# files in the application `context`, after its own registrations.
pub(crate) fn register_language_service(context: &TestAppContext, service: &Arc<FakeLanguageService>) {
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(service);
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: None,
                line_comment: None,
                classifier: None,
                language_service: Some(registered),
                indentation_provider: None,
                bracket_pairs: None,
                opening_brace_style: None,
                new_file_contents: None,
            },
        );
    });
}

/// Covers EDCTX-002, EDCTX-004, EDCTX-007 and NOTDONE-006: agents read the commands and the document's context menu rows through automation, see which work and
/// find no Copilot row.
#[test]
fn answer_request_when_reading_the_context_menu_should_list_its_commands_and_omit_copilot() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Use.cs", "class Use { }\n").expect("the file opens");

    // Act
    let listed = shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let placeholder = shell
        .context
        .update(|app| answer_request(AutomationRequest::RunCommand { command: "edit.view-call-hierarchy".to_owned(), arguments: BTreeMap::new() }, app));
    let documents = read_state(&shell, "shell.documents");

    // Assert
    let AutomationResponse::Commands { commands } = listed else {
        panic!("automation lists the commands");
    };
    let find_command = |id: &str| commands.iter().find(|command| command.id == id).cloned();
    let expected_commands = [
        ("edit.go-to-definition", "Go To Definition", Some("F12"), true),
        ("edit.go-to-base", "Go To Base", Some("Alt+Home"), true),
        ("edit.go-to-implementation", "Go To Implementation", Some("Ctrl+F12"), true),
        ("edit.peek-definition", "Peek Definition", Some("Alt+F12"), true),
        ("edit.quick-actions", "Quick Actions and Refactorings...", Some("Ctrl+."), true),
        ("editor.run-tests", "Run Tests", Some("Ctrl+R, T"), true),
        ("editor.debug-tests", "Debug Tests", Some("Ctrl+R, Ctrl+T"), false),
    ];
    for (id, label, shortcut, is_implemented) in expected_commands {
        let found = find_command(id).expect("the command is registered");
        assert_eq!((found.label.as_str(), found.shortcut.as_deref(), found.is_implemented), (label, shortcut, is_implemented), "{id}");
    }
    assert!(
        commands.iter().all(|command| !command.id.to_ascii_lowercase().contains("copilot") && !command.label.to_ascii_lowercase().contains("copilot")),
        "no command mentions Copilot"
    );
    assert!(matches!(placeholder, AutomationResponse::CommandRun { outcome: RunOutcome::NotImplemented { .. } }), "a row that does nothing reports so");

    let document = documents.pointer("/documents/0/state").cloned().unwrap_or_default();
    assert_eq!(document.get("isContextMenuOpen"), Some(&json!(false)));
    let rows = document.get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    let row_with_command = |id: &str| rows.iter().find(|row| row.get("command") == Some(&json!(id))).cloned().unwrap_or_default();
    assert!(rows.iter().all(|row| !row.get("label").and_then(Value::as_str).unwrap_or_default().to_ascii_lowercase().contains("copilot")));
    let definition = row_with_command("edit.go-to-definition");
    assert_eq!(
        (definition.get("label"), definition.get("shortcut"), definition.get("isImplemented")),
        (Some(&json!("Go To Definition")), Some(&json!("F12")), Some(&json!(true)))
    );
    let quick = row_with_command("edit.quick-actions");
    assert_eq!((quick.get("label"), quick.get("isImplemented")), (Some(&json!("Quick Actions and Refactorings...")), Some(&json!(true))));
    let outlining = rows.iter().find(|row| row.get("label") == Some(&json!("Outlining"))).cloned().unwrap_or_default();
    assert_eq!(outlining.get("isImplemented"), Some(&json!(true)));
}

/// Covers EDCTX-001, GODEF-001, GODEF-002 and GODEF-006: an agent runs Go To Definition through automation, which opens the target file through the document
/// well and puts the caret before the name there.
#[test]
fn answer_request_when_going_to_definition_should_open_the_target_with_the_caret_before_the_name() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    let source = shell.open("Use.cs", "class Shelf { void Fill() { Shelf s; } }\n").expect("the source opens");
    let target = shell.folder().join("Target.cs");
    fs::write(&target, "class Target;\n").expect("the target can be written");
    service.set_symbol_locations(
        SymbolRelation::Definition,
        vec![SymbolLocation {
            path: target.clone(),
            start_line: 1,
            start_column: 7,
            end_line: 1,
            end_column: 13,
            code: vec![DescriptionPart { text: "class Target".to_owned(), classification: None }],
        }],
    );
    shell.run("editor.set-selection", &[("path", source.as_str()), ("anchor", "6"), ("head", "6")]);
    let mut arguments = BTreeMap::new();
    arguments.insert("path".to_owned(), source);

    // Act
    let response = shell.context.update(|app| answer_request(AutomationRequest::RunCommand { command: "edit.go-to-definition".to_owned(), arguments }, app));
    shell.settle();
    let documents = read_state(&shell, "shell.documents");

    // Assert
    assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{response:?}");
    let target_path = target.to_string_lossy().into_owned();
    assert_eq!(documents.get("active"), Some(&json!(target_path)));
    let target_document = documents
        .get("documents")
        .and_then(Value::as_array)
        .and_then(|documents| documents.iter().find(|document| document.get("path") == Some(&json!(target_path))))
        .cloned()
        .unwrap_or_default();
    let selection = target_document.pointer("/state/selection").cloned().unwrap_or_default();
    assert_eq!((selection.get("anchor").and_then(Value::as_u64), selection.get("head").and_then(Value::as_u64)), (Some(6), Some(6)));
    assert_eq!(service.symbol_location_calls().len(), 1);
}
