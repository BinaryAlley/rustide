//! Integration tests for the results of Go To Implementation and Find All References as an attached agent runs and reads them
//! (specs/editor/go-to-definition.md, GODEF-014 and GODEF-016; specs/editor/find-all-references.md; AGENTS.md rules 61 and 62).

use std::{fs, sync::Arc};

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{
    CompletionItemKind, DescriptionPart, FoundReferences, LanguageService, ReferenceDefinition, ReferenceKind, ReferencePlace, ReferenceSearchStep,
    SymbolLocation, SymbolRelation, fixtures::FakeLanguageService,
};
use rustide_syntax::Classification;
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::mcp_shell::{Agent, McpShell, settings_with};

/// Registers `service` as the language service of C# files, after the workbench's own registrations.
fn use_language_service(shell: &McpShell, service: &Arc<FakeLanguageService>) {
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(service);
    shell.context.update(|app| {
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

/// Returns the state `symbol-results.window` as `agent` reads it, or null when it gets none.
fn results_as(shell: &McpShell, agent: &Agent) -> Value {
    match shell.ask(agent, AutomationRequest::ReadState { state: "symbol-results.window".to_owned(), start: None, count: None }) {
        Ok(AutomationResponse::State { value, .. }) => value,
        _ => Value::Null,
    }
}

/// Covers GODEF-004, GODEF-014, GODEF-016 and GODEF-018: an attached agent runs Go To Implementation, reads the name on the tab, the title bar's text and
/// the code of each place in the parts that are colored, collapses the group and opens a place, all through the commands and the state that a person has.
/// The controls of the toolbar work for the agent too (FINDREF-017).
#[test]
fn run_command_when_an_agent_goes_to_implementation_should_show_and_drive_the_results_as_a_person_does() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    shell.open_solution().expect("the solution opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    let (source, target) = (shell.home.file("Use.cs"), shell.home.file("Shelf.cs"));
    fs::write(&source, "class Use;\n").expect("the source can be written");
    fs::write(&target, "class Shelf;\n").expect("the target can be written");
    let (source_path, target_path) = (source.to_string_lossy().into_owned(), target.to_string_lossy().into_owned());
    let part = |text: &str, classification: Option<Classification>| DescriptionPart { text: text.to_owned(), classification };
    service.set_symbol_name("IShelf");
    let found_place = SymbolLocation {
        path: target,
        start_line: 1,
        start_column: 7,
        end_line: 1,
        end_column: 12,
        code: vec![part("class", Some(Classification::KEYWORD)), part(" ", None), part("Shelf", Some(Classification::TYPE_CLASS))],
    };
    service.set_symbol_locations(SymbolRelation::Implementation, vec![found_place.clone(), found_place]);
    let agent = shell.attach().expect("an agent can attach");
    let opened_source = shell.run_as(&agent, "file.open-file", &[("path", &source_path)]);
    shell.settle();

    // Act
    let found = shell.run_as(&agent, "edit.go-to-implementation", &[("path", &source_path)]);
    shell.settle();
    let shown = results_as(&shell, &agent);
    let selected = shell.run_as(&agent, "symbol-results.select", &[("row", "0")]);
    let copied = shell.run_as(&agent, "symbol-results.copy", &[]);
    let collapsed = shell.run_as(&agent, "symbol-results.toggle-group", &[("project", "Miscellaneous Files")]);
    let when_collapsed = results_as(&shell, &agent);
    let opened = shell.run_as(&agent, "symbol-results.open", &[("row", "0")]);
    shell.settle();

    // Assert
    let is_completed = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!(
        is_completed(&opened_source) && is_completed(&found) && is_completed(&collapsed) && is_completed(&opened),
        "{opened_source:?} {found:?} {collapsed:?} {opened:?}"
    );
    assert!(is_completed(&selected) && is_completed(&copied), "{selected:?} {copied:?}");
    assert_eq!(shown.get("tabTitle"), Some(&json!("'IShelf' implementations")));
    assert_eq!(shown.get("title"), Some(&json!("'IShelf' implementations - Entire solution")));
    assert_eq!(shown.get("isShown"), Some(&json!(true)));
    assert_eq!(shown.pointer("/locations/0/code"), Some(&json!("class Shelf")));
    assert_eq!(
        shown.pointer("/locations/0/codeParts"),
        Some(&json!([
            { "text": "class", "classification": "keyword" },
            { "text": " ", "classification": null },
            { "text": "Shelf", "classification": "type.class" },
        ]))
    );
    let toolbar = shown.get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
    let controls: Vec<_> = toolbar.iter().filter(|item| item.get("command").is_some()).collect();
    assert_eq!(controls.len(), 9, "GODEF-016: {toolbar:?}");
    assert!(controls.iter().all(|item| item.get("isImplemented") == Some(&json!(true))), "each control says that it works: {toolbar:?}");
    assert_eq!(shown.pointer("/groups/0/isCollapsed"), Some(&json!(false)));
    assert_eq!(when_collapsed.pointer("/groups/0/isCollapsed"), Some(&json!(true)));
    assert_eq!(shell.state("shell.documents").get("active"), Some(&json!(target_path)), "the place opens for the agent as for a person");
}

/// Covers FINDREF-001, FINDREF-013, FINDREF-018, FINDREF-019 and FINDREF-025: an attached agent finds the references of a name, reads them, filters them, keeps
/// them and goes to one with the commands and the state that a person has.
#[test]
fn run_command_when_an_agent_finds_references_should_show_and_drive_the_results_as_a_person_does() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    shell.open_solution().expect("the solution opens");
    let service = Arc::new(FakeLanguageService::default());
    use_language_service(&shell, &service);
    service.find_references_in(Vec::new());
    let source = shell.home.file("Use.cs");
    fs::write(&source, "class Use { Use first; Use other; }\n").expect("the source can be written");
    let path = source.to_string_lossy().into_owned();
    let part = |text: &str| vec![DescriptionPart { text: text.to_owned(), classification: None }];
    let place = |column: u32, line: &str| ReferencePlace {
        definition: 0,
        project: Arc::from("Sample"),
        path: Arc::from(source.as_path()),
        start_line: 1,
        start_column: column,
        end_line: 1,
        end_column: column + 3,
        kind: ReferenceKind::Other,
        code: part(line),
        name_in_code: ByteOffset::new(0)..ByteOffset::new(3),
    };
    let definition = ReferenceDefinition { number: 0, code: part("class Use"), kind: CompletionItemKind::Class, declaration: None };
    let found = FoundReferences { definitions: vec![definition], places: vec![place(13, "Use first;"), place(24, "Use other;")] };
    let agent = shell.attach().expect("an agent can attach");
    shell.run_as(&agent, "file.open-file", &[("path", &path)]);
    shell.settle();

    // Act
    let searched = shell.run_as(&agent, "edit.find-all-references", &[]);
    service.tell_references(0, Ok(ReferenceSearchStep::Found(found)));
    shell.settle();
    let while_searching = results_as(&shell, &agent);
    service.tell_references(0, Ok(ReferenceSearchStep::Finished { symbol: "Use".to_owned(), has_more: false }));
    shell.settle();
    let filtered = shell.run_as(&agent, "symbol-results.search", &[("text", "OTHER")]);
    let kept = shell.run_as(&agent, "symbol-results.keep-results", &[]);
    let shown = results_as(&shell, &agent);
    let at_the_definition = shell.run_as(&agent, "symbol-results.next-location", &[]);
    let opened = shell.run_as(&agent, "symbol-results.next-location", &[]);
    shell.settle();

    // Assert
    for outcome in [searched, filtered, kept, at_the_definition, opened] {
        assert!(matches!(outcome, Some(RunOutcome::Completed { .. })), "{outcome:?}");
    }
    assert_eq!((while_searching.get("isSearching"), while_searching.get("locationCount")), (Some(&json!(true)), Some(&json!(2))));
    assert_eq!(
        (shown.get("isSearching"), shown.get("isKept"), shown.get("tabTitle")),
        (Some(&json!(false)), Some(&json!(true)), Some(&json!("'Use' references")))
    );
    assert_eq!((shown.pointer("/locations/0/isShown"), shown.pointer("/locations/1/isShown")), (Some(&json!(false)), Some(&json!(true))));
    assert_eq!(results_as(&shell, &agent).get("selectedRow"), Some(&json!(1)), "after the heading of the definition comes the next place that is shown");
}
