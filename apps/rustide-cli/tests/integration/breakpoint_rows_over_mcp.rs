//! The behavior test of AGENTS.md rule 62 for the submenu Breakpoint of the editor's context menu: an agent reads its rows and runs one of them through MCP
//! alone, in a real workbench (specs/debugger/breakpoints.md, BREAKPOINT-106).

use serde_json::{Value, json};

use crate::editor_menu_limits_over_mcp::LineSession;

/// The text of the file in the last commit, whose method has one statement, on line 5.
const COMMITTED: &str = "class Cart\n{\n    void Add()\n    {\n        Count();\n    }\n}\n";

/// The text of the file now.
const CURRENT: &str = "class Cart\n{\n    void Add()\n    {\n        CountAll();\n    }\n}\n";

/// Returns the rows of the submenu Breakpoint of the active document, as the agent reads them, without the lines between them.
fn rows(session: &LineSession) -> Vec<Value> {
    let documents = session.agent_calls("state_shell_documents", &json!({})).0;
    let list = |value: &Value, place: &str| value.pointer(place).and_then(Value::as_array).cloned().unwrap_or_default();
    let open = list(&documents, "/documents");
    let active = open.into_iter().find(|document| document.get("isActive") == Some(&json!(true))).unwrap_or_default();
    let menu = list(&active, "/state/contextMenu");
    let submenu = menu.into_iter().find(|row| row.get("label") == Some(&json!("Breakpoint"))).unwrap_or_default();
    list(&submenu, "/rows").into_iter().filter(|row| row.get("kind") == Some(&json!("command"))).collect()
}

/// Returns the commands of `rows`.
fn commands_of(rows: &[Value]) -> Vec<&str> {
    rows.iter().filter_map(|row| row.get("command")?.as_str()).collect()
}

/// Covers BREAKPOINT-106: on a line without a breakpoint an agent reads the five rows that insert one. The command of the first, with its arguments, sets a
/// breakpoint there, and then the submenu has the rows of that breakpoint, one of which removes it.
#[test]
fn context_menu_when_an_agent_runs_a_breakpoint_row_should_set_the_breakpoint_and_offer_its_rows() {
    // Arrange
    let session = LineSession::with_file(None, COMMITTED.as_bytes(), CURRENT.as_bytes()).expect("the file opens");
    session.go_to("5");
    let before = rows(&session);
    let arguments_of = |row: &Value| if row["arguments"].is_object() { row["arguments"].clone() } else { json!({}) };
    let breakpoint = || session.agent_calls("state_debug_breakpoints", &json!({})).0.pointer("/breakpoints/0/line").cloned();

    // Act
    let set = session.agent_calls("command_debug_set-breakpoint", &before.first().map_or_default(arguments_of));
    let (after_setting, line) = (rows(&session), breakpoint());
    let removing = after_setting.iter().find(|row| row["command"] == json!("debug.remove-breakpoint")).map_or_default(arguments_of);
    let removed = session.agent_calls("command_debug_remove-breakpoint", &removing);

    // Assert
    let inserting = [
        "debug.set-breakpoint",
        "debug.insert-conditional-breakpoint",
        "debug.insert-tracepoint",
        "debug.insert-temporary-breakpoint",
        "debug.insert-dependent-breakpoint",
    ];
    assert_eq!(commands_of(&before), inserting);
    assert!(before.iter().all(|row| row["isImplemented"] == json!(true)), "{before:?}");
    assert!(!set.1 && !removed.1, "{set:?} {removed:?}");
    assert_eq!(line, Some(json!(5)));
    let offered = commands_of(&after_setting);
    assert!(offered.contains(&"debug.switch-breakpoint") && !offered.contains(&"debug.set-breakpoint"), "{offered:?}");
    assert_eq!((breakpoint(), commands_of(&rows(&session))), (None, inserting.to_vec()));
}
