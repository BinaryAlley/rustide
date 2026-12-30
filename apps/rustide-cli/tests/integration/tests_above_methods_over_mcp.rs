//! The behavior test of TESTEXP-080 to TESTEXP-084 through MCP (AGENTS.md rule 62): an agent reads the test in the line of the reference hints, opens its box
//! and goes to it, against a real workbench whose hosts a program plays.

use std::sync::Arc;

use rustide_commands::CommandOutcome;
use rustide_editor::{DeclaredName, NavigationMember, NavigationOutline, NavigationType, StructureProvider, StructureRegion, fixtures::FakeStructureProvider};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{Accessibility, CompletionItemKind, LanguageService, ReferenceCount, fixtures::FakeLanguageService};
use rustide_text::{ByteOffset, TextSnapshot};
use serde_json::{Value, json};

use crate::{
    dangerous_actions_over_mcp::is_refused,
    test_places_over_mcp::TestsSession,
    tests_over_mcp::{FAILURE, TEST_NAME, run_lines},
};

/// The text of the file of the test.
const CART_TESTS: &str = "class CartTests\n{\n    void Adds_the_price();\n}\n";

/// The state of the box.
const BOX: &str = "state_test-box";

/// Knows the one class of [`CART_TESTS`] with its method.
#[derive(Debug)]
struct CartProvider;

impl StructureProvider for CartProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        FakeStructureProvider.regions(snapshot)
    }

    fn declared_names(&self, snapshot: &TextSnapshot) -> Vec<DeclaredName> {
        FakeStructureProvider.declared_names(snapshot)
    }

    fn navigation_outline(&self, snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        let text = snapshot.to_text();
        let range_of = |part: &str| text.find(part).map(|start| ByteOffset::new(start)..ByteOffset::new(start + part.len()));
        let method = NavigationMember {
            signature: "Adds_the_price()".to_owned(),
            name: "Adds_the_price".to_owned(),
            kind: CompletionItemKind::Method,
            accessibility: Accessibility::Public,
            declaration: range_of("void Adds_the_price();")?,
            name_range: range_of("Adds_the_price")?,
        };
        let class = NavigationType {
            full_name: "Shop.Tests.CartTests".to_owned(),
            kind: CompletionItemKind::Class,
            accessibility: Accessibility::Public,
            declaration: range_of("class CartTests")?.start..ByteOffset::new(text.len()),
            name: range_of("CartTests")?,
            members: vec![method],
        };
        Some(NavigationOutline::new(vec![class], snapshot))
    }
}

/// Registers a language for C# files that knows [`CART_TESTS`] and counts its names.
fn count_in(session: &TestsSession) {
    let service = Arc::new(FakeLanguageService::default());
    for name in ["CartTests", "Adds_the_price"] {
        service.count_name(name, ReferenceCount { count: 0, has_more: false });
    }
    let registered: Arc<dyn LanguageService> = service;
    session.context.update(|app| {
        register_language(
            app,
            LanguageSupport {
                can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                structure_provider: Some(Arc::new(CartProvider)),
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

/// Returns the parts of the hint above the line `line` of the one open document.
fn parts_above(session: &TestsSession, line: u64) -> Vec<Value> {
    let documents = session.call("state_shell_documents", &json!({})).0;
    let hints = documents.pointer("/documents/0/state/referenceHints").and_then(Value::as_array).cloned().unwrap_or_default();
    let hint = hints.into_iter().find(|hint| hint.get("line").and_then(Value::as_u64) == Some(line)).unwrap_or_default();
    hint.get("parts").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Covers TESTEXP-080 to TESTEXP-084 and TESTEXP-111 through MCP: the agent reads the part of the test, opens the box, may not run the test without Run
/// Programs, reads the result once a person has run it, and goes to the test, which closes the box.
#[test]
fn serve_mcp_when_an_agent_uses_the_test_above_a_method_should_let_it_read_and_go_but_not_run() {
    // Arrange
    let session = TestsSession::open(CART_TESTS, |_, _| run_lines()).expect("the solution opens and its test is found");
    count_in(&session);
    let path = session.source().display().to_string();
    let opened = session.call("command_file_open-file", &json!({ "path": path }));
    let has_part = session.wait_until(|waiting| !parts_above(waiting, 3).is_empty());
    let hosts_before = session.started_hosts();

    // Act
    let part = parts_above(&session, 3);
    let shown = session.call("command_test_show-test-at-hint", &json!({ "path": path, "line": "3" }));
    let before = session.call(BOX, &json!({})).0;
    let refused = session.call("command_test-box_run", &json!({}));
    let hosts_after = session.started_hosts();
    let for_a_person = session.run_as_a_person("test-box.run");
    let has_result = session.wait_until(|waiting| waiting.call(BOX, &json!({})).0.to_string().contains(FAILURE));
    let gone = session.call("command_test-box_go-to-test", &json!({}));

    // Assert
    assert!(!opened.1 && has_part, "{opened:?}: {}", session.call("state_shell_documents", &json!({})).0);
    assert_eq!(part.first().and_then(|first| first.get("command")), Some(&json!("test.show-test-at-hint")), "{part:?}");
    assert!(!shown.1 && before.to_string().contains(TEST_NAME), "{shown:?}, {before}");
    assert!(is_refused(Some(&refused), "Run Programs"), "{refused:?}");
    assert_eq!(hosts_after, hosts_before, "something ran for the agent");
    assert!(matches!(for_a_person, CommandOutcome::Started { .. }) && has_result, "{for_a_person:?}");
    assert!(!gone.1, "{gone:?}");
    assert_eq!(session.call(BOX, &json!({})).0, Value::Null, "the box is closed");
}
