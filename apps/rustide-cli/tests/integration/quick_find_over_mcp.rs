//! Behavior tests of AGENTS.md rule 62 for Quick Find: an agent searches in the open document and reads what is selected and what the user's box shows,
//! through MCP alone (QUICKFIND-041, QUICKFIND-042).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The text of the document.
const SHOP: &str = "cart total\ncart Total\n";

/// The tool that goes to the next match.
const FIND_NEXT: &str = "command_quick-find_find-next";

/// The tool that reads the boxes.
const BOXES: &str = "state_quick-find_boxes";

/// Covers QUICKFIND-041 and QUICKFIND-042: the agent's search selects a match in the document, and the box of the user stays as it is.
#[test]
fn serve_mcp_when_an_agent_searches_in_the_document_should_select_the_match_and_leave_the_box_of_the_user_alone() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", SHOP).to_string_lossy().into_owned();
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &path)]);
    shared.person_runs("edit.quick-find", &[]);
    let (before, _) = shared.agent_call(BOXES, json!({}));

    // Act
    let (found, has_failed) = shared.agent_call(FIND_NEXT, json!({ "text": "Total", "matchCase": "true" }));

    // Assert
    assert!(!has_failed, "{found}");
    let (documents, _) = shared.agent_call("state_shell_documents", json!({}));
    assert_eq!(documents["documents"][0]["state"]["selection"], json!({ "anchor": 16, "head": 21 }), "{documents}");
    let (after, _) = shared.agent_call(BOXES, json!({}));
    let shown = &after[0];
    assert_eq!([&shown["path"], &shown["isOpen"], &shown["text"], &shown["matchCount"]], [&json!(path), &json!(true), &json!("cart"), &json!(2)], "{after}");
    let of_the_user =
        |boxes: &Value| ["isOpen", "text", "matchCase", "matchWholeWord", "useRegularExpressions", "matchCount"].map(|field| boxes[0][field].clone());
    assert_eq!(of_the_user(&before), of_the_user(&after));
}

/// Covers QUICKFIND-042: what the user chose is the user's, so an agent that tries to change it is refused.
#[test]
fn serve_mcp_when_an_agent_changes_the_choices_of_the_user_should_refuse() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", SHOP).to_string_lossy().into_owned();
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &path)]);
    shared.person_runs("edit.quick-find", &[]);

    // Act
    let (answer, has_failed) = shared.agent_call("command_quick-find_set-choice", json!({ "choice": "text", "value": "total" }));

    // Assert
    assert!(has_failed, "{answer}");
    let (boxes, _) = shared.agent_call(BOXES, json!({}));
    assert_eq!(boxes.pointer("/0/text"), Some(&Value::from("cart")), "{boxes}");
}

/// Covers QUICKFIND-044 and AGENTS.md rule 30: an agent that finds nothing can read so, at once or from the state.
#[test]
fn serve_mcp_when_an_agent_finds_nothing_in_the_document_should_tell_it() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", SHOP).to_string_lossy().into_owned();
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &path)]);

    // Act
    let (answer, has_failed) = shared.agent_call(FIND_NEXT, json!({ "text": "bicycle" }));

    // Assert
    let (boxes, _) = shared.agent_call(BOXES, json!({}));
    let told = if has_failed { answer.to_string() } else { boxes.pointer("/0/lastStep").map_or_else(String::new, ToString::to_string) };
    assert!(told.contains("bicycle") && told.contains("was not found."), "{answer}, {boxes}");
    assert!(has_failed || boxes.pointer("/0/lastStep/status") == Some(&Value::from("not-found")), "{answer}, {boxes}");
}

/// Covers QUICKFIND-025, QUICKFIND-041 and AGENTS.md rules 62 and 63: an agent replaces in the open document, reads how many it were, and takes it back. The
/// file is not written, so it needs no permission.
#[test]
fn serve_mcp_when_an_agent_replaces_in_the_document_should_replace_and_take_it_back() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", SHOP);
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &path.to_string_lossy())]);
    let text = || shared.agent_call("state_shell_documents", json!({})).0.pointer("/documents/0/state/text").cloned();

    // Act
    let (refused, forgot_the_new_text) = shared.agent_call("command_quick-find_replace-all", json!({ "text": "total" }));
    let (answer, has_failed) = shared.agent_call("command_quick-find_replace-all", json!({ "text": "total", "newText": "sum" }));

    // Assert
    assert!(forgot_the_new_text && !has_failed, "{refused}, {answer}");
    let (boxes, _) = shared.agent_call(BOXES, json!({}));
    assert_eq!(boxes.pointer("/0/lastStep/replacements"), Some(&Value::from(2)), "{boxes}");
    assert_eq!(text(), Some(Value::from("cart sum\ncart sum\n")));
    assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some(SHOP), "the file was written");
    let (undone, undo_failed) = shared.agent_call("command_edit_undo", json!({}));
    assert!(!undo_failed, "{undone}");
    assert_eq!(text(), Some(Value::from(SHOP)));
}

/// Covers QUICKFIND-035, QUICKFIND-042 and AGENTS.md rule 63: agents use Find in Files for more than the document. Whatever place the box of the user has, the
/// commands of Quick Find act on the document alone when an agent runs them, so they open, list and write no other file.
#[test]
fn serve_mcp_when_the_user_chose_a_wider_place_should_keep_an_agent_in_the_document() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/Cart.cs", SHOP).to_string_lossy().into_owned();
    let other = files.write("Shop/App/Price.cs", "rare total\n");
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/Price.cs"]);
    let shared = SharedWorkbench::new(&files, Vec::new()).expect("the workbench can be made");
    shared.person_runs("file.open-file", &[("path", &path)]);
    shared.person_runs("edit.quick-replace", &[]);
    for (choice, value) in [("text", "total"), ("place", "entire-solution")] {
        let chosen = shared.person_runs("quick-find.set-choice", &[("choice", choice), ("value", value)]);
        assert_eq!(chosen, CommandOutcome::Completed, "{choice} does not become {value}");
    }
    let of_the_user = || {
        let (boxes, _) = shared.agent_call(BOXES, json!({}));
        ["isOpen", "text", "newText", "place"].map(|field| boxes[0][field].clone())
    };
    let before = of_the_user();

    // Act
    let (found, could_not_find) = shared.agent_call(FIND_NEXT, json!({ "text": "rare" }));
    let (listed, could_not_list) = shared.agent_call("command_quick-find_find-all", json!({}));
    let found_files = shared.found_files();
    let (replaced, could_not_replace) = shared.agent_call("command_quick-find_replace-all", json!({ "text": "total", "newText": "sum" }));

    // Assert
    let (boxes, _) = shared.agent_call(BOXES, json!({}));
    let (documents, _) = shared.agent_call("state_shell_documents", json!({}));
    assert!(could_not_find || found.to_string().contains("started"), "{found}");
    assert!(!could_not_list && !could_not_replace, "{listed}, {replaced}");
    assert_eq!(found_files, ["Cart.cs", "Cart.cs"]);
    assert_eq!(shared.open_documents(), [path], "another file was opened");
    assert_eq!(documents["documents"][0]["state"]["text"], "cart sum\ncart sum\n");
    assert_eq!(fs::read_to_string(&other).ok().as_deref(), Some("rare total\n"), "another file was written");
    assert_eq!((boxes.as_array().map(Vec::len), of_the_user()), (Some(1), before), "{boxes}");
}
