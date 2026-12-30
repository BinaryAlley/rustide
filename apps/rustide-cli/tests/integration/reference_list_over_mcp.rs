//! Behavior test of AGENTS.md rules 61 to 63 for the list of references of a reference hint (specs/editor/reference-hints.md): an agent opens it, reads the
//! places that it may read, and goes to one, through MCP alone, against a real workbench.

use std::{fs, path::Path, sync::Arc, time::Duration};

use gpui::TestAppContext;
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{
    CompletionItemKind, DescriptionPart, FoundReferences, LanguageService, ReferenceCount, ReferenceDefinition, ReferenceKind, ReferencePlace,
    ReferenceSearchStep, fixtures::FakeLanguageService,
};
use rustide_text::ByteOffset;
use serde_json::{Value, json};

use crate::undo_redo_over_mcp::Agent;

/// The text of the file with the hint.
const SHELF: &str = "class Shelf\n{\n    void Fill();\n}\n";

/// The state of the list.
const LIST: &str = "state_reference-list";

/// Registers a language for C# files that finds declarations and counts `Shelf` once.
fn count_in(context: &TestAppContext) -> Arc<FakeLanguageService> {
    let service = Arc::new(FakeLanguageService::default());
    service.count_name("Shelf", ReferenceCount { count: 2, has_more: false });
    service.find_references_in(Vec::new());
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
    context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: Some(Arc::new(FakeStructureProvider)),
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
    service
}

/// Returns a use of `Shelf` on line 1 of `path`, whose text is `code`.
fn place(path: &Path, code: &str) -> ReferencePlace {
    ReferencePlace {
        definition: 0,
        project: Arc::from("Orchard.App"),
        path: Arc::from(path),
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 6,
        kind: ReferenceKind::Other,
        code: vec![DescriptionPart { text: code.to_owned(), classification: None }],
        name_in_code: ByteOffset::new(0)..ByteOffset::new(5),
    }
}

/// Covers REFHINT-061 and REFHINT-062 with MCPOPTIONS-059: an agent opens the list, is told only of the place in its folder, goes there, which closes the list,
/// and learns that nothing is open any more.
#[test]
fn serve_mcp_when_an_agent_opens_the_list_of_references_should_let_it_read_and_use_what_it_may() {
    // Arrange
    let agent = Agent::new().expect("the workbench is created");
    let service = count_in(&agent.context);
    let outside = tempfile::tempdir().expect("a folder can be made");
    let (inside_path, outside_path) = (agent.folder.path().join("Inside.cs"), outside.path().join("Vault.cs"));
    fs::write(&inside_path, "Shelf inside;\n").expect("the file can be written");
    fs::write(&outside_path, "Shelf treasure7301;\n").expect("the file can be written");
    let path = agent.open("Shelf.cs", SHELF).expect("the file opens");
    agent.context.executor().advance_clock(Duration::from_secs(3));
    agent.context.run_until_parked();

    // Act
    let shown = agent.call("command_editor_show-references", &json!({ "path": path, "line": "1" }));
    let code = vec![DescriptionPart { text: "class Shelf".to_owned(), classification: None }];
    let definitions = vec![ReferenceDefinition { number: 0, code, kind: CompletionItemKind::Class, declaration: None }];
    let places = vec![place(&outside_path, "Shelf treasure7301;"), place(&inside_path, "Shelf inside;")];
    service.tell_references(0, Ok(ReferenceSearchStep::Found(FoundReferences { definitions, places })));
    service.tell_references(0, Ok(ReferenceSearchStep::Finished { symbol: "Shelf".to_owned(), has_more: false }));
    agent.context.run_until_parked();
    let list = agent.read(LIST);
    let opened = agent.call("command_symbol-results_open", &json!({ "row": "0" }));
    let closed = agent.call("command_reference-list_close", &json!({}));

    // Assert
    assert!(!shown.1, "{shown:?}");
    assert_eq!((list.get("line"), list.get("isSearching"), list.get("locationCount")), (Some(&json!(1)), Some(&json!(false)), Some(&json!(1))), "{list}");
    assert!(list.to_string().contains("Inside.cs"), "{list}");
    assert!(!list.to_string().contains("treasure7301") && !list.to_string().contains("Vault.cs"), "{list}");
    assert!(!opened.1, "{opened:?}");
    let documents = agent.read("state_shell_documents");
    assert_eq!(documents.get("active"), Some(&json!(inside_path.to_string_lossy())));
    assert_eq!(agent.read(LIST), Value::Null);
    assert!(closed.1, "no list is open: {closed:?}");
}
