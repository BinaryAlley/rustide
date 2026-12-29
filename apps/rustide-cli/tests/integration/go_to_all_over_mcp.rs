//! Behavior tests of AGENTS.md rules 62 and 63 for Go To All: an agent finds a file and a line through MCP alone and goes there, and reads nothing of what is
//! closed to it (GOTOALL-019 to GOTOALL-021).

use rustide_user_interface::{ClosedFolder, ClosedFolders};
use serde_json::json;

use crate::{
    find_in_files_over_mcp::{SharedWorkbench, solution_that_leads_outside},
    real_host_shell::RealHostShell,
};

/// The tool that opens the box.
const GO_TO_ALL: &str = "command_edit_go-to-all";

/// The tool that reads it.
const STATE: &str = "state_go-to-all";

/// Covers GOTOALL-019 and LONGSTATE-010.
#[test]
fn serve_mcp_when_an_agent_looks_for_a_file_should_let_it_read_the_rows_in_parts_and_go_to_one() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");

    // Act
    let (opened, open_failed) = shared.agent_call(GO_TO_ALL, json!({ "text": "f:cart" }));
    let (found, _) = shared.agent_call(STATE, json!({}));
    let (behind, _) = shared.agent_call(STATE, json!({ "start": 1, "count": 1 }));
    let (gone, go_failed) = shared.agent_call("command_go-to-all_go", json!({}));

    // Assert
    assert!(!open_failed && !go_failed, "{opened}, {gone}");
    assert_eq!((&found["rowCount"], &found["rows"][0]["title"], &found["isOpenByPerson"]), (&json!(1), &json!("Cart.cs"), &json!(false)), "{found}");
    assert_eq!((&behind["firstRow"], &behind["rows"]), (&json!(1), &json!([])), "{behind}");
    shared.wait_until("the file is open", || !shared.open_documents().is_empty());
    let documents = shared.open_documents();
    assert!(matches!(documents.as_slice(), [path] if path.ends_with("Cart.cs")), "{documents:?}");
}

/// Covers GOTOALL-020 and GOTOALL-021: of a person's search an agent reads only the rows in its folders, is told that some are missing but not how many, and
/// changes nothing.
#[test]
fn serve_mcp_when_a_person_searches_should_tell_an_agent_only_the_rows_in_its_folders() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("edit.go-to-text", &[("text", "total")]);
    shared.wait_until("the person sees the line of every file", || shared.state("go-to-all")["rowCount"] == 3);

    // Act
    let (state, read_failed) = shared.agent_call(STATE, json!({}));
    let (_, change_failed) = shared.agent_call("command_go-to-all_set-text", json!({ "text": "cart" }));

    // Assert
    assert!(!read_failed && change_failed, "{state}");
    assert_eq!((&state["rowCount"], &state["isPartWithheld"], &state["isOpenByPerson"]), (&json!(1), &json!(true), &json!(true)), "{state}");
    assert!(state.get("hasMore").is_none(), "{state}");
    let told = state.to_string();
    assert!(!told.contains("Shared.cs") && !told.contains("Linked.cs"), "{told}");
}

/// Covers GOTOALL-021 and MCPOPTIONS-054: a word that comes from a document in a folder that is closed to agents is not told, and neither are the rows that
/// would give it away.
#[test]
fn serve_mcp_when_the_word_is_from_a_closed_document_should_withhold_it_with_its_rows() {
    // Arrange
    let files = solution_that_leads_outside();
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    let closed = ClosedFolder::new(files.path("Outside"), "This did not run. The folder is closed.");
    shared.update(|app| ClosedFolders::close(app, closed));
    shared.person_runs("file.open-file", &[("path", &files.path("Outside/Shared.cs").to_string_lossy())]);
    shared.wait_until("the file is open", || !shared.open_documents().is_empty());
    shared.person_runs("edit.go-to-all", &[]);

    // Act
    let (state, _) = shared.agent_call(STATE, json!({}));

    // Assert
    assert_eq!((&state["isOpen"], &state["rowCount"], &state["rows"]), (&json!(true), &json!(0), &json!([])), "{state}");
    assert!(state["withheld"].is_string() && state.get("text").is_none(), "{state}");
    assert!(!state.to_string().contains("Total"), "{state}");
}

/// Covers GOTOALL-019 and GOTOALL-022: the types and members come from the real language host, and a row leads to the line of the name.
#[test]
fn serve_mcp_when_the_real_host_lists_the_names_should_find_a_type_and_a_member() {
    // Arrange
    let shell = RealHostShell::new("namespace Shop;\n\npublic class Shelf\n{\n    public int CountBooks() => 3;\n}\n").expect("the solution opens");
    let row = || shell.agent_call(STATE, &json!({})).0["rows"][0].clone();

    // Act
    let opened = shell.agent_call(GO_TO_ALL, &json!({ "text": "t:Shelf" }));
    shell.wait_until("the type is found", || row()["title"] == "Shelf");
    let found_type = row();
    let changed = shell.agent_call("command_go-to-all_set-text", &json!({ "text": "m:CountB" }));
    shell.wait_until("the member is found", || row()["title"].as_str().is_some_and(|title| title.starts_with("CountBooks")));
    let found_member = row();
    let gone = shell.agent_call("command_go-to-all_go", &json!({}));

    // Assert
    assert!(!opened.1 && !changed.1 && !gone.1, "{opened:?}, {changed:?}, {gone:?}");
    assert_eq!((&found_type["line"], &found_member["line"]), (&json!(3), &json!(5)), "{found_type}, {found_member}");
    let documents = shell.agent_call("state_shell_documents", &json!({})).0;
    assert!(documents["active"].as_str().is_some_and(|path| path.ends_with("Shelf.cs")), "{documents}");
}
