//! Behavior test of AGENTS.md rule 62 for what a person searches for in an output that is kept from agents: through MCP, no state gives an agent the text that
//! the person selected there, and the permission is named instead (DEBUGRUN-082, QUICKFIND-036).

use gpui::ClipboardItem;
use rustide_user_interface::{OutputService, READ_PROGRAM_OUTPUT};
use rustide_workspace::{OutputEntry, fixtures::SolutionOnDisk};
use serde_json::json;

use crate::find_in_files_over_mcp::SharedWorkbench;

/// The word that the person selects in the output. It is nowhere else.
const SECRET: &str = "token7413";

/// The tools that read the states which tell of a search or could repeat its text.
const STATES: [&str; 5] =
    ["state_quick-find_boxes", "state_find-in-files_search", "state_find-in-files_results", "state_shell_status-bar", "state_shell_docking"];

/// Covers DEBUGRUN-082 with QUICKFIND-036: a person selects a word of the output, which goes into the box, and looks for it. The agent reads nothing of it and
/// cannot search for it by leaving the text out.
#[test]
fn serve_mcp_when_a_person_searches_for_a_selection_of_a_withheld_output_should_keep_it_from_the_agent() {
    // Arrange
    let shared = SharedWorkbench::new(&SolutionOnDisk::new(), Vec::new()).expect("the workbench can be made");
    let output = shared.update(|app| OutputService::register_sensitive(app, "Private", &READ_PROGRAM_OUTPUT)).expect("the name is free");
    output.append([OutputEntry { text: SECRET.to_owned(), project_number: None, message: None }]);
    shared.open_window();
    shared.person_runs("output.select-source", &[("name", "Private")]);
    shared.person_runs("view.output", &[]);
    shared.person_runs("edit.select-all", &[]);

    // Act
    shared.person_runs("edit.quick-find", &[]);
    shared.person_runs("quick-find.find-next", &[]);
    shared.person_runs("quick-find.find-all", &[]);
    let read = STATES.map(|state| (state, shared.agent_call(state, json!({})).0.to_string()));
    let (answer, has_failed) = shared.agent_call("command_find-in-files_find-all", json!({ "lookIn": "entire-solution" }));

    // Assert
    let searched_for = shared.results()["search"]["text"].clone();
    assert_eq!(searched_for, json!(SECRET), "the person did not search for the selection");
    let telling: Vec<&str> = read.iter().filter(|(_, told)| told.contains(SECRET)).map(|(state, _)| *state).collect();
    assert!(telling.is_empty(), "states that give the selected text: {telling:?}, all states: {read:?}");
    let [(_, boxes), ..] = &read;
    assert!(boxes.contains(READ_PROGRAM_OUTPUT.name), "{boxes}");
    assert!(has_failed && answer.to_string().contains(READ_PROGRAM_OUTPUT.name), "{answer}");
}

/// Covers DEBUGRUN-082 with QUICKFIND-036: the person changes the selected word in the box to another one with a piece of it, and works on there. Through MCP
/// the agent neither reads what is in the box, nor gets it onto the clipboard with Copy.
///
/// What is wrong: only the first and the last character are compared, and Copy acts on the box, which does not know that its text is withheld.
#[test]
fn serve_mcp_when_a_person_changes_the_selected_text_should_give_the_agent_no_piece_of_it() {
    const CHANGED: &str = "xken74y";
    // Arrange
    let shared = SharedWorkbench::new(&SolutionOnDisk::new(), Vec::new()).expect("the workbench can be made");
    let output = shared.update(|app| OutputService::register_sensitive(app, "Private", &READ_PROGRAM_OUTPUT)).expect("the name is free");
    output.append([OutputEntry { text: SECRET.to_owned(), project_number: None, message: None }]);
    shared.open_window();
    shared.person_runs("output.select-source", &[("name", "Private")]);
    shared.person_runs("view.output", &[]);
    shared.person_runs("edit.select-all", &[]);
    shared.person_runs("edit.quick-find", &[]);
    shared.update(|app| app.write_to_clipboard(ClipboardItem::new_string("copied before".to_owned())));

    // Act
    let (copying, _) = shared.agent_call("command_edit_copy", json!({}));
    let copied = shared.update(|app| app.read_from_clipboard().and_then(|item| item.text()));
    shared.person_runs("quick-find.set-choice", &[("choice", "text"), ("value", CHANGED)]);
    shared.person_runs("quick-find.find-next", &[]);
    let read = STATES.map(|state| (state, shared.agent_call(state, json!({})).0.to_string()));

    // Assert
    let telling: Vec<&str> = read.iter().filter(|(_, told)| told.contains(CHANGED)).map(|(state, _)| *state).collect();
    assert_eq!((telling, copied.as_deref()), (Vec::new(), Some("copied before")), "{copying}");
}
